#[path = "../src/authoring_gameplay/editor/blueprint_values.rs"]
mod blueprint_values;

use blueprint_values::{BlueprintField, impact};
use forge_gameplay::{ActorBlueprintDefaults, ActorBlueprintOverrides, ActorRole};

fn defaults() -> ActorBlueprintDefaults {
    ActorBlueprintDefaults {
        role: ActorRole::Friendly,
        max_vitality: 100,
        protection: 5,
        inventory_capacity: 20,
        flees_danger: false,
    }
}

#[test]
fn blueprint_values_preserve_explicit_equal_overrides() {
    let original = defaults();
    let mut local = ActorBlueprintOverrides::default();
    BlueprintField::Vitality.pin(&mut local, &original);
    BlueprintField::Flees.pin(&mut local, &original);
    assert!(BlueprintField::Vitality.is_local(&local));
    assert!(BlueprintField::Flees.is_local(&local));
    assert_eq!(local.max_vitality, Some(100));
    assert_eq!(local.flees_danger, Some(false));
    assert!(!BlueprintField::Protection.is_local(&local));
    let revised = ActorBlueprintDefaults {
        max_vitality: 150,
        protection: 9,
        flees_danger: true,
        ..original
    };
    let effective = local.resolve(&revised);
    assert_eq!(BlueprintField::Vitality.value(&effective), "100");
    assert_eq!(BlueprintField::Protection.value(&effective), "9");
    assert_eq!(BlueprintField::Flees.value(&effective), "Non");
    assert_eq!(
        ActorBlueprintOverrides::default().resolve(&revised),
        revised
    );
}

#[test]
fn blueprint_values_pin_only_the_requested_field() {
    for field in BlueprintField::ALL {
        let mut local = ActorBlueprintOverrides::default();
        field.pin(&mut local, &defaults());
        assert!(!field.label().is_empty());
        for other in BlueprintField::ALL {
            assert_eq!(other.is_local(&local), other == field);
        }
        assert_eq!(local.resolve(&defaults()), defaults());
    }
}

#[test]
fn blueprint_impact_counts_people_once_and_protects_equal_local_values() {
    let before = defaults();
    let after = ActorBlueprintDefaults {
        max_vitality: 110,
        protection: 8,
        ..before.clone()
    };
    let bindings = [
        ActorBlueprintOverrides {
            max_vitality: Some(100),
            ..Default::default()
        },
        ActorBlueprintOverrides::default(),
        ActorBlueprintOverrides {
            max_vitality: Some(100),
            protection: Some(5),
            ..Default::default()
        },
    ];
    let result = impact(&before, &after, &bindings);
    assert_eq!(result.affected, 2);
    assert_eq!(result.protected_fields, 3);
    assert_eq!(
        result.fields,
        vec![
            (BlueprintField::Vitality, 1, 2),
            (BlueprintField::Protection, 2, 1),
        ]
    );
}
