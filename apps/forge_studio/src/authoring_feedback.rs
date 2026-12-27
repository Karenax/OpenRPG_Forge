//! Presentation only: preserve unknown diagnostics and native refusal semantics.

pub(super) fn event_kind_label(kind: &str) -> &'static str {
    match kind {
        "error" => "Erreur",
        "warning" => "Attention",
        "success" => "Réussite",
        "info" => "Information",
        _ => "Événement",
    }
}

pub(super) fn rejection(reason: String) -> String {
    match reason.as_str() {
        "Zone edit has no effect" => "Aucun changement à prévisualiser : ces valeurs sont déjà celles de la carte. Modifiez une valeur pour créer une retouche.".into(),
        "Stale zone command" => "La carte a changé depuis cette proposition. Reprenez ses valeurs, puis prévisualisez à nouveau.".into(),
        "authoring root must be an existing directory" => "L’espace de travail est inaccessible. Vérifiez son emplacement, puis réessayez.".into(),
        "world-sketch calibration is invalid" => "La calibration de la carte est invalide. Vérifiez que l’échelle est positive, ainsi que l’origine et l’orientation, puis prévisualisez à nouveau.".into(),
        "Managed workspace is unavailable" | "Managed workspace unavailable" => "L’espace de travail est indisponible. Revenez aux projets, puis réessayez de l’ouvrir.".into(),
        "stored document changed; reopen before saving" => "La version enregistrée a changé. Gardez cette fenêtre ouverte et examinez la version enregistrée avant de rouvrir le projet.".into(),
        _ => reason,
    }
}

#[derive(Clone)]
pub(super) struct ActionEvent {
    pub(super) kind: &'static str,
    pub(super) message: String,
}

pub(super) fn latest_action_issue(events: &[ActionEvent]) -> Option<String> {
    let event = events
        .iter()
        .rev()
        .find(|event| matches!(event.kind, "error" | "warning" | "success"))?;
    matches!(event.kind, "error" | "warning")
        .then(|| format!("{} · {}", event_kind_label(event.kind), event.message))
}

pub(super) fn visible_action_issues(
    save: Option<String>,
    recent: Option<String>,
) -> Option<String> {
    match (save, recent) {
        (Some(save), Some(recent)) if save != recent => Some(format!("{save}\n{recent}")),
        (Some(save), _) => Some(save),
        (None, recent) => recent,
    }
}

pub(super) fn save_issue_message(message: &str) -> String {
    format!("{} · {message}", event_kind_label("error"))
}

