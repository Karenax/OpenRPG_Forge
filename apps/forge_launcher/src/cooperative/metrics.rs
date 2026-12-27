use forge_delivery::cooperative_status::{
    Datagram, Destination, MAX_AGE_MS, MAX_DATAGRAM, SimulationStatus, TELEMETRY_VERSION,
    authority::AuthorityRecord,
    polling::{StatusReader, Token},
    unix_millis,
};
use forge_launcher_frontend::CooperativeResources;
#[cfg(all(windows, feature = "standalone"))]
use forge_launcher_frontend::CpuInterval;
use std::{
    net::UdpSocket,
    path::Path,
    time::{Duration, Instant},
};

pub(super) struct StatusSample {
    pub(super) sampled_at_ms: u64,
    pub(super) simulation: SimulationStatus,
}

pub(super) struct AttachedObservation {
    reader: StatusReader,
    token: Token,
    pid: u32,
    current: Option<Datagram>,
}

impl AttachedObservation {
    pub(super) fn attach(record: &AuthorityRecord) -> Result<Self, String> {
        let reader = StatusReader::connect(record.status, record.token)
            .map_err(|error| error.to_string())?;
        let mut status = Self {
            reader,
            token: record.token,
            pid: record.pid,
            current: None,
        };
        status.request()?;
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline {
            if let Some(sample) = status.reader.receive().map_err(|error| error.to_string())? {
                status.record(&sample);
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err("Le serveur ne répond pas à la reprise de l’administration.".into())
    }

    fn request(&mut self) -> Result<(), String> {
        let mut challenge = [0; 16];
        getrandom::fill(&mut challenge).map_err(|error| error.to_string())?;
        self.reader
            .request(challenge)
            .map_err(|error| error.to_string())
    }

    fn record(&mut self, sample: &[u8]) {
        if let Some(now) = unix_millis()
            && let Ok(packet) = serde_json::from_slice(sample)
        {
            accept(&mut self.current, packet, self.token, self.pid, now);
        }
    }

    pub(super) fn latest(&mut self) -> Option<StatusSample> {
        if let Ok(Some(sample)) = self.reader.receive() {
            self.record(&sample);
        }
        let _ = self.request();
        current_status(self.current.as_ref(), unix_millis()?)
    }
}

pub(super) struct Observation {
    socket: UdpSocket,
    nonce: [u8; 16],
    current: Option<Datagram>,
}

impl Observation {
    pub(super) fn new() -> Option<(Self, Destination)> {
        let socket = UdpSocket::bind("127.0.0.1:0").ok()?;
        socket.set_nonblocking(true).ok()?;
        let mut nonce = [0; 16];
        getrandom::fill(&mut nonce).ok()?;
        let address = socket.local_addr().ok()?;
        Some((
            Self {
                socket,
                nonce,
                current: None,
            },
            Destination { address, nonce },
        ))
    }

    pub(super) fn latest(&mut self, pid: u32) -> Option<StatusSample> {
        let now = unix_millis()?;
        let mut bytes = [0; MAX_DATAGRAM + 1];
        for _ in 0..16 {
            let Ok((count, from)) = self.socket.recv_from(&mut bytes) else {
                break;
            };
            if count <= MAX_DATAGRAM
                && from.ip().is_loopback()
                && let Ok(sample) = serde_json::from_slice(&bytes[..count])
            {
                self.accept(sample, pid, now);
            }
        }
        current_status(self.current.as_ref(), now)
    }

    fn accept(&mut self, sample: Datagram, pid: u32, now: u64) {
        accept(&mut self.current, sample, self.nonce, pid, now);
    }
}

fn accept(current: &mut Option<Datagram>, sample: Datagram, token: Token, pid: u32, now: u64) {
    if sample.nonce == token
        && sample.pid == pid
        && sample.version == TELEMETRY_VERSION
        && fresh(sample.sampled_at_ms, now)
        && current.as_ref().is_none_or(|latest| {
            !fresh(latest.sampled_at_ms, now) || latest.sampled_at_ms < sample.sampled_at_ms
        })
    {
        *current = Some(sample);
    }
}

fn current_status(current: Option<&Datagram>, now: u64) -> Option<StatusSample> {
    current
        .filter(|latest| fresh(latest.sampled_at_ms, now))
        .map(|latest| StatusSample {
            sampled_at_ms: latest.sampled_at_ms,
            simulation: latest.simulation.clone(),
        })
}

fn fresh(sample: u64, now: u64) -> bool {
    sample <= now && now - sample <= MAX_AGE_MS
}

#[cfg(all(windows, feature = "standalone"))]
#[derive(Clone, Copy)]
struct CpuSample {
    at: Instant,
    wall_ms: Option<u64>,
    total: Duration,
}

#[derive(Default)]
pub(super) struct ResourceProbe {
    #[cfg(all(windows, feature = "standalone"))]
    previous: Option<CpuSample>,
}

impl ResourceProbe {
    #[cfg(all(windows, feature = "standalone"))]
    pub(super) fn read(&mut self, pid: u32, campaign: &Path) -> CooperativeResources {
        use std::time::{Duration, Instant};
        use winsafe::{HPROCESS, co::PROCESS};

        let process =
            HPROCESS::OpenProcess(PROCESS::QUERY_INFORMATION | PROCESS::VM_READ, false, pid).ok();
        let resident_bytes = process.as_ref().and_then(|handle| {
            u64::try_from(handle.GetProcessMemoryInfo().ok()?.WorkingSetSize).ok()
        });
        let cpu = process.as_ref().and_then(|handle| {
            let at = Instant::now();
            let wall_ms = unix_millis();
            let (_, _, kernel, user) = handle.GetProcessTimes().ok()?;
            let units = u64::from(kernel).saturating_add(u64::from(user));
            let total = Duration::from_nanos(units.saturating_mul(100));
            let previous = self.previous.replace(CpuSample { at, wall_ms, total })?;
            let wall = at.duration_since(previous.at);
            if wall.is_zero() {
                return None;
            }
            let percent =
                100.0 * total.checked_sub(previous.total)?.as_secs_f64() / wall.as_secs_f64();
            let interval = match (previous.wall_ms, wall_ms) {
                (Some(start_ms), Some(end_ms))
                    if end_ms > start_ms
                        && u128::from(end_ms - start_ms).abs_diff(wall.as_millis()) <= 10 =>
                {
                    Some(CpuInterval { start_ms, end_ms })
                }
                _ => None,
            };
            Some((percent, interval))
        });
        let (cpu_percent_one_core, cpu_interval) = cpu.unzip();
        let campaign_free_bytes = campaign.to_str().and_then(|directory| {
            let mut free = 0;
            winsafe::GetDiskFreeSpaceEx(Some(directory), Some(&mut free), None, None).ok()?;
            Some(free)
        });
        CooperativeResources {
            cpu_percent_one_core,
            cpu_interval: cpu_interval.flatten(),
            resident_bytes,
            campaign_free_bytes,
        }
    }

    #[cfg(not(all(windows, feature = "standalone")))]
    pub(super) fn read(&mut self, _pid: u32, _campaign: &Path) -> CooperativeResources {
        CooperativeResources::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_requires_fresh_data_from_the_host_instance() {
        let (mut observation, destination) = Observation::new().unwrap();
        let now = 15_000;
        let sample = |pid, nonce, timestamp| Datagram {
            version: TELEMETRY_VERSION,
            nonce,
            pid,
            sampled_at_ms: timestamp,
            simulation: SimulationStatus {
                online: vec![true, false],
                uptime_seconds: 10,
                ticks_per_second: 60.0,
                step_p95_us: 500,
                step_p99_us: 800,
                missed_deadlines: 0,
                saving: false,
                last_save_ago_seconds: None,
                network: None,
            },
        };
        for foreign in [
            sample(5, destination.nonce, now),
            sample(4, [0; 16], now),
            sample(4, destination.nonce, now + 1),
            sample(4, destination.nonce, now - MAX_AGE_MS - 1),
        ] {
            observation.accept(foreign, 4, now);
        }
        assert!(observation.current.is_none());
        observation.accept(sample(4, destination.nonce, now), 4, now);
        observation.accept(sample(4, destination.nonce, now - 1), 4, now);
        let current = current_status(observation.current.as_ref(), now).unwrap();
        assert_eq!(current.sampled_at_ms, now);
        assert_eq!(current.simulation.step_p99_us, 800);
        assert!(current_status(observation.current.as_ref(), now + MAX_AGE_MS + 1).is_none());
        assert_eq!(observation.current.unwrap().sampled_at_ms, now);
    }
}
