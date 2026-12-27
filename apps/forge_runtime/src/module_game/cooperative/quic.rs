//! Native QUIC I/O runs off the Bevy schedules.
use super::{
    LIMIT,
    motion::{MotionDatagram, MotionInput, MotionState, replace_with_newer},
};
use quinn::{
    Connection, Endpoint, RecvStream, SendStream, TransportConfig,
    rustls::{
        self, RootCertStore,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
    },
};
use std::{
    collections::HashMap,
    fmt::Write,
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, Weak},
    thread,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    runtime::{Builder, Runtime},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    time::{Instant, sleep_until, timeout, timeout_at},
};

const SERVER_NAME: &str = "forge-session.invalid";
const HANDSHAKE: Duration = Duration::from_secs(3);
const ADMISSION_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_PENDING_ADMISSIONS: usize = 8;
const MAX_PENDING_PER_IP: usize = 4;
const QUEUE: usize = 8;
const WINDOW: u32 = {
    let bytes = QUEUE * LIMIT;
    assert!(bytes <= u32::MAX as usize);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The window is checked above at compile time."
    )]
    let bytes = bytes as u32;
    bytes
};
// Leave room for Quinn's per-datagram bookkeeping in addition to the wire payload.
const MOTION_SEND_BUFFER: usize = MotionState::MAX_WIRE_LEN + 64;
/// Bounded wait for the reliable writer to drain and finish at party close.
const CLOSE_GRACE: Duration = Duration::from_millis(500);

fn runtime() -> io::Result<Runtime> {
    Builder::new_current_thread().enable_all().build()
}

fn motion_datagrams_enabled() -> bool {
    !(cfg!(feature = "qualification")
        && std::env::var_os("FORGE_COOPERATIVE_ROLE").is_none()
        && std::env::var_os("FORGE_COOP_QUALIFY_STREAM_ONLY").is_some_and(|value| value == "1"))
}

fn transport(allow_remote_stream: bool) -> Arc<TransportConfig> {
    let mut config = TransportConfig::default();
    config
        .max_concurrent_bidi_streams(u32::from(allow_remote_stream).into())
        .max_concurrent_uni_streams(0u32.into())
        .stream_receive_window(WINDOW.into())
        .send_window(u64::from(WINDOW))
        .datagram_receive_buffer_size(motion_datagrams_enabled().then_some(4096))
        .datagram_send_buffer_size(MOTION_SEND_BUFFER);
    Arc::new(config)
}

/// The endpoint bind is the only QUIC setup step the launcher may classify as
/// an address or network cause; certificate, runtime and thread errors stay
/// generic.
#[derive(Debug)]
pub(super) struct BindFailure(pub(super) io::Error);

impl std::fmt::Display for BindFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}

impl std::error::Error for BindFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

pub(super) struct Listener {
    address: SocketAddr,
    incoming: mpsc::Receiver<Link>,
    _shutdown: oneshot::Sender<()>,
}

impl Listener {
    pub(super) fn bind(address: SocketAddr) -> Result<(Self, String), Box<dyn std::error::Error>> {
        let key = rcgen::generate_simple_self_signed(vec![SERVER_NAME.to_owned()])?;
        let certificate = key.cert.der();
        let mut encoded = String::with_capacity(certificate.len() * 2);
        for byte in certificate.as_ref() {
            write!(encoded, "{byte:02x}")?;
        }
        let mut config = quinn::ServerConfig::with_single_cert(
            vec![certificate.clone()],
            PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
        )?;
        config.transport_config(transport(true));
        let runtime = runtime()?;
        let endpoint = {
            let _guard = runtime.enter();
            Endpoint::server(config, address).map_err(BindFailure)?
        };
        let address = endpoint.local_addr()?;
        let (ready, incoming) = mpsc::channel(MAX_PENDING_ADMISSIONS);
        let (shutdown, stopped) = oneshot::channel();
        thread::Builder::new()
            .name("forge-quic-server".into())
            .spawn(move || runtime.block_on(serve(endpoint, ready, stopped)))?;
        Ok((
            Self {
                address,
                incoming,
                _shutdown: shutdown,
            },
            encoded,
        ))
    }

