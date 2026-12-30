//! Optional presentation advice for the native authority. The caller presents the
//! authored dialogue immediately and can use accepted advice while that view is current.

pub mod local;
pub mod village;

use forge_core::{CommandId, EntityId};
use serde::{Deserialize, Serialize};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

const QUEUED_REQUESTS: usize = 4;
const MAX_TEXT_BYTES: usize = 1_024;
const MAX_REPLY_BYTES: usize = 8_192;
const MAX_WAIT: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    RephraseHint,
    VillageIntent,
    VillageWording,
}

/// The authority owns the counters. Change `presence` when a connection is
/// replaced and `revision` when the speaker, zone or quest context changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Context {
    pub player: EntityId,
    pub speaker: EntityId,
    pub presence: u64,
    pub revision: u64,
}

pub struct Request {
    pub id: CommandId,
    pub context: Context,
    pub capability: Capability,
    pub language: String,
    pub authored_hint: String,
    pub deadline: Instant,
}

/// The provider should stop its own I/O at the deadline or on cancellation.
/// The authority enforces both when it considers a result for display.
#[derive(Clone)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    id: CommandId,
    capability: Capability,
    text: String,
}

struct Work {
    request: Request,
    cancellation: Cancellation,
}

struct Pending {
    context: Context,
    deadline: Instant,
    cancellation: Cancellation,
}

struct Finished {
    cancellation: Cancellation,
    text: Option<String>,
}

/// One worker per authority, one in-flight provider call and bounded queues.
/// Keep the same broker across host enable/disable changes.
pub struct Broker {
    requests: SyncSender<Work>,
    replies: Receiver<Finished>,
    pending: Vec<Pending>,
    enabled: bool,
}

impl Broker {
    /// Spawn the provider worker. A provider returns bounded JSON bytes or
    /// `None` on failure. Calls and response parsing happen on the worker.
    ///
    /// # Errors
    /// Returns an error if the worker cannot start.
    pub fn new(
        mut provider: impl FnMut(&Request, &Cancellation) -> Option<Vec<u8>> + Send + 'static,
    ) -> io::Result<Self> {
        let (requests, work) = mpsc::sync_channel::<Work>(QUEUED_REQUESTS);
        let (finished, replies) = mpsc::sync_channel(QUEUED_REQUESTS + 1);
        thread::Builder::new()
            .name("forge-narrative-provider".into())
            .spawn(move || {
                while let Ok(Work {
                    request,
                    cancellation,
                }) = work.recv()
                {
                    if cancellation.is_cancelled() || request.deadline <= Instant::now() {
                        continue;
                    }
                    let text = provider(&request, &cancellation)
                        .and_then(|bytes| validate_reply(&request, &bytes));
                    if !cancellation.is_cancelled() && request.deadline > Instant::now() {
                        let _ = finished.try_send(Finished { cancellation, text });
                    }
                }
            })?;
        Ok(Self {
            requests,
            replies,
            pending: Vec::with_capacity(QUEUED_REQUESTS + 1),
            enabled: false,
        })
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.cancel_pending();
        }
    }

    /// Offer only an authored hint already allowed by the module and current
    /// gameplay rules. A full queue, invalid input or disabled provider keeps
    /// the authored text in use. At most one request is pending per player.
    #[must_use]
    pub fn try_submit(&mut self, mut request: Request, now: Instant) -> bool {
        if !self.enabled
            || self.pending.len() == QUEUED_REQUESTS + 1
            || self
                .pending
                .iter()
                .any(|entry| entry.context.player == request.context.player)
            || request.deadline <= now
            || request.language.is_empty()
            || request.language.len() > 35
            || !request
                .language
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            || !valid_text(&request.authored_hint)
        {
            return false;
        }
        let wait = match request.capability {
            Capability::RephraseHint => MAX_WAIT,
            Capability::VillageIntent | Capability::VillageWording => {
                Duration::from_millis(u64::from(forge_gameplay::VILLAGE_REPLY_TIMEOUT_MS))
            }
        };
        request.deadline = request.deadline.min(now + wait);
        let cancellation = Cancellation(Arc::new(AtomicBool::new(false)));
        let pending = Pending {
            context: request.context,
            deadline: request.deadline,
            cancellation: cancellation.clone(),
        };
        if self
            .requests
            .try_send(Work {
                request,
                cancellation,
            })
            .is_err()
        {
            return false;
        }
        self.pending.push(pending);
        true
    }

    /// Drain presentable replies without waiting. `is_current` must reflect
    /// authoritative presence and context, including a still-open dialogue.
    pub fn poll(
        &mut self,
        now: Instant,
        mut is_current: impl FnMut(Context) -> bool,
        mut present: impl FnMut(Context, String),
    ) {
        self.pending.retain(|entry| {
            let current = entry.deadline > now && is_current(entry.context);
            if !current {
                entry.cancellation.cancel();
            }
            current
        });
        for _ in 0..=QUEUED_REQUESTS {
            let Ok(finished) = self.replies.try_recv() else {
                break;
            };
            let Some(index) = self
                .pending
                .iter()
                .position(|entry| Arc::ptr_eq(&entry.cancellation.0, &finished.cancellation.0))
            else {
                continue;
            };
            let entry = self.pending.swap_remove(index);
            if let Some(text) = finished.text {
                present(entry.context, text);
            }
        }
    }

    /// Whether a still-current request is awaiting a provider result.
    #[must_use]
    pub fn has_pending(&self, context: Context) -> bool {
        self.pending.iter().any(|entry| entry.context == context)
    }

    fn cancel_pending(&mut self) {
        for entry in self.pending.drain(..) {
            entry.cancellation.cancel();
        }
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        self.cancel_pending();
    }
}

