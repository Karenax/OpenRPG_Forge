//! Authority-owned loopback status polling, independent of the window reading it.

use super::invitations::{InvitationCommand, InvitationReply, LiveInvitations};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const VERSION: u8 = 1;
const INVITATION_VERSION: u8 = 2;
const TOKEN_BYTES: usize = 16;
const HEADER_BYTES: usize = 1 + 2 * TOKEN_BYTES;
const MAX_SAMPLE_BYTES: usize = super::MAX_DATAGRAM;
const MAX_COMMAND_BYTES: usize = 256;
const IO_TIMEOUT: Duration = Duration::from_millis(100);

pub type Token = [u8; TOKEN_BYTES];

pub struct StatusServer {
    address: SocketAddr,
    sample: Arc<Mutex<Option<Vec<u8>>>>,
    closing: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl StatusServer {
    pub fn bind(token: Token) -> io::Result<Self> {
        Self::bind_inner(token, None)
    }

    pub fn bind_with_invitations(token: Token, invitations: LiveInvitations) -> io::Result<Self> {
        Self::bind_inner(token, Some(invitations))
    }

    fn bind_inner(token: Token, invitations: Option<LiveInvitations>) -> io::Result<Self> {
        require_token(token)?;
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_read_timeout(Some(IO_TIMEOUT))?;
        socket.set_write_timeout(Some(IO_TIMEOUT))?;
        let address = socket.local_addr()?;
        let sample = Arc::new(Mutex::new(None));
        let closing = Arc::new(AtomicBool::new(false));
        let shared_sample = Arc::clone(&sample);
        let should_stop = Arc::clone(&closing);
        let worker = thread::Builder::new()
            .name("forge-authority-status".into())
            .spawn(move || {
                respond(
                    socket,
                    token,
                    &shared_sample,
                    &should_stop,
                    invitations.as_ref(),
                );
            })?;
        Ok(Self {
            address,
            sample,
            closing,
            worker: Some(worker),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Replace the pending observation. Contention drops this sample.
    pub fn try_publish(&self, sample: Vec<u8>) -> bool {
        if sample.is_empty() || sample.len() > MAX_SAMPLE_BYTES {
            return false;
        }
        let Ok(mut last) = self.sample.try_lock() else {
            return false;
        };
        *last = Some(sample);
        true
    }
}

impl Drop for StatusServer {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn respond(
    socket: UdpSocket,
    token: Token,
    latest: &Mutex<Option<Vec<u8>>>,
    closing: &AtomicBool,
    invitations: Option<&LiveInvitations>,
) {
    let mut query = [0u8; HEADER_BYTES + MAX_COMMAND_BYTES + 1];
    let mut response = Vec::with_capacity(HEADER_BYTES + MAX_SAMPLE_BYTES);
    while !closing.load(Ordering::Acquire) {
        let (length, source) = match socket.recv_from(&mut query) {
            Ok(packet) => packet,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::ConnectionReset
                ) || oversized(&error) =>
            {
                continue;
            }
            Err(_) => break,
        };
        if !(HEADER_BYTES..=HEADER_BYTES + MAX_COMMAND_BYTES).contains(&length)
            || source.ip() != Ipv4Addr::LOCALHOST
            || query[1..1 + TOKEN_BYTES] != token
            || query[1 + TOKEN_BYTES..HEADER_BYTES] == [0; TOKEN_BYTES]
        {
            continue;
        }
        response.clear();
        response.extend_from_slice(&query[..HEADER_BYTES]);
        match query[0] {
            VERSION if length == HEADER_BYTES => {
                if let Ok(observation) = latest.try_lock()
                    && let Some(body) = observation.as_ref()
                {
                    response.extend_from_slice(body);
                }
            }
            INVITATION_VERSION if length > HEADER_BYTES => {
                let Some(invitations) = invitations else {
                    continue;
                };
                let Ok(command) = serde_json::from_slice(&query[HEADER_BYTES..length]) else {
                    continue;
                };
                if serde_json::to_writer(&mut response, &invitations.execute(command)).is_err() {
                    continue;
                }
            }
            _ => continue,
        }
        let _ = socket.send_to(&response, source);
    }
}

pub struct StatusReader {
    socket: UdpSocket,
    token: Token,
    outstanding: Option<[u8; HEADER_BYTES]>,
}

impl StatusReader {
    pub fn connect(address: SocketAddr, token: Token) -> io::Result<Self> {
        if address.ip() != Ipv4Addr::LOCALHOST || address.port() == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected IPv4 loopback",
            ));
        }
        require_token(token)?;
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.connect(address)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            token,
            outstanding: None,
        })
    }

    pub fn request(&mut self, challenge: Token) -> io::Result<()> {
        self.send_request(challenge, VERSION, &[])
    }

    pub fn invitation(&mut self, challenge: Token, command: &InvitationCommand) -> InvitationReply {
        let payload = serde_json::to_vec(command).map_err(|_| "Commande d’invitation invalide.")?;
        self.send_request(challenge, INVITATION_VERSION, &payload)
            .map_err(|_| "Le contrôle des invitations est indisponible.")?;
        let until = Instant::now() + Duration::from_millis(150);
        while Instant::now() < until {
            if let Some(reply) = self
                .receive()
                .map_err(|_| "Le contrôle des invitations est indisponible.")?
            {
                return serde_json::from_slice(&reply)
                    .map_err(|_| "Réponse d’invitation illisible.")?;
            }
            thread::sleep(Duration::from_millis(5));
        }
        Err("Le serveur ne répond pas. Actualisez la partie puis réessayez.".into())
    }

    fn send_request(&mut self, challenge: Token, version: u8, payload: &[u8]) -> io::Result<()> {
        require_token(challenge)?;
        if payload.len() > MAX_COMMAND_BYTES {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut query = [version; HEADER_BYTES];
        query[1..1 + TOKEN_BYTES].copy_from_slice(&self.token);
        query[1 + TOKEN_BYTES..].copy_from_slice(&challenge);
        let mut frame = [0; HEADER_BYTES + MAX_COMMAND_BYTES];
        let length = HEADER_BYTES + payload.len();
        frame[..HEADER_BYTES].copy_from_slice(&query);
        frame[HEADER_BYTES..length].copy_from_slice(payload);
        let sent = self.socket.send(&frame[..length])?;
        if sent != length {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.outstanding = Some(query);
        Ok(())
    }

    pub fn receive(&mut self) -> io::Result<Option<Vec<u8>>> {
        let Some(query) = self.outstanding else {
            return Ok(None);
        };
        let mut response = [0u8; HEADER_BYTES + MAX_SAMPLE_BYTES + 1];
        for _ in 0..8 {
            let length = match self.socket.recv(&mut response) {
                Ok(length) => length,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(error) if oversized(&error) => continue,
                Err(error) => return Err(error),
            };
            if (HEADER_BYTES..=HEADER_BYTES + MAX_SAMPLE_BYTES).contains(&length)
                && response[..HEADER_BYTES] == query
            {
                self.outstanding = None;
                return Ok(Some(response[HEADER_BYTES..length].to_vec()));
            }
        }
        Ok(None)
    }
}

fn oversized(error: &io::Error) -> bool {
    // Winsock reports a truncated datagram as WSAEMSGSIZE instead of a short read.
    cfg!(windows) && error.raw_os_error() == Some(10040)
}

fn require_token(token: Token) -> io::Result<()> {
    if token == [0; TOKEN_BYTES] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Empty session token",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn receive(reader: &mut StatusReader) -> Vec<u8> {
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(sample) = reader.receive().unwrap() {
                return sample;
            }
            assert!(Instant::now() < until, "Status response timed out");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn second_window_reads_the_same_authority_after_the_first_closes() {
        let server = StatusServer::bind([42; TOKEN_BYTES]).unwrap();
        let mut first = StatusReader::connect(server.address(), [42; TOKEN_BYTES]).unwrap();
        assert!(server.try_publish(b"two active players".to_vec()));
        first.request([1; TOKEN_BYTES]).unwrap();
        assert_eq!(receive(&mut first), b"two active players");
        drop(first);

        assert!(server.try_publish(b"campaign still running".to_vec()));
        let mut reopened = StatusReader::connect(server.address(), [42; TOKEN_BYTES]).unwrap();
        reopened.request([2; TOKEN_BYTES]).unwrap();
        assert_eq!(receive(&mut reopened), b"campaign still running");
    }

    #[test]
    fn reader_discards_previous_challenge_and_only_accepts_one_answer() {
        let source = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        source
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader =
            StatusReader::connect(source.local_addr().unwrap(), [7; TOKEN_BYTES]).unwrap();
        let mut first = [0; HEADER_BYTES];
        let mut current = [0; HEADER_BYTES];
        reader.request([3; TOKEN_BYTES]).unwrap();
        let (length, target) = source.recv_from(&mut first).unwrap();
        assert_eq!(length, HEADER_BYTES);
        reader.request([4; TOKEN_BYTES]).unwrap();
        assert_eq!(
            source.recv_from(&mut current).unwrap(),
            (HEADER_BYTES, target)
        );
        let old = [first.as_slice(), b"stale"].concat();
        source.send_to(&old, target).unwrap();
        let fresh = [current.as_slice(), b"fresh"].concat();
        source.send_to(&fresh, target).unwrap();
        assert_eq!(receive(&mut reader), b"fresh");
        source.send_to(&fresh, target).unwrap();
        assert!(reader.receive().unwrap().is_none());
    }

    #[test]
    fn another_session_and_out_of_scope_endpoints_are_refused() {
        let server = StatusServer::bind([42; TOKEN_BYTES]).unwrap();
        assert!(server.try_publish(b"local status".to_vec()));
        let mut other = StatusReader::connect(server.address(), [9; TOKEN_BYTES]).unwrap();
        other.request([1; TOKEN_BYTES]).unwrap();
        let until = Instant::now() + IO_TIMEOUT * 2;
        while Instant::now() < until {
            assert!(other.receive().unwrap().is_none());
            thread::sleep(Duration::from_millis(5));
        }
        assert!(StatusReader::connect("0.0.0.0:581".parse().unwrap(), [42; TOKEN_BYTES]).is_err());
        assert!(StatusReader::connect(server.address(), [0; TOKEN_BYTES]).is_err());
        assert!(!server.try_publish(vec![0; MAX_SAMPLE_BYTES + 1]));
    }

    #[test]
    fn an_oversize_probe_does_not_disable_the_authority_status_service() {
        let server = StatusServer::bind([21; TOKEN_BYTES]).unwrap();
        assert!(server.try_publish(b"available".to_vec()));
        let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        client.send_to(&[0; 512], server.address()).unwrap();
        let mut reader = StatusReader::connect(server.address(), [21; TOKEN_BYTES]).unwrap();
        reader.request([31; TOKEN_BYTES]).unwrap();
        assert_eq!(receive(&mut reader), b"available");
    }

    #[test]
    fn invitation_control_is_authority_only_and_preserves_the_other_seats() {
        let keys: Vec<_> = ['a', 'b', 'c', 'd']
            .into_iter()
            .map(|c| c.to_string().repeat(32))
            .collect();
        let live = LiveInvitations::new(keys.clone(), Duration::from_secs(30), true).unwrap();
        let authority =
            StatusServer::bind_with_invitations([42; TOKEN_BYTES], live.clone()).unwrap();
        let mut host = StatusReader::connect(authority.address(), [42; TOKEN_BYTES]).unwrap();
        let mut guest = StatusReader::connect(authority.address(), [9; TOKEN_BYTES]).unwrap();
        let replacement = "e".repeat(32);
        let change = InvitationCommand::Replace {
            seat: 2,
            expected: keys[2].clone(),
            key: replacement.clone(),
        };
        assert!(guest.invitation([1; TOKEN_BYTES], &change).is_err());
        let original = live.admission(2, &keys[2], Instant::now()).unwrap();
        let other = live.admission(1, &keys[1], Instant::now()).unwrap();
        let view = host.invitation([2; TOKEN_BYTES], &change).unwrap();
        assert_eq!(view[2].key, replacement);
        assert!(host.invitation([3; TOKEN_BYTES], &change).is_ok());
        assert!(live.admission(2, &keys[2], Instant::now()).is_none());
        assert_eq!(
            live.admission(2, &replacement, Instant::now()),
            Some(original)
        );
        assert!(live.is_current_admission(1, other));
        let future = Instant::now() + Duration::from_secs(30);
        assert!(live.admission(2, &replacement, future).is_none());
        assert!(live.admission(0, &keys[0], future).is_some());
        assert!(
            host.invitation(
                [4; TOKEN_BYTES],
                &InvitationCommand::Replace {
                    seat: 2,
                    expected: keys[2].clone(),
                    key: "f".repeat(32),
                }
            )
            .is_err()
        );
        let fresh = "7".repeat(32);
        let eject = InvitationCommand::Disconnect {
            seat: 2,
            expected: replacement,
            key: fresh.clone(),
        };
        assert!(guest.invitation([6; TOKEN_BYTES], &eject).is_err());
        assert!(live.is_current_admission(2, original));
        host.invitation([7; TOKEN_BYTES], &eject).unwrap();
        assert!(!live.is_current_admission(2, original));
        let next = live.admission(2, &fresh, Instant::now()).unwrap();
        host.invitation([8; TOKEN_BYTES], &eject).unwrap();
        assert!(live.is_current_admission(2, next));
        assert!(live.is_current_admission(1, other));
        assert!(
            host.invitation(
                [5; TOKEN_BYTES],
                &InvitationCommand::Replace {
                    seat: 0,
                    expected: keys[0].clone(),
                    key: "f".repeat(32),
                }
            )
            .is_err()
        );
    }
}