/// The detached window must not equate a synchronized session with application.
pub(super) fn atelier_status(status: &str, busy: bool, preview_ready: bool) -> String {
    if busy {
        "Traitement en cours dans la fenêtre principale…".into()
    } else if preview_ready {
        // A local refusal can coexist with an earlier valid preview. Keep that
        // diagnostic rather than replacing it with a success-looking message.
        let status: String = status.chars().take(896).collect();
        format!(
            "{status} · Aperçu prêt · non appliqué. Vérifiez la carte, puis cliquez sur Appliquer dans la fenêtre principale."
        )
    } else {
        status.chars().take(1024).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{atelier_status, event_kind_label, rejection};

    #[test]
    fn journal_categories_are_readable_without_color() {
        for (kind, label) in [
            ("error", "Erreur"),
            ("warning", "Attention"),
            ("success", "Réussite"),
            ("info", "Information"),
            ("other", "Événement"),
        ] {
            assert_eq!(event_kind_label(kind), label);
        }
    }

    #[test]
    fn detached_preview_requires_explicit_application_and_busy_is_not_success() {
        let ready = atelier_status("Session synchronisée", false, true);
        assert!(ready.contains("non appliqué"));
        assert!(ready.contains("Appliquer dans la fenêtre principale"));
        assert!(atelier_status("Saisie refusée", false, true).starts_with("Saisie refusée"));
        assert_eq!(
            atelier_status("ancien résultat", true, true),
            "Traitement en cours dans la fenêtre principale…"
        );
    }

    #[test]
    fn detached_refusal_and_cancellation_survive_without_preview() {
        for status in [
            "Nombre incomplet ou invalide",
            "Aperçu abandonné ; carte appliquée inchangée.",
        ] {
            assert_eq!(atelier_status(status, false, false), status);
        }
        assert_eq!(
            atelier_status(&"é".repeat(1100), false, false)
                .chars()
                .count(),
            1024
        );
    }

    #[test]
    fn unchanged_values_explain_the_next_action_without_claiming_success() {
        let message = rejection("Zone edit has no effect".into());
        assert!(message.starts_with("Aucun changement à prévisualiser"));
        assert!(message.contains("Modifiez une valeur"));
    }

    #[test]
    fn stale_proposal_requires_another_preview() {
        assert!(rejection("Stale zone command".into()).contains("prévisualisez à nouveau"));
    }

    #[test]
    fn unavailable_workspace_offers_a_recovery_without_changing_other_errors() {
        for reason in [
            "Managed workspace is unavailable",
            "Managed workspace unavailable",
        ] {
            let message = rejection(reason.into());
            assert!(message.contains("indisponible"));
            assert!(message.contains("réessayez"));
        }
        assert_eq!(rejection("Permission denied".into()), "Permission denied");
    }

    #[test]
    fn invalid_authoring_root_offers_recovery_without_internal_details() {
        let message = rejection("authoring root must be an existing directory".into());
        assert_eq!(
            message,
            "L’espace de travail est inaccessible. Vérifiez son emplacement, puis réessayez."
        );
    }

    #[test]
    fn invalid_calibration_explains_which_values_to_check() {
        let message = rejection("world-sketch calibration is invalid".into());
        assert!(message.contains("échelle est positive"));
        assert!(message.contains("origine et l’orientation"));
        assert!(message.contains("prévisualisez à nouveau"));
    }

    #[test]
    fn save_conflict_explains_how_to_proceed_without_claiming_success() {
        let message = rejection("stored document changed; reopen before saving".into());
        assert!(message.contains("version enregistrée a changé"));
        assert!(message.contains("avant de rouvrir"));
    }

    #[test]
    fn unknown_or_similar_diagnostics_are_preserved_exactly() {
        for reason in [
            "Zone edit has no effect: extra context",
            "Nombre incomplet ou invalide",
            "IO error: archive inaccessible",
        ] {
            assert_eq!(rejection(reason.into()), reason);
        }
    }
}

#[cfg(test)]
mod action_issue_tests {
    use super::{ActionEvent, latest_action_issue, save_issue_message, visible_action_issues};

    fn event(kind: &'static str, message: &str) -> ActionEvent {
        ActionEvent {
            kind,
            message: message.into(),
        }
    }

    #[test]
    fn refusal_remains_visible_until_a_successful_action() {
        let mut events = vec![
            event("success", "Retouche appliquée"),
            event("error", "La version enregistrée a changé."),
            event("info", "Session relue"),
        ];
        assert_eq!(
            latest_action_issue(&events).as_deref(),
            Some("Erreur · La version enregistrée a changé.")
        );
        events.push(event("success", "Carte sauvegardée"));
        assert_eq!(latest_action_issue(&events), None);
        events.push(event("warning", "Aperçu conservé"));
        assert_eq!(
            latest_action_issue(&events).as_deref(),
            Some("Attention · Aperçu conservé")
        );
    }

    #[test]
    fn save_refusal_survives_unrelated_success_without_duplicate_announcements() {
        let save = save_issue_message("La version enregistrée a changé.");
        let mut events = vec![event("error", "La version enregistrée a changé.")];
        assert_eq!(
            visible_action_issues(Some(save.clone()), latest_action_issue(&events)),
            Some(save.clone())
        );
        events.push(event("success", "Aperçu préparé"));
        assert_eq!(
            visible_action_issues(Some(save.clone()), latest_action_issue(&events)),
            Some(save.clone())
        );
        events.push(event("warning", "Aperçu conservé"));
        assert_eq!(
            visible_action_issues(Some(save), latest_action_issue(&events)).as_deref(),
            Some("Erreur · La version enregistrée a changé.\nAttention · Aperçu conservé")
        );
        events.push(event("success", "Carte sauvegardée"));
        assert_eq!(
            visible_action_issues(None, latest_action_issue(&events)),
            None
        );
    }
}