    pub(super) fn local_addr(&self) -> SocketAddr {
        self.address
    }

    pub(super) fn accept(&mut self) -> io::Result<Option<Link>> {
        loop {
            match self.incoming.try_recv() {
                Ok(link) if link.connection.close_reason().is_none() => return Ok(Some(link)),
                Ok(_) => {}
                Err(mpsc::error::TryRecvError::Empty) => return Ok(None),
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    return Err(io::Error::other("Cooperative QUIC listener stopped"));
                }
            }
        }
    }
}

async fn serve(endpoint: Endpoint, ready: mpsc::Sender<Link>, stopped: oneshot::Receiver<()>) {
    let permits = Arc::new(Semaphore::new(MAX_PENDING_ADMISSIONS));
    let accept = async {
        let mut sources = HashMap::<IpAddr, Weak<Semaphore>>::new();
        while let Some(incoming) = endpoint.accept().await {
            if !incoming.remote_address_validated() {
                let _ = incoming.retry();
                continue;
            }
            let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            sources.retain(|_, source| source.strong_count() != 0);
            let address = incoming.remote_address().ip().to_canonical();
            let source = sources
                .get(&address)
                .and_then(Weak::upgrade)
                .unwrap_or_else(|| {
                    let source = Arc::new(Semaphore::new(MAX_PENDING_PER_IP));
                    sources.insert(address, Arc::downgrade(&source));
                    source
                });
            let Ok(source_permit) = source.try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let ready = ready.clone();
            tokio::spawn(async move {
                let handshake = async {
                    let connection = incoming.await.ok()?;
                    let streams = connection.accept_bi().await.ok()?;
                    Some((connection, streams))
                };
                if let Ok(Some((connection, streams))) = timeout(HANDSHAKE, handshake).await {
                    bridge(
                        connection,
                        streams,
                        ready,
                        IncomingMotion::Input,
                        Some((permit, source_permit)),
                    )
                    .await;
                }
            });
        }
    };
    tokio::select! {
        () = accept => {}
        _ = stopped => {}
    }
    endpoint.close(0u32.into(), b"Session closed");
    let _ = timeout(Duration::from_millis(300), endpoint.wait_idle()).await;
}

pub(super) struct Client(quinn::ClientConfig);

#[derive(Debug)]
struct PinnedCertificate {
    pin: [u8; 16],
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for PinnedCertificate {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        if forge_core::bytes_sha256(certificate.as_ref()).as_bytes()[..16] != self.pin {
            return Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ));
        }
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            certificate,
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            certificate,
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

impl Client {
    pub(super) fn with_pin(pin: [u8; 16]) -> io::Result<Self> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(io::Error::other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinnedCertificate { pin, provider }))
            .with_no_client_auth();
        let tls =
            quinn::crypto::rustls::QuicClientConfig::try_from(tls).map_err(io::Error::other)?;
        let mut config = quinn::ClientConfig::new(Arc::new(tls));
        config.transport_config(transport(false));
        Ok(Self(config))
    }

    pub(super) fn new(encoded: &str) -> io::Result<Self> {
        if encoded.is_empty()
            || encoded.len() > 4096
            || !encoded.len().is_multiple_of(2)
            || !encoded.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Certificat QUIC invalide",
            ));
        }
        let certificate = (0..encoded.len())
            .step_by(2)
            .map(|offset| u8::from_str_radix(&encoded[offset..offset + 2], 16))
            .collect::<Result<Vec<u8>, _>>()
            .map_err(io::Error::other)?;
        let mut roots = RootCertStore::empty();
        roots.add(certificate.into()).map_err(io::Error::other)?;
        let mut config = quinn::ClientConfig::with_root_certificates(Arc::new(roots))
            .map_err(io::Error::other)?;
        config.transport_config(transport(false));
        Ok(Self(config))
    }

    pub(super) fn connect(&self, address: SocketAddr) -> io::Result<Attempt> {
        let config = self.0.clone();
        let (ready, result) = mpsc::channel(1);
        thread::Builder::new()
            .name("forge-quic-client".into())
            .spawn(move || {
                if let Ok(runtime) = runtime() {
                    runtime.block_on(dial(address, config, ready));
                }
            })?;
        Ok(result)
    }
}

