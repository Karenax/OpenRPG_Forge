//! Optional local village suggestions. No service is contacted until consent,
//! an open visible dialogue, a public fact and an explicit port all coexist.
use crate::narrative_provider::{self, Broker, Context};
use bevy::prelude::*;
use forge_core::{CommandId, ContentHash, EntityId, player_preferences::NarrativeMode};
use forge_engine::{
    gameplay::GameplayRuntime,
    native_gameplay::{NarrativeCandidate, NarrativeStage, NarrativeStatus, NativeGameplayUiSet},
    player_controller::LocalPlayerPreferences,
};
use std::{sync::Mutex, time::Instant};

#[derive(Clone, Eq, PartialEq)]
struct Attempt {
    source: ContentHash,
    resident: EntityId,
    generation: u64,
    request_serial: u64,
    sequence: u64,
    mode: NarrativeMode,
    port: u16,
    language: String,
    model: String,
}

#[derive(Resource, Default)]
struct Assistant {
    broker: Option<Mutex<Broker>>,
    config: Option<(u16, String)>,
    attempt: Option<Attempt>,
    pending: Option<(Context, narrative_provider::village::Pending)>,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Assistant>()
        .add_systems(Update, update.after(NativeGameplayUiSet::Presentation));
}

fn explicitly_requested(stage: &NarrativeStage) -> bool {
    stage.resident.is_some() && stage.requested
}

fn changed_without_new_action(previous: Option<&Attempt>, current: &Attempt) -> bool {
    previous.is_some_and(|old| old.request_serial == current.request_serial && old != current)
}

