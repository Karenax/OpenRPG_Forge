use forge_core::localization::{Catalog, UNAVAILABLE, text};

#[test]
fn named_values_fallback_and_plural_forms_remain_readable() {
    assert_eq!(
        text(
            "fr",
            "audit.human",
            &[("subject", "Camille"), ("time", "12:34")],
            None
        ),
        "Auteur humain : Camille · 12:34"
    );
    assert_eq!(
        text(
            "fr",
            "audit.human",
            &[("subject", "Camille {time}"), ("time", "12:34")],
            None
        ),
        "Auteur humain : Camille {time} · 12:34"
    );
    assert_eq!(
        text(
            "en-us",
            "audit.human",
            &[("subject", "Camille"), ("time", "12:34")],
            None
        ),
        "Human author: Camille · 12:34"
    );
    assert_eq!(
        text(
            "zz",
            "audit.human",
            &[("subject", "Camille"), ("time", "12:34")],
            None
        ),
        "Auteur humain : Camille · 12:34"
    );
    assert_eq!(
        text("fr", "issues.count", &[], Some(0)),
        "0 problème à consulter"
    );
    assert_eq!(
        text("fr", "issues.count", &[], Some(1)),
        "1 problème à consulter"
    );
    assert_eq!(
        text("fr", "issues.count", &[], Some(2)),
        "2 problèmes à consulter"
    );
    assert_eq!(
        text("en", "issues.count", &[], Some(0)),
        "0 issues to review"
    );
    assert_eq!(
        text("en", "issues.count", &[], Some(1)),
        "1 issue to review"
    );
    assert_eq!(
        text("en", "issues.count", &[], Some(2)),
        "2 issues to review"
    );
    assert_eq!(text("fr", "unknown.internal.key", &[], None), UNAVAILABLE);
    assert_eq!(
        text("fr", "audit.human", &[("subject", "Camille")], None),
        UNAVAILABLE
    );
    assert_eq!(text("fr", "issues.count", &[], None), UNAVAILABLE);
}

#[test]
fn catalog_validates_long_translations_and_missing_variables() {
    let long = format!("{} {{name}}", "traduction ".repeat(250));
    let json = serde_json::json!({"schema_version":1,"fallback":"fr","languages":{
      "fr":{"action":{"other":"Ouvrir {name}"},"missing":{"other":"Choisir {name}"}},
      "en":{"action":{"other":long}}
    }});
    let catalog = Catalog::from_json(&serde_json::to_vec(&json).unwrap()).unwrap();
    let rendered = catalog.text("en", "action", &[("name", "Porte")], None);
    assert!(rendered.len() > 2000 && rendered.ends_with("Porte"));
    assert_eq!(
        catalog.text("en", "missing", &[("name", "Porte")], None),
        "Choisir Porte"
    );
    assert_eq!(catalog.text("en", "action", &[], None), UNAVAILABLE);
    let mut invalid = json;
    invalid["languages"]["en"]["action"]["other"] = "Open {other}".into();
    assert!(Catalog::from_json(&serde_json::to_vec(&invalid).unwrap()).is_err());
    invalid["languages"]["en"]["action"]["other"] = "".into();
    assert!(Catalog::from_json(&serde_json::to_vec(&invalid).unwrap()).is_err());
}

#[test]
fn known_opening_refusal_is_readable_in_both_languages_and_unknown_is_preserved() {
    let reason = "document is open for editing in another session";
    assert_eq!(
        forge_core::localization::opening_error("fr", reason).as_deref(),
        Some("Ce document est déjà ouvert dans une autre session. Fermez-la, puis réessayez.")
    );
    assert_eq!(
        forge_core::localization::opening_error("en", reason).as_deref(),
        Some("This document is already open in another session. Close it, then try again.")
    );
    assert_eq!(
        forge_core::localization::opening_error("de", reason),
        forge_core::localization::opening_error("fr", reason)
    );
    assert!(forge_core::localization::opening_error("fr", "autre détail").is_none());
}