pub(super) type Attempt = mpsc::Receiver<Link>;

async fn dial(address: SocketAddr, config: quinn::ClientConfig, ready: mpsc::Sender<Link>) {
    let bind = if address.is_ipv4() {
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))
    } else {
        SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0))
    };
    let Ok(mut endpoint) = Endpoint::client(bind) else {
        return;
    };
    endpoint.set_default_client_config(config);
    let handshake = async {
        let connection = endpoint.connect(address, SERVER_NAME).ok()?.await.ok()?;
        let streams = connection.open_bi().await.ok()?;
        Some((connection, streams))
    };
    let result = tokio::select! {
        result = timeout(HANDSHAKE, handshake) => result,
        () = ready.closed() => return,
    };
    if let Ok(Some((connection, streams))) = result {
        bridge(connection, streams, ready, IncomingMotion::State, None).await;
    }
    let _ = timeout(Duration::from_millis(300), endpoint.wait_idle()).await;
}

pub(super) struct Link {
    outgoing: Option<mpsc::Sender<Vec<u8>>>,
    incoming: mpsc::Receiver<Vec<u8>>,
    motion: watch::Receiver<Option<MotionDatagram>>,
    connection: Connection,
    split_motion: bool,
    admission: Option<oneshot::Sender<()>>,
    closing: Option<watch::Sender<bool>>,
    closed: Option<oneshot::Receiver<bool>>,
}

impl Link {
    pub(super) fn complete_admission(&mut self) -> bool {
        self.admission
            .take()
            .is_some_and(|sender| sender.send(()).is_ok())
    }

    pub(super) fn supports_motion_datagrams(&self) -> bool {
        self.split_motion
    }

    pub(super) fn connection(&self) -> &Connection {
        &self.connection
    }