fn cancel(assistant: &mut Assistant) {
    if let Some(broker) = assistant.broker.as_ref()
        && let Ok(mut broker) = broker.lock()
    {
        broker.set_enabled(false);
    }
    assistant.pending = None;
    assistant.attempt = None;
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn update(
    mut assistant: ResMut<Assistant>,
    mut stage: ResMut<NarrativeStage>,
    runtime: Option<Res<GameplayRuntime>>,
    preferences: Option<Res<LocalPlayerPreferences>>,
) {
    let (Some(runtime), Some(preferences), Some(resident)) = (runtime, preferences, stage.resident)
    else {
        cancel(&mut assistant);
        stage.candidate = None;
        stage.requested = false;
        stage.status = NarrativeStatus::Local;
        return;
    };
    let preferences = preferences.get();
    if !explicitly_requested(&stage) {
        cancel(&mut assistant);
        stage.candidate = None;
        return;
    }
    let mode = preferences.narrative.mode;
    if mode == NarrativeMode::Local {
        cancel(&mut assistant);
        stage.candidate = None;
        stage.requested = false;
        stage.status = NarrativeStatus::Local;
        return;
    }
    let Some(port) = preferences
        .narrative
        .local_port
        .filter(|_| !preferences.narrative.model.is_empty())
    else {
        cancel(&mut assistant);
        stage.candidate = None;
        stage.requested = false;
        stage.status = NarrativeStatus::Fallback;
        return;
    };
    let session = runtime.session();
    let attempt = Attempt {
        source: session.source_hash(),
        resident,
        generation: stage.generation,
        request_serial: stage.request_serial,
        sequence: session.state().sequence,
        mode,
        port,
        language: preferences.audio.language.clone(),
        model: preferences.narrative.model.clone(),
    };
    let context = Context {
        player: session.document().player,
        speaker: resident,
        presence: stage.generation,
        revision: session.state().sequence,
    };
    if changed_without_new_action(assistant.attempt.as_ref(), &attempt) {
        cancel(&mut assistant);
        stage.candidate = None;
        stage.requested = false;
        stage.status = NarrativeStatus::Local;
        return;
    }
    if assistant.attempt.as_ref() != Some(&attempt) {
        submit(&mut assistant, &mut stage, &runtime, context, &attempt);
    }
    if assistant.pending.is_some() {
        receive(&mut assistant, &mut stage, &runtime, context, &attempt);
    }
}

fn submit(
    assistant: &mut Assistant,
    stage: &mut NarrativeStage,
    runtime: &GameplayRuntime,
    context: Context,
    attempt: &Attempt,
) {
    let port = attempt.port;
    cancel(assistant);
    stage.candidate = None;
    stage.status = NarrativeStatus::Local;
    assistant.attempt = Some(attempt.clone());
    let now = Instant::now();
    let mode = match attempt.mode {
        NarrativeMode::Intent => narrative_provider::village::Mode::Intent,
        NarrativeMode::Wording => narrative_provider::village::Mode::Wording,
        NarrativeMode::Local => return,
    };
    let id = CommandId::deterministic(format!(
        "village/{}/{}/{}/{}/{}/{}",
        attempt.source,
        attempt.resident,
        attempt.generation,
        attempt.sequence,
        attempt.request_serial,
        port
    ));
    let Some((pending, request)) = narrative_provider::village::prepare(
        runtime.session(),
        context,
        id,
        mode,
        &attempt.language,
        now,
    ) else {
        stage.status = NarrativeStatus::Fallback;
        return;
    };
    let config = (port, attempt.model.clone());
    if assistant.config.as_ref() != Some(&config) || assistant.broker.is_none() {
        // The blocking client is constructed, used and dropped by the worker.
        let model = attempt.model.clone();
        let mut transport = None;
        assistant.broker = Broker::new(move |request, cancellation| {
            if transport.is_none() {
                transport = narrative_provider::local::LocalTransport::new(port, &model);
            }
            transport.as_mut()?.request(request, cancellation)
        })
        .ok()
        .map(Mutex::new);
        assistant.config = Some(config);
    }
    let submitted = assistant
        .broker
        .as_ref()
        .and_then(|broker| broker.lock().ok())
        .is_some_and(|mut broker| {
            broker.set_enabled(true);
            broker.try_submit(request, now)
        });
    if submitted {
        assistant.pending = Some((context, pending));
        stage.status = NarrativeStatus::Pending;
    } else {
        stage.status = NarrativeStatus::Fallback;
    }
}

fn receive(
    assistant: &mut Assistant,
    stage: &mut NarrativeStage,
    runtime: &GameplayRuntime,
    context: Context,
    attempt: &Attempt,
) {
    let now = Instant::now();
    let mut replies = Vec::new();
    let waiting = if let Some(broker) = assistant.broker.as_ref()
        && let Ok(mut broker) = broker.lock()
    {
        broker.poll(
            now,
            |current| current == context,
            |_, text| replies.push(text),
        );
        broker.has_pending(context)
    } else {
        false
    };
    if let Some(text) = replies.pop() {
        let Some((old_context, pending)) = assistant.pending.take() else {
            return;
        };
        if old_context == context
            && let Some((reply, elapsed)) = pending.accept(runtime.session(), &text, now)
        {
            let generation = stage.generation;
            stage.candidate = Some(NarrativeCandidate {
                resident: attempt.resident,
                generation,
                sequence: attempt.sequence,
                cause: reply.cause,
                mode: attempt.mode,
                port: attempt.port,
                model: attempt.model.clone(),
                language: attempt.language.clone(),
                text,
                latency_ms: elapsed,
            });
            stage.status = NarrativeStatus::Assisted;
        } else {
            stage.status = NarrativeStatus::Fallback;
        }
    } else if !waiting {
        assistant.pending = None;
        stage.status = NarrativeStatus::Fallback;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_request_without_explicit_action_and_current_resident() {
        let mut stage = NarrativeStage::default();
        assert!(!explicitly_requested(&stage));
        stage.resident = Some(EntityId::deterministic("resident"));
        assert!(!explicitly_requested(&stage));
        stage.requested = true;
        assert!(explicitly_requested(&stage));
        stage.resident = None;
        assert!(!explicitly_requested(&stage));
    }

    #[test]
    fn changed_state_requires_another_deliberate_action() {
        let prior = Attempt {
            source: ContentHash::from_bytes([1; 32]),
            resident: EntityId::deterministic("resident"),
            generation: 1,
            request_serial: 2,
            sequence: 3,
            mode: NarrativeMode::Intent,
            port: 12_345,
            language: "fr".into(),
            model: "local".into(),
        };
        let mut next = prior.clone();
        assert!(!changed_without_new_action(Some(&prior), &next));
        next.sequence += 1;
        assert!(changed_without_new_action(Some(&prior), &next));
        next.request_serial += 1;
        assert!(!changed_without_new_action(Some(&prior), &next));
        assert!(!changed_without_new_action(None, &next));
    }
}
