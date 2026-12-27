use forge_project::audit::{AuditActor, AuditStamp};

pub(crate) fn audit_label(audit: &AuditStamp) -> String {
    let text = forge_core::localization::text;
    match &audit.actor {
        AuditActor::Legacy => text("fr", "audit.legacy", &[], None),
        AuditActor::Human { subject } | AuditActor::Ai { subject } => {
            let fallback = text("fr", "audit.invalid_time", &[], None);
            let time = audit.recorded_at_utc.as_deref().unwrap_or(&fallback);
            let key = if matches!(&audit.actor, AuditActor::Human { .. }) {
                "audit.human"
            } else if subject == "forge-controle-deterministe-local" {
                "audit.local"
            } else {
                "audit.ai"
            };
            text("fr", key, &[("subject", subject), ("time", time)], None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_human_audit_stamp() {
        let audit = AuditStamp::human("Camille", "2026-09-22T12:34:56Z").unwrap();
        assert_eq!(
            audit_label(&audit),
            "Auteur humain : Camille · 2026-09-22T12:34:56Z"
        );
        assert_eq!(
            audit_label(&AuditStamp {
                actor: AuditActor::Human {
                    subject: "Camille".into(),
                },
                recorded_at_utc: None,
            }),
            "Auteur humain : Camille · horodatage non disponible"
        );
    }

    #[test]
    fn formats_ai_audit_stamp() {
        let audit = AuditStamp::ai("Forge Assistant", "2026-09-22T12:34:56Z").unwrap();
        assert_eq!(
            audit_label(&audit),
            "Assistant IA : Forge Assistant · 2026-09-22T12:34:56Z"
        );
    }

    #[test]
    fn deterministic_local_check_is_not_described_as_a_model_call() {
        let audit =
            AuditStamp::ai("forge-controle-deterministe-local", "2026-09-22T12:34:56Z").unwrap();
        assert_eq!(
            audit_label(&audit),
            "Contrôle local déterministe · 2026-09-22T12:34:56Z"
        );
    }

    #[test]
    fn formats_legacy_audit_stamp() {
        assert_eq!(
            audit_label(&AuditStamp::legacy()),
            "Archive historique : acteur et horodatage non disponibles."
        );
    }
}