    pub(super) fn queue_motion(&self, packet: &MotionDatagram) -> io::Result<()> {
        if !self.split_motion {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.connection
            .send_datagram(packet.encode().into())
            .map_err(io::Error::other)
    }

    pub(super) fn receive_motion(&mut self) -> Option<MotionDatagram> {
        if self.motion.has_changed().unwrap_or(false) {
            *self.motion.borrow_and_update()
        } else {
            None
        }
    }

    pub(super) fn queue(&mut self, frame: Vec<u8>) -> io::Result<()> {
        self.outgoing
            .as_ref()
            .ok_or_else(|| io::Error::other("Cooperative QUIC link closing"))?
            .try_send(frame)
            .map_err(|_| io::Error::other("Cooperative QUIC send queue unavailable"))
    }

    pub(super) fn begin_finish_notice(&mut self) {
        self.outgoing = None;
        if let Some(closing) = self.closing.take() {
            let _ = closing.send(true);
        }
    }

    /// Closes the reliable stream once the frames already queued are written.
    /// Reports whether the writer finished before `deadline`; the bridge closes
    /// the connection after that, so the listener can then be dropped safely.
    pub(super) fn finish_notice(&mut self, deadline: std::time::Instant) -> bool {
        self.begin_finish_notice();
        let Some(mut closed) = self.closed.take() else {
            return false;
        };
        loop {
            match closed.try_recv() {
                Ok(delivered) => return delivered,
                Err(oneshot::error::TryRecvError::Empty) => {
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                    if remaining.is_zero() {
                        return false;
                    }
                    std::thread::sleep(remaining.min(Duration::from_millis(2)));
                }
                Err(oneshot::error::TryRecvError::Closed) => return false,
            }
        }
    }

    pub(super) fn drain(&mut self) -> io::Result<Vec<Vec<u8>>> {
        let mut frames = Vec::new();
        for _ in 0..QUEUE {
            match self.incoming.try_recv() {
                Ok(frame) => frames.push(frame),
                Err(mpsc::error::TryRecvError::Disconnected) if frames.is_empty() => {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                Err(mpsc::error::TryRecvError::Empty | mpsc::error::TryRecvError::Disconnected) => {
                    break;
                }
            }
        }
        Ok(frames)
    }
}

async fn bridge(
    connection: Connection,
    (send, recv): (SendStream, RecvStream),
    ready: mpsc::Sender<Link>,
    direction: IncomingMotion,
    pending: Option<(OwnedSemaphorePermit, OwnedSemaphorePermit)>,
) {
    let (outgoing, to_wire) = mpsc::channel(QUEUE);
    let (from_wire, incoming) = mpsc::channel(QUEUE);
    let (motion_from_wire, motion) = watch::channel(None);
    let split = connection
        .max_datagram_size()
        .is_some_and(|size| motion_datagrams_enabled() && size >= MotionState::MAX_WIRE_LEN);
    let (admission, admitted) = oneshot::channel();
    let admission = pending.is_some().then_some(admission);
    let (closing, close_requested) = watch::channel(false);
    let (closed, closed_notice) = oneshot::channel();
    if ready
        .try_send(Link {
            outgoing: Some(outgoing),
            incoming,
            motion,
            connection: connection.clone(),
            split_motion: split,
            admission,
            closing: Some(closing),
            closed: Some(closed_notice),
        })
        .is_ok()
    {
        // Only the listener keeps a producer alive after admission. Dropping this
        // clone also lets a failed client attempt be observed by the game.
        drop(ready);
        let admission_deadline = async {
            if let Some(permits) = pending {
                wait_for_admission(admitted, permits, ADMISSION_TIMEOUT).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        let writer = write_frames(send, to_wire);
        tokio::pin!(writer);
        let close_requested = wait_close(close_requested);
        tokio::pin!(close_requested);
        let delivered = tokio::select! {
            () = admission_deadline => false,
            () = read_frames(recv, from_wire) => false,
            delivered = writer.as_mut() => delivered,
            () = read_motion(&connection, direction, motion_from_wire), if split => false,
            () = close_requested => {
                // Stop reading and let the reliable writer drain and finish.
                timeout(CLOSE_GRACE, writer.as_mut()).await.unwrap_or(false)
            }
        };
        connection.close(0u32.into(), b"Stream ended");
        let _ = closed.send(delivered);
    } else {
        connection.close(0u32.into(), b"Stream ended");
    }
}

async fn wait_close(mut closing: watch::Receiver<bool>) {
    loop {
        if *closing.borrow_and_update() {
            return;
        }
        if closing.changed().await.is_err() {
            return;
        }
    }
}

async fn wait_for_admission(
    admitted: oneshot::Receiver<()>,
    permits: (OwnedSemaphorePermit, OwnedSemaphorePermit),
    budget: Duration,
) {
    let deadline = Instant::now() + budget;
    match timeout_at(deadline, admitted).await {
        Ok(Ok(())) => {
            drop(permits);
            // Admitted connections have their own game-level lifetime.
            std::future::pending::<()>().await;
        }
        Ok(Err(_)) => {
            // Let the writer flush the refusal within the original deadline.
            sleep_until(deadline).await;
        }
        Err(_) => {}
    }
}

enum IncomingMotion {
    Input,
    State,
}

async fn read_motion(
    connection: &Connection,
    direction: IncomingMotion,
    incoming: watch::Sender<Option<MotionDatagram>>,
) {
    while let Ok(frame) = connection.read_datagram().await {
        let update = match direction {
            IncomingMotion::Input => MotionInput::decode(&frame).map(MotionDatagram::Input),
            IncomingMotion::State => MotionState::decode(&frame).map(MotionDatagram::State),
        };
        if let Some(update) = update {
            incoming.send_if_modified(|latest| {
                replace_with_newer(latest, update, MotionDatagram::sequence)
            });
        }
    }
}

async fn read_frames(mut stream: RecvStream, incoming: mpsc::Sender<Vec<u8>>) {
    while let Ok(length) = stream.read_u32().await {
        if length == 0 || length as usize >= LIMIT {
            return;
        }
        let mut frame = vec![0; length as usize];
        if stream.read_exact(&mut frame).await.is_err() {
            return;
        }
        if incoming.send(frame).await.is_err() {
            // The local peer was removed. Let the writer flush its last notice.
            std::future::pending::<()>().await;
        }
    }
}

async fn write_frames(mut stream: SendStream, mut outgoing: mpsc::Receiver<Vec<u8>>) -> bool {
    while let Some(frame) = outgoing.recv().await {
        let Ok(length) = u32::try_from(frame.len()) else {
            return false;
        };
        if stream.write_u32(length).await.is_err() || stream.write_all(&frame).await.is_err() {
            return false;
        }
    }
    if stream.finish().is_err() {
        return false;
    }
    matches!(
        timeout(Duration::from_millis(500), stream.stopped()).await,
        Ok(Ok(None))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn until<T>(mut get: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(value) = get() {
                return value;
            }
            assert!(Instant::now() < deadline, "Timed out waiting for QUIC");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn pending_admission_releases_both_slots_at_deadline() {
        let total = Arc::new(Semaphore::new(1));
        let source = Arc::new(Semaphore::new(1));
        runtime().unwrap().block_on(async {
            let (_answer, admitted) = oneshot::channel();
            let permits = (
                Arc::clone(&total).try_acquire_owned().unwrap(),
                Arc::clone(&source).try_acquire_owned().unwrap(),
            );
            timeout(
                Duration::from_secs(1),
                wait_for_admission(admitted, permits, Duration::from_millis(5)),
            )
            .await
            .expect("admission deadline");
            assert_eq!(total.available_permits(), 1);
            assert_eq!(source.available_permits(), 1);
        });
    }

    #[test]
    fn session_certificate_authenticates_the_stream_before_admission() {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let (mut server, certificate) = Listener::bind(address).unwrap();
        let (_unrelated_server, other_certificate) = Listener::bind(address).unwrap();
        let mut untrusted = Client::new(&other_certificate)
            .unwrap()
            .connect(server.local_addr())
            .unwrap();
        until(|| match untrusted.try_recv() {
            Ok(_) => panic!("Another session's certificate was trusted"),
            Err(mpsc::error::TryRecvError::Disconnected) => Some(()),
            Err(mpsc::error::TryRecvError::Empty) => None,
        });
        assert!(server.accept().unwrap().is_none());
        assert!(Client::new("bad cert").is_err());

        let mut trusted = Client::new(&certificate)
            .unwrap()
            .connect(server.local_addr())
            .unwrap();
        let mut client = until(|| trusted.try_recv().ok());
        client.queue(b"join".to_vec()).unwrap();
        let mut peer = until(|| server.accept().unwrap());
        let frames = until(|| {
            let frames = peer.drain().unwrap();
            (!frames.is_empty()).then_some(frames)
        });
        assert_eq!(frames, [b"join".to_vec()]);
        peer.queue(b"refused".to_vec()).unwrap();
        drop(peer);
        let frames = until(|| {
            let frames = client.drain().unwrap();
            (!frames.is_empty()).then_some(frames)
        });
        assert_eq!(frames, [b"refused".to_vec()]);
    }

    #[test]
    fn invitation_pin_authenticates_the_same_certificate_on_quic() {
        let (mut server, certificate) = Listener::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let certificate = (0..certificate.len())
            .step_by(2)
            .map(|offset| u8::from_str_radix(&certificate[offset..offset + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let hash = forge_core::bytes_sha256(&certificate);
        let pin: [u8; 16] = hash.as_bytes()[..16].try_into().unwrap();
        let mut incorrect = pin;
        incorrect[0] ^= 1;
        let mut rejected = Client::with_pin(incorrect)
            .unwrap()
            .connect(server.local_addr())
            .unwrap();
        until(|| match rejected.try_recv() {
            Err(mpsc::error::TryRecvError::Disconnected) => Some(()),
            Err(mpsc::error::TryRecvError::Empty) => None,
            Ok(_) => panic!("Mismatched certificate was accepted"),
        });
        assert!(server.accept().unwrap().is_none());
        let mut attempt = Client::with_pin(pin)
            .unwrap()
            .connect(server.local_addr())
            .unwrap();
        let mut client = until(|| attempt.try_recv().ok());
        client.queue(b"test".to_vec()).unwrap();
        let mut peer = until(|| server.accept().unwrap());
        assert_eq!(
            until(|| {
                let frames = peer.drain().unwrap();
                (!frames.is_empty()).then_some(frames)
            }),
            [b"test".to_vec()]
        );
        assert!(peer.complete_admission());
        assert!(!peer.complete_admission());
    }

    #[test]
    fn source_admission_limit_preserves_active_streams_and_recovers_a_slot() {
        let (mut listener, certificate) =
            Listener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let endpoint = Client::new(&certificate).unwrap();
        let address = listener.local_addr();
        let mut active = Vec::with_capacity(1 + MAX_PENDING_PER_IP);
        for index in 0..=MAX_PENDING_PER_IP {
            let mut attempt = endpoint.connect(address).unwrap();
            let mut client = until(|| attempt.try_recv().ok());
            client.queue(b"open".to_vec()).unwrap();
            let mut peer = until(|| listener.accept().unwrap());
            assert_eq!(
                until(|| {
                    let frames = peer.drain().unwrap();
                    (!frames.is_empty()).then_some(frames)
                }),
                [b"open".to_vec()]
            );
            if index == 0 {
                assert!(peer.complete_admission());
            }
            active.push((client, peer));
        }

        let mut excess = endpoint.connect(address).unwrap();
        for (index, (_, peer)) in active.iter_mut().enumerate() {
            peer.queue(vec![u8::try_from(index).unwrap()]).unwrap();
        }
        until(|| match excess.try_recv() {
            Ok(_) => panic!("the listener exceeded its pending admission limit for one source"),
            Err(mpsc::error::TryRecvError::Disconnected) => Some(()),
            Err(mpsc::error::TryRecvError::Empty) => None,
        });
        assert!(listener.accept().unwrap().is_none());
        for (index, (client, _)) in active.iter_mut().enumerate() {
            assert_eq!(
                until(|| {
                    let frames = client.drain().unwrap();
                    (!frames.is_empty()).then_some(frames)
                }),
                [vec![u8::try_from(index).unwrap()]]
            );
        }

        let (departed, mut departed_peer) = active.pop().unwrap();
        departed.connection().close(0u32.into(), b"Player left");
        until(|| departed_peer.drain().is_err().then_some(()));
        let mut recovering = endpoint.connect(address).unwrap();
        let mut replacement = until(|| match recovering.try_recv() {
            Ok(link) => Some(link),
            Err(mpsc::error::TryRecvError::Disconnected) => {
                recovering = endpoint.connect(address).unwrap();
                None
            }
            Err(mpsc::error::TryRecvError::Empty) => None,
        });
        replacement.queue(b"resume".to_vec()).unwrap();
        let mut peer = until(|| listener.accept().unwrap());
        assert_eq!(
            until(|| {
                let frames = peer.drain().unwrap();
                (!frames.is_empty()).then_some(frames)
            }),
            [b"resume".to_vec()]
        );
    }

    #[test]
    fn final_notice_is_written_before_the_link_closes() {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let (mut server, certificate) = Listener::bind(address).unwrap();
        let mut attempt = Client::new(&certificate)
            .unwrap()
            .connect(server.local_addr())
            .unwrap();
        let mut client = until(|| attempt.try_recv().ok());
        client.queue(b"join".to_vec()).unwrap();
        let mut peer = until(|| server.accept().unwrap());
        assert_eq!(
            until(|| {
                let frames = peer.drain().unwrap();
                (!frames.is_empty()).then_some(frames)
            }),
            [b"join".to_vec()]
        );
        peer.queue(b"closed".to_vec()).unwrap();
        assert!(peer.finish_notice(Instant::now() + Duration::from_secs(2)));
        assert_eq!(
            until(|| {
                let frames = client.drain().unwrap();
                (!frames.is_empty()).then_some(frames)
            }),
            [b"closed".to_vec()]
        );
        assert!(!peer.finish_notice(Instant::now() + Duration::from_secs(1)));
    }

    #[test]
    fn moves_both_ways_alongside_a_reliable_command() {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let (mut server, certificate) = Listener::bind(address).unwrap();
        let mut attempt = Client::new(&certificate)
            .unwrap()
            .connect(server.local_addr())
            .unwrap();
        let mut client = until(|| attempt.try_recv().ok());
        client.queue(b"join".to_vec()).unwrap();
        let mut peer = until(|| server.accept().unwrap());
        assert!(client.supports_motion_datagrams());
        assert!(peer.supports_motion_datagrams());
        assert_eq!(
            until(|| {
                let frames = peer.drain().unwrap();
                (!frames.is_empty()).then_some(frames)
            }),
            [b"join".to_vec()]
        );

        let input = MotionInput {
            sequence: 4,
            axis: [1.0, 0.0],
            heading: 1.0,
            sprint: false,
            motion_started_us: 123,
        };
        client.queue_motion(&MotionDatagram::Input(input)).unwrap();
        assert!(matches!(
            until(|| peer.receive_motion()),
            MotionDatagram::Input(found) if found == input
        ));
        let state = MotionState::new(
            17,
            2,
            [super::super::motion::MotionPlayer {
                position: [3.0, 0.0, 0.0],
                heading: 1.0,
                applied: input.sequence,
                motion_started_us: input.motion_started_us,
            }; forge_gameplay::MAX_COOPERATIVE_PLAYERS]
                .into_iter(),
        )
        .unwrap();
        peer.queue_motion(&MotionDatagram::State(state)).unwrap();
        peer.queue(b"confirmed".to_vec()).unwrap();
        assert!(matches!(
            until(|| client.receive_motion()),
            MotionDatagram::State(found) if found == state
        ));
        assert_eq!(
            until(|| {
                let frames = client.drain().unwrap();
                (!frames.is_empty()).then_some(frames)
            }),
            [b"confirmed".to_vec()]
        );
    }

    #[test]
    fn keeps_the_stream_when_the_peer_disables_datagrams() {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let (mut server, certificate) = Listener::bind(address).unwrap();
        let mut old_client = Client::new(&certificate).unwrap();
        let mut config = TransportConfig::default();
        config.datagram_receive_buffer_size(None);
        old_client.0.transport_config(Arc::new(config));
        let mut attempt = old_client.connect(server.local_addr()).unwrap();
        let mut client = until(|| attempt.try_recv().ok());
        client.queue(b"join".to_vec()).unwrap();
        let mut peer = until(|| server.accept().unwrap());
        assert!(!peer.supports_motion_datagrams());
        assert_eq!(
            until(|| {
                let frames = peer.drain().unwrap();
                (!frames.is_empty()).then_some(frames)
            }),
            [b"join".to_vec()]
        );
    }
}