fn valid_text(text: &str) -> bool {
    text.len() <= MAX_TEXT_BYTES && !text.trim().is_empty() && !text.chars().any(char::is_control)
}

fn validate_reply(request: &Request, bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_REPLY_BYTES {
        return None;
    }
    let reply: Reply = serde_json::from_slice(bytes).ok()?;
    (reply.id == request.id && reply.capability == request.capability && valid_text(&reply.text))
        .then_some(reply.text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(label: &str, now: Instant) -> Request {
        Request {
            id: CommandId::deterministic(label),
            context: Context {
                player: EntityId::deterministic(label),
                speaker: EntityId::deterministic("guide"),
                presence: 1,
                revision: 2,
            },
            capability: Capability::RephraseHint,
            language: "fr-FR".into(),
            authored_hint: "Cherchez près de la porte.".into(),
            deadline: now + MAX_WAIT,
        }
    }

    fn reply(request: &Request) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "id": request.id,
            "capability": request.capability,
            "text": "Regardez du côté de la porte."
        }))
        .unwrap()
    }

    fn drain(broker: &mut Broker, is_current: impl Fn(Context) -> bool) -> Vec<(Context, String)> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut displayed = Vec::new();
        while !broker.pending.is_empty() {
            let now = Instant::now();
            assert!(now < deadline);
            broker.poll(now, &is_current, |context, text| {
                displayed.push((context, text));
            });
            thread::yield_now();
        }
        displayed
    }

    #[test]
    fn correlates_and_displays_only_the_current_valid_answer() {
        let mut broker = Broker::new(|request, _| Some(reply(request))).unwrap();
        let now = Instant::now();
        assert!(!broker.try_submit(request("disabled", now), now));
        broker.set_enabled(true);
        let visible = request("visible", now);
        let context = visible.context;
        assert!(broker.try_submit(visible, now));
        assert!(!broker.try_submit(request("visible", now), now));
        assert_eq!(
            drain(&mut broker, |current| current == context),
            [(context, "Regardez du côté de la porte.".into())]
        );
        let now = Instant::now();
        assert!(broker.try_submit(request("replaced player", now), now));
        assert!(drain(&mut broker, |current| current.presence == 2).is_empty());
        let now = Instant::now();
        assert!(broker.try_submit(request("quest advanced", now), now));
        assert!(drain(&mut broker, |current| current.revision == 3).is_empty());
    }

    #[test]
    fn rejects_unavailable_incoherent_and_unbounded_replies() {
        let mut broker = Broker::new(|_, _| None).unwrap();
        broker.set_enabled(true);
        let now = Instant::now();
        let wanted = request("unavailable", now);
        assert!(broker.try_submit(wanted, now));
        assert!(drain(&mut broker, |_| true).is_empty());

        let wanted = request("contract", now);
        let valid = serde_json::from_slice::<serde_json::Value>(&reply(&wanted)).unwrap();
        for (key, value) in [
            ("text", json!("")),
            ("text", json!("\u{0007}")),
            ("text", json!("x".repeat(MAX_TEXT_BYTES + 1))),
            ("id", json!(CommandId::deterministic("another request"))),
            ("capability", json!("grant_item")),
            ("effects", json!(["grant_item"])),
        ] {
            let mut malformed = valid.clone();
            malformed[key] = value;
            assert!(validate_reply(&wanted, &serde_json::to_vec(&malformed).unwrap()).is_none());
        }
        assert!(validate_reply(&wanted, &vec![b'x'; MAX_REPLY_BYTES + 1]).is_none());
    }

    #[test]
    fn slow_provider_has_bounded_capacity_and_is_cancelled_without_waiting() {
        let (started, running) = mpsc::channel();
        let (release, unblock) = mpsc::channel();
        let mut broker = Broker::new(move |request, cancellation| {
            started.send(cancellation.clone()).unwrap();
            unblock.recv().ok()?;
            Some(reply(request))
        })
        .unwrap();
        broker.set_enabled(true);
        let now = Instant::now();
        let mut first = request("running provider", now);
        first.deadline = now + Duration::from_secs(60);
        assert!(broker.try_submit(first, now));
        let cancellation = running.recv_timeout(Duration::from_secs(2)).unwrap();
        for index in 0..QUEUED_REQUESTS {
            assert!(broker.try_submit(request(&format!("queued {index}"), now), now));
        }
        assert!(!broker.try_submit(request("back pressure", now), now));
        assert!(!cancellation.is_cancelled());
        broker.poll(now + MAX_WAIT, |_| true, |_, _| panic!("expired reply"));
        assert!(cancellation.is_cancelled());
        assert!(broker.pending.is_empty());
        drop(broker);
        release.send(()).unwrap();
    }
}
