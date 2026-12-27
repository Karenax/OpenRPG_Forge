//! Sample the authority without blocking its simulation on launcher I/O.
use forge_delivery::cooperative_status::{
    Datagram, Destination, MAX_DATAGRAM, NetworkStatus, SimulationStatus, TELEMETRY_ENV,
    TELEMETRY_VERSION,
    polling::{StatusServer, Token},
    unix_millis,
};
use quinn::{Connection, ConnectionStats};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    net::UdpSocket,
    sync::mpsc::{SyncSender, sync_channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

// Two measured hours, plus room for warm-up and dashboard transitions.
const MAX_TRACE_WINDOWS: usize = 8_100;

pub(super) struct StatusPublisher {
    sender: SyncSender<PendingStatus>,
    trace_worker: Option<JoinHandle<io::Result<()>>>,
    since: Instant,
    window_start: Instant,
    last_tick: u64,
    window_start_tick: u64,
    missed_deadlines: u64,
    steps: Vec<Duration>,
}

struct PendingStatus {
    sampled_at_ms: u64,
    simulation: SimulationStatus,
    connections: Vec<(u64, Connection)>,
    step_window: Option<StepWindow>,
}

#[derive(serde::Serialize)]
struct StepWindow {
    sampled_at_ms: u64,
    first_tick: u64,
    last_tick: u64,
    missed_deadlines: u64,
    durations_ns: Vec<u64>,
}

#[derive(Default)]
struct NetworkSampler {
    previous: Vec<(u64, ConnectionStats)>,
    sampled_at: Option<Instant>,
}

impl NetworkSampler {
    #[allow(clippy::cast_precision_loss, reason = "only display rates and ratios")]
    fn sample(
        &mut self,
        now: Instant,
        current: Vec<(u64, ConnectionStats)>,
    ) -> Option<NetworkStatus> {
        let elapsed = self
            .sampled_at
            .replace(now)
            .and_then(|previous| now.checked_duration_since(previous))
            .filter(|elapsed| !elapsed.is_zero());
        let mut receive = 0.0;
        let mut send = 0.0;
        let mut complete_interval = !current.is_empty() && elapsed.is_some();
        let mut sent_packets = 0_u64;
        let mut lost_packets = 0_u64;
        let mut worst_rtt = 0_u64;
        for (id, stats) in &current {
            worst_rtt =
                worst_rtt.max(u64::try_from(stats.path.rtt.as_micros()).unwrap_or(u64::MAX));
            sent_packets = sent_packets.saturating_add(
                stats
                    .path
                    .sent_packets
                    .saturating_sub(stats.path.sent_plpmtud_probes),
            );
            lost_packets = lost_packets.saturating_add(stats.path.lost_packets);
            let delta = self
                .previous
                .iter()
                .find(|(previous_id, _)| previous_id == id)
                .and_then(|(_, before)| {
                    Some((
                        stats.udp_rx.bytes.checked_sub(before.udp_rx.bytes)?,
                        stats.udp_tx.bytes.checked_sub(before.udp_tx.bytes)?,
                    ))
                });
            if let (Some((received, sent)), Some(elapsed)) = (delta, elapsed) {
                receive += 8.0 * received as f64 / elapsed.as_secs_f64();
                send += 8.0 * sent as f64 / elapsed.as_secs_f64();
            } else {
                complete_interval = false;
            }
        }
        // A departed connection silently shrinks the aggregate, so the interval
        // only counts when the roster it started with is still whole.
        complete_interval &= self
            .previous
            .iter()
            .all(|(previous_id, _)| current.iter().any(|(id, _)| id == previous_id));
        self.previous = current;
        (!self.previous.is_empty()).then_some(NetworkStatus {
            worst_rtt_us: worst_rtt,
            receive_bits_per_second: complete_interval.then_some(receive),
            send_bits_per_second: complete_interval.then_some(send),
            // The loss detector can declare losses for packets sent earlier.
            // The cumulative path counters share the same lifetime.
            loss_percent: (sent_packets > 0 && lost_packets <= sent_packets)
                .then(|| 100.0 * lost_packets as f64 / sent_packets as f64),
        })
    }
}

impl StatusPublisher {
    pub(super) fn new(
        start: Instant,
        tick: u64,
        authority: Option<(Token, StatusServer)>,
        trace: Option<File>,
    ) -> io::Result<Option<Self>> {
        let legacy = legacy_destination();
        if legacy.is_none() && authority.is_none() && trace.is_none() {
            return Ok(None);
        }
        let trace_enabled = trace.is_some();
        let (sender, receiver) = sync_channel::<PendingStatus>(1);
        let worker = thread::Builder::new()
            .name("forge-server-status".into())
            .spawn(move || {
                let mut network = NetworkSampler::default();
                let mut trace = trace.map(BufWriter::new);
                let mut trace_result = Ok(());
                let mut windows = 0;
                while let Ok(pending) = receiver.recv() {
                    let encode = |nonce, simulation| {
                        serde_json::to_vec(&Datagram {
                            version: TELEMETRY_VERSION,
                            nonce,
                            pid: std::process::id(),
                            sampled_at_ms: pending.sampled_at_ms,
                            simulation,
                        })
                    };
                    if let Some((destination, socket)) = &legacy
                        && let Ok(bytes) = encode(destination.nonce, pending.simulation.clone())
                        && bytes.len() <= MAX_DATAGRAM
                    {
                        let _ = socket.send(&bytes);
                    }
                    if let Some((token, endpoint)) = &authority {
                        let mut simulation = pending.simulation;
                        simulation.network = network.sample(
                            Instant::now(),
                            pending
                                .connections
                                .iter()
                                .map(|(id, connection)| (*id, connection.stats()))
                                .collect(),
                        );
                        if let Ok(bytes) = encode(*token, simulation) {
                            endpoint.try_publish(bytes);
                        }
                    }
                    if let (Some(writer), Some(window)) = (&mut trace, pending.step_window) {
                        trace_result = write_step_window(writer, &window, windows);
                        windows += 1;
                        if trace_result.is_err() {
                            trace = None;
                        }
                    }
                }
                trace_result?;
                trace.map_or(Ok(()), |mut writer| writer.flush())
            })?;
        Ok(Some(Self {
            sender,
            trace_worker: trace_enabled.then_some(worker),
            since: start,
            window_start: start,
            last_tick: tick,
            window_start_tick: tick,
            missed_deadlines: 0,
            steps: Vec::with_capacity(128),
        }))
    }

    pub(super) fn finish(self) -> io::Result<()> {
        drop(self.sender);
        if let Some(worker) = self.trace_worker {
            worker
                .join()
                .map_err(|_| io::Error::other("cooperative step trace worker stopped"))??;
        }
        Ok(())
    }

    pub(super) fn record_step(&mut self, tick: u64, duration: Duration, late: bool) {
        if tick > self.last_tick {
            self.last_tick = tick;
            if self.steps.len() < self.steps.capacity() {
                self.steps.push(duration);
            }
        }
        if late {
            self.missed_deadlines = self.missed_deadlines.saturating_add(1);
        }
    }

    pub(super) fn publish<'a>(
        &mut self,
        now: Instant,
        online: impl Iterator<Item = bool>,
        saving: bool,
        last_save: Option<Instant>,
        connections: impl Iterator<Item = (u64, &'a Connection)>,
    ) {
        let elapsed = now.duration_since(self.window_start);
        if elapsed < Duration::from_secs(1) || self.steps.is_empty() {
            return;
        }
        // Keep the trace ordered by simulation tick. The display needs only ranks.
        let step_durations_ns = self.trace_worker.is_some().then(|| {
            self.steps
                .iter()
                .map(|step| u64::try_from(step.as_nanos()).unwrap_or(u64::MAX))
                .collect()
        });
        self.steps.sort_unstable();
        let percentile = |rank: usize| {
            let index = (rank * self.steps.len()).div_ceil(100) - 1;
            u64::try_from(self.steps[index].as_micros()).unwrap_or(u64::MAX)
        };
        let tick_count = self.last_tick - self.window_start_tick;
        let simulation = SimulationStatus {
            online: online.collect(),
            uptime_seconds: now.duration_since(self.since).as_secs(),
            ticks_per_second: f64::from(u32::try_from(tick_count).unwrap_or(u32::MAX))
                / elapsed.as_secs_f64(),
            step_p95_us: percentile(95),
            step_p99_us: percentile(99),
            missed_deadlines: self.missed_deadlines,
            saving,
            last_save_ago_seconds: last_save.map(|saved| now.duration_since(saved).as_secs()),
            network: None,
        };
        if let Some(sampled_at_ms) = unix_millis() {
            let _ = self.sender.try_send(PendingStatus {
                sampled_at_ms,
                simulation,
                connections: connections
                    .map(|(id, connection)| (id, connection.clone()))
                    .collect(),
                step_window: step_durations_ns.map(|durations_ns| StepWindow {
                    sampled_at_ms,
                    first_tick: self.window_start_tick + 1,
                    last_tick: self.last_tick,
                    missed_deadlines: self.missed_deadlines,
                    durations_ns,
                }),
            });
        }
        self.window_start = now;
        self.window_start_tick = self.last_tick;
        self.steps.clear();
    }
}

fn write_step_window(
    writer: &mut impl Write,
    window: &StepWindow,
    windows_written: usize,
) -> io::Result<()> {
    if windows_written >= MAX_TRACE_WINDOWS {
        return Err(io::Error::other(
            "cooperative step trace window limit reached",
        ));
    }
    serde_json::to_writer(&mut *writer, window)?;
    writer.write_all(b"\n")
}

fn legacy_destination() -> Option<(Destination, UdpSocket)> {
    let value = std::env::var(TELEMETRY_ENV).ok()?;
    if value.len() > MAX_DATAGRAM {
        return None;
    }
    let destination: Destination = serde_json::from_str(&value).ok()?;
    if !destination.address.is_ipv4()
        || !destination.address.ip().is_loopback()
        || destination.address.port() == 0
    {
        return None;
    }
    let socket = UdpSocket::bind("127.0.0.1:0").ok()?;
    socket.connect(destination.address).ok()?;
    socket.set_nonblocking(true).ok()?;
    Some((destination, socket))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authority_step_trace_flushes_tick_range_and_all_rank_samples() {
        let fixture = crate::module_game::installed_fixture::Fixture::new();
        let path = fixture.root.join("cooperative-steps.jsonl");
        let start = Instant::now();
        let mut publisher =
            StatusPublisher::new(start, 20, None, Some(File::create_new(&path).unwrap()))
                .unwrap()
                .unwrap();
        publisher.record_step(21, Duration::from_nanos(650_201), false);
        publisher.record_step(22, Duration::from_nanos(340_102), true);
        publisher.publish(
            start + Duration::from_secs(1),
            [true, true].into_iter(),
            false,
            None,
            std::iter::empty(),
        );
        publisher.finish().unwrap();
        let trace = std::fs::read_to_string(path).unwrap();
        let window: serde_json::Value = serde_json::from_str(&trace).unwrap();
        assert!(trace.ends_with('\n'));
        assert_eq!(window["first_tick"], 21);
        assert_eq!(window["last_tick"], 22);
        assert_eq!(window["missed_deadlines"], 1);
        assert_eq!(
            window["durations_ns"],
            serde_json::json!([650_201, 340_102])
        );
    }

    #[test]
    fn quic_rates_wait_for_a_complete_interval_after_admission() {
        let now = Instant::now();
        let mut sampler = NetworkSampler::default();
        let mut stats = ConnectionStats::default();
        stats.udp_rx.bytes = 100;
        stats.udp_tx.bytes = 200;
        stats.path.rtt = Duration::from_micros(4600);
        stats.path.sent_packets = 102;
        stats.path.sent_plpmtud_probes = 2;
        stats.path.lost_packets = 1;

        let first = sampler.sample(now, vec![(7, stats)]).unwrap();
        assert_eq!(first.worst_rtt_us, 4600);
        assert_eq!(first.loss_percent, Some(1.0));
        assert_eq!(first.receive_bits_per_second, None);

        stats.udp_rx.bytes += 1000;
        stats.udp_tx.bytes += 4000;
        let second = sampler
            .sample(now + Duration::from_secs(2), vec![(7, stats)])
            .unwrap();
        assert_eq!(second.receive_bits_per_second, Some(4000.0));
        assert_eq!(second.send_bits_per_second, Some(16_000.0));

        let rejoined = sampler
            .sample(now + Duration::from_secs(3), vec![(10, stats)])
            .unwrap();
        assert_eq!(rejoined.send_bits_per_second, None);
        assert!(
            sampler
                .sample(now + Duration::from_secs(4), vec![])
                .is_none()
        );
    }

    #[test]
    fn quic_rates_wait_for_a_stable_roster_after_a_departure_and_return() {
        let now = Instant::now();
        let mut sampler = NetworkSampler::default();
        let mut first = ConnectionStats::default();
        first.udp_rx.bytes = 100;
        first.udp_tx.bytes = 200;
        first.path.rtt = Duration::from_micros(3_000);
        first.path.sent_packets = 10;
        first.path.lost_packets = 1;
        let mut second = ConnectionStats::default();
        second.udp_rx.bytes = 50;
        second.udp_tx.bytes = 60;
        second.path.rtt = Duration::from_micros(5_000);
        second.path.sent_packets = 5;

        assert!(
            sampler
                .sample(now, vec![(1, first), (2, second)])
                .unwrap()
                .receive_bits_per_second
                .is_none()
        );

        first.udp_rx.bytes += 1_000;
        first.udp_tx.bytes += 4_000;
        second.udp_rx.bytes += 1_000;
        second.udp_tx.bytes += 4_000;
        let stable = sampler
            .sample(now + Duration::from_secs(2), vec![(1, first), (2, second)])
            .unwrap();
        assert_eq!(stable.receive_bits_per_second, Some(8_000.0));
        assert_eq!(stable.send_bits_per_second, Some(32_000.0));

        first.udp_rx.bytes += 1_000;
        first.udp_tx.bytes += 4_000;
        let departed = sampler
            .sample(now + Duration::from_secs(4), vec![(1, first)])
            .unwrap();
        assert_eq!(departed.receive_bits_per_second, None);
        assert_eq!(departed.send_bits_per_second, None);
        assert_eq!(departed.worst_rtt_us, 3_000);
        assert_eq!(departed.loss_percent, Some(10.0));

        first.udp_rx.bytes += 1_000;
        first.udp_tx.bytes += 4_000;
        let alone = sampler
            .sample(now + Duration::from_secs(6), vec![(1, first)])
            .unwrap();
        assert_eq!(alone.receive_bits_per_second, Some(4_000.0));
        assert_eq!(alone.send_bits_per_second, Some(16_000.0));

        first.udp_rx.bytes += 1_000;
        first.udp_tx.bytes += 4_000;
        second.udp_rx.bytes += 1_000;
        second.udp_tx.bytes += 4_000;
        let returned = sampler
            .sample(now + Duration::from_secs(8), vec![(1, first), (2, second)])
            .unwrap();
        assert_eq!(returned.receive_bits_per_second, None);
        assert_eq!(returned.send_bits_per_second, None);
        assert_eq!(returned.worst_rtt_us, 5_000);
        assert_eq!(returned.loss_percent, Some(100.0 / 15.0));

        first.udp_rx.bytes += 1_000;
        first.udp_tx.bytes += 4_000;
        second.udp_rx.bytes += 1_000;
        second.udp_tx.bytes += 4_000;
        let restored = sampler
            .sample(now + Duration::from_secs(10), vec![(1, first), (2, second)])
            .unwrap();
        assert_eq!(restored.receive_bits_per_second, Some(8_000.0));
        assert_eq!(restored.send_bits_per_second, Some(32_000.0));
    }
}
