use super::GameView;
use forge_gameplay::{GameAction, GameSession, GameplayEvent};
use std::fmt::Write as _;

pub(super) fn append(
    session: &GameSession,
    view: &mut GameView,
    preferences: &forge_core::player_preferences::PlayerPreferences,
    spoken: Option<&crate::gameplay::audio::SpokenLine>,
) {
    let document = session.document();
    if let Ok(Some(presentation)) = session.cinematic_presentation() {
        view.actions.clear();
        view.dialogues.clear();
        let name = document
            .cinematic_definition(presentation.sequence)
            .map_or("Séquence", |sequence| sequence.name.as_str());
        let _ = write!(view.summary, "\nCinématique : {name}");
        let target = forge_gameplay::SoundTarget::Cue {
            cue: presentation.cue,
        };
        let track = document
            .audio
            .as_ref()
            .and_then(|audio| audio.binding(target, &preferences.audio.language));
        let voiced = preferences.audio.master > 0
            && preferences.audio.voice > 0
            && track.is_some_and(|entry| entry.clip.is_some() && entry.gain_percent > 0)
            && spoken.is_some_and(|line| line.audible == Some(target));
        if (preferences.subtitles || !voiced)
            && let Some(text) = track
                .and_then(|entry| entry.subtitle.as_deref())
                .or(presentation.text.as_deref())
        {
            let speaker = presentation
                .speaker
                .filter(|_| preferences.show_speaker)
                .and_then(|id| document.actor(id))
                .map(|actor| actor.name.as_str());
            append_cue_text(&mut view.summary, speaker, text);
        }
        view.actions
            .push(("Passer la cinématique".into(), GameAction::SkipCinematic));
        view.actions.push((
            "Interrompre la cinématique".into(),
            GameAction::InterruptCinematic,
        ));
        return;
    }
    let player = &session.state().actors[&document.player];
    if !player.active || player.vitality == 0 {
        return;
    }
    if let Some(pending) = session.state().pending_finale
        && let Some(script) = document.script_definition(pending.script)
    {
        let _ = write!(view.summary, "\nFin de scène en attente · {}", script.name);
        view.actions.push((
            format!("Réessayer {}", script.name),
            GameAction::RunScript {
                script: pending.script,
            },
        ));
    }
    if let Some(scripts) = &document.scripting {
        for script in &scripts.scripts {
            if document.is_cinematic_script(script.id) {
                continue;
            }
            view.actions.push((
                format!("Exécuter : {}", script.name),
                GameAction::RunScript { script: script.id },
            ));
        }
    }
    if session.state().pending_finale.is_none()
        && let Some(cinematics) = &document.cinematics
    {
        for sequence in &cinematics.sequences {
            view.actions.push((
                format!("Jouer : {}", sequence.name),
                GameAction::StartCinematic {
                    sequence: sequence.id,
                },
            ));
        }
    }
    if let Some(receipt) = session.state().receipts.last() {
        for event in &receipt.events {
            if let GameplayEvent::ScriptMessage { text, .. } = event {
                let _ = write!(view.summary, "\n{text}");
            }
        }
    }
}

fn append_cue_text(summary: &mut String, speaker: Option<&str>, text: &str) {
    summary.push('\n');
    if let Some(name) = speaker.filter(|name| !name.trim().is_empty()) {
        summary.push_str(name);
        summary.push_str(" : ");
    }
    summary.push_str(text);
}

#[cfg(test)]
mod tests {
    use super::append_cue_text;

    #[test]
    fn cinematic_text_only_marks_a_named_speaker() {
        let mut summary = String::new();
        append_cue_text(&mut summary, Some("Mara"), "Le pont est libre.");
        append_cue_text(&mut summary, None, "La nuit tombe.");
        append_cue_text(&mut summary, Some(" "), "Un pas résonne.");
        assert_eq!(
            summary,
            "\nMara : Le pont est libre.\nLa nuit tombe.\nUn pas résonne."
        );
    }
}
