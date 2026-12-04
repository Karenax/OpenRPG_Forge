use super::{
    ClientConfig, FOUR_PLAYERS, HostEndpoint, TWO_PLAYERS, manifest, public_ipv4,
    valid_player_count,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use forge_core::bytes_sha256;
use std::{
    fmt::Write as _,
    fs::{File, OpenOptions},
    io::{Read, Write},
    net::{IpAddr, SocketAddr},
    path::Path,
};

const DIGEST_FILE: &str = "cooperative-code-digest";
const PIN_BYTES: usize = 16;
const TICKET_BYTES: usize = 1 + PIN_BYTES + 16;

pub(super) fn prepare(
    session: &Path,
    endpoint: &HostEndpoint,
    code: &str,
) -> Result<[u8; 32], String> {
    let pin = certificate_pin(endpoint).ok_or("Le certificat de la partie est illisible.")?;
    let digest = code_digest(endpoint.internet.unwrap_or(endpoint.address), &pin, code);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(session.join(DIGEST_FILE))
        .and_then(|mut file| file.write_all(&digest))
        .map_err(|error| error.to_string())?;
    Ok(digest)
}

pub(super) fn read_code_digest(stop: &Path) -> Result<Option<[u8; 32]>, String> {
    let path = stop.with_file_name(DIGEST_FILE);
    if !path.try_exists().map_err(|error| error.to_string())? {
        return Ok(None);
    }
    manifest::safe_chain(&path)?;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(33).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    bytes
        .try_into()
        .map(Some)
        .map_err(|_| "Le code de la partie est illisible.".into())
}

pub(super) fn clear_code_digest(stop: &Path) {
    let path = stop.with_file_name(DIGEST_FILE);
    if manifest::safe_chain(&path).is_ok() {
        let _ = std::fs::remove_file(path);
    }
}

pub(super) fn plain(
    endpoint: &HostEndpoint,
    key: &str,
    seat: usize,
    count: usize,
) -> Option<String> {
    let address = endpoint.internet.unwrap_or(endpoint.address);
    let pin = certificate_pin(endpoint)?;
    let ticket = encode(endpoint, key, seat, count, &code_digest(address, &pin, ""))?;
    Some(format!("forge~{ticket}"))
}

pub(super) fn encode(
    endpoint: &HostEndpoint,
    key: &str,
    seat: usize,
    count: usize,
    digest: &[u8; 32],
) -> Option<String> {
    let address = endpoint.internet.unwrap_or(endpoint.address);
    let mut ticket = [0; TICKET_BYTES];
    if !valid_player_count(count) || !(1..count).contains(&seat) {
        return None;
    }
    let seat = u8::try_from(seat).ok()?;
    ticket[0] = match count {
        TWO_PLAYERS => seat,
        FOUR_PLAYERS => 4 | seat,
        _ => (u8::try_from(count).ok()? << 3) | seat,
    };
    ticket[1..1 + PIN_BYTES].copy_from_slice(&certificate_pin(endpoint)?);
    let mut key: [u8; 16] = unhex(key)?.try_into().ok()?;
    mask(&mut key, ticket[0], digest);
    ticket[1 + PIN_BYTES..].copy_from_slice(&key);
    Some(format!("{address}#{}", URL_SAFE_NO_PAD.encode(ticket)))
}

pub(super) fn decode(invitation: &str, code: &str) -> Result<ClientConfig, String> {
    let invalid =
        || "Adresse d’invitation invalide. Demandez l’adresse complète à l’hôte.".to_owned();
    let (address, ticket) = invitation.trim().split_once('#').ok_or_else(invalid)?;
    let address: SocketAddr = address.parse().map_err(|_| invalid())?;
    if ticket.len() != 44 || address.port() == 0 {
        return Err(invalid());
    }
    let ticket: [u8; TICKET_BYTES] = URL_SAFE_NO_PAD
        .decode(ticket)
        .map_err(|_| invalid())?
        .try_into()
        .map_err(|_| invalid())?;
    let (count, seat) = match ticket[0] {
        1 => (TWO_PLAYERS, 1),
        tag @ 5..=7 => (FOUR_PLAYERS, usize::from(tag - 4)),
        tag => {
            let (count, seat) = (usize::from(tag >> 3), usize::from(tag & 7));
            if !valid_player_count(count)
                || !(1..count).contains(&seat)
                || matches!(count, TWO_PLAYERS | FOUR_PLAYERS)
            {
                return Err(invalid());
            }
            (count, seat)
        }
    };
    let pin: [u8; PIN_BYTES] = ticket[1..1 + PIN_BYTES].try_into().expect("pin size");
    let quic_certificate_pin = match address.ip() {
        IpAddr::V4(ip) if ip.is_loopback() && pin == [0; PIN_BYTES] => None,
        IpAddr::V4(ip) if (ip.is_private() || public_ipv4(&ip)) && pin != [0; PIN_BYTES] => {
            Some(pin)
        }
        _ => return Err(invalid()),
    };
    let mut unlocked: [u8; 16] = ticket[1 + PIN_BYTES..].try_into().expect("key size");
    let digest = code_digest(address, &pin, code);
    mask(&mut unlocked, ticket[0], &digest);
    let mut key = String::with_capacity(32);
    for byte in unlocked {
        write!(key, "{byte:02x}").expect("writing to a string");
    }
    Ok(ClientConfig {
        address,
        seat,
        key,
        quic_certificate: None,
        quic_certificate_pin,
        player_count: (count > TWO_PLAYERS).then_some(count),
    })
}

// The ticket conceals an independently generated random admission key. There
// is no checkable password verifier in the ticket. Only the server can accept
// the recovered key, after the client verifies the pinned TLS certificate.
fn mask(key: &mut [u8; 16], tag: u8, digest: &[u8; 32]) {
    let mut input = b"openrpg-forge/cooperative-ticket/v1\0".to_vec();
    input.extend_from_slice(digest);
    input.push(tag);
    let mask = bytes_sha256(&input);
    for (byte, mask) in key.iter_mut().zip(mask.as_bytes()) {
        *byte ^= mask;
    }
}

fn certificate_pin(endpoint: &HostEndpoint) -> Option<[u8; PIN_BYTES]> {
    if let Some(certificate) = &endpoint.certificate {
        let hash = bytes_sha256(&unhex(certificate)?);
        Some(hash.as_bytes()[..PIN_BYTES].try_into().expect("pin size"))
    } else {
        Some([0; PIN_BYTES])
    }
}

fn code_digest(address: SocketAddr, pin: &[u8; PIN_BYTES], code: &str) -> [u8; 32] {
    let mut input = b"openrpg-forge/cooperative-code/v1\0".to_vec();
    input.extend_from_slice(bytes_sha256(code.as_bytes()).as_bytes());
    input.extend_from_slice(pin);
    input.extend_from_slice(address.to_string().as_bytes());
    *bytes_sha256(&input).as_bytes()
}

fn unhex(value: &str) -> Option<Vec<u8>> {
    if !value.len().is_multiple_of(2) || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_address_preserves_the_chosen_code_and_the_rotated_seat() {
        let endpoint = HostEndpoint {
            address: "192.168.1.20:51746".parse().unwrap(),
            certificate: Some("3042".into()),
            internet: Some("93.184.216.34:51746".parse().unwrap()),
        };
        let key = "1234567890abcdef1234567890abcdef";
        let code = "  marée 🐟~#  ";
        let digest = code_digest(
            endpoint.internet.unwrap(),
            &certificate_pin(&endpoint).unwrap(),
            code,
        );
        let address = encode(&endpoint, key, 3, FOUR_PLAYERS, &digest).unwrap();
        assert!(address.len() < 72);
        assert!(!address.contains(key));
        assert!(!address.contains(code));
        let client = decode(&address, code).unwrap();
        assert_eq!(client.address, endpoint.internet.unwrap());
        assert_eq!(client.key, key);
        assert_eq!(client.seat, 3);
        assert_eq!(client.player_count, Some(4));
        assert!(client.quic_certificate.is_none());
        assert!(client.quic_certificate_pin.is_some());
        assert_ne!(decode(&address, code.trim()).unwrap().key, key);
        assert_ne!(
            address,
            encode(&endpoint, &"a".repeat(32), 3, FOUR_PLAYERS, &digest).unwrap()
        );
    }

    #[test]
    fn round_trips_every_supported_guest_place() {
        let endpoint = HostEndpoint {
            address: "127.0.0.1:4100".parse().unwrap(),
            certificate: None,
            internet: None,
        };
        let key = "1234567890abcdef1234567890abcdef";
        for count in 2..=8 {
            for seat in 1..count {
                let invitation = plain(&endpoint, key, seat, count).unwrap();
                let decoded = decode(invitation.strip_prefix("forge~").unwrap(), "").unwrap();
                assert_eq!(decoded.key, key);
                assert_eq!(decoded.seat, seat);
                assert_eq!(decoded.player_count.unwrap_or(2), count);
            }
            assert!(plain(&endpoint, key, count, count).is_none());
        }
    }

    #[test]
    fn accepts_empty_codes_and_rejects_unpinned_network_addresses() {
        let endpoint = HostEndpoint {
            address: "127.0.0.1:4100".parse().unwrap(),
            certificate: None,
            internet: None,
        };
        let key = "1234567890abcdef1234567890abcdef";
        let digest = code_digest(endpoint.address, &[0; PIN_BYTES], "");
        let address = encode(&endpoint, key, 1, TWO_PLAYERS, &digest).unwrap();
        assert_eq!(decode(&address, "").unwrap().key, key);
        assert!(decode(&address.replace("127.0.0.1", "192.168.1.20"), "").is_err());
        assert!(decode(&format!("{address}a"), "").is_err());
    }
}
