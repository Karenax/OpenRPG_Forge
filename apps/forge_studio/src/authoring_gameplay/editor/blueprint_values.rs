use forge_gameplay::{ActorBlueprintDefaults, ActorBlueprintOverrides, ActorRole};

pub(super) fn counted(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count <= 1 { singular } else { plural })
}

#[cfg(test)]
mod count_tests {
    use super::counted;

    #[test]
    fn french_counts_use_natural_agreement() {
        assert_eq!(
            counted(0, "personnage lié", "personnages liés"),
            "0 personnage lié"
        );
        assert_eq!(
            counted(1, "personnage lié", "personnages liés"),
            "1 personnage lié"
        );
        assert_eq!(
            counted(2, "personnage lié", "personnages liés"),
            "2 personnages liés"
        );
        assert_eq!(
            counted(2, "valeur locale conservée", "valeurs locales conservées"),
            "2 valeurs locales conservées"
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlueprintField {
    Role,
    Vitality,
    Protection,
    Capacity,
    Flees,
}

impl BlueprintField {
    pub(super) const ALL: [Self; 5] = [
        Self::Role,
        Self::Vitality,
        Self::Protection,
        Self::Capacity,
        Self::Flees,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Role => "Rôle",
            Self::Vitality => "Vitalité",
            Self::Protection => "Protection",
            Self::Capacity => "Inventaire",
            Self::Flees => "Fuite",
        }
    }

    pub(super) fn value(self, values: &ActorBlueprintDefaults) -> String {
        match self {
            Self::Role => match values.role {
                ActorRole::Player => "Joueur",
                ActorRole::Friendly => "Allié",
                ActorRole::Enemy => "Ennemi",
            }
            .into(),
            Self::Vitality => values.max_vitality.to_string(),
            Self::Protection => values.protection.to_string(),
            Self::Capacity => values.inventory_capacity.to_string(),
            Self::Flees => if values.flees_danger { "Oui" } else { "Non" }.into(),
        }
    }

    pub(super) fn is_local(self, overrides: &ActorBlueprintOverrides) -> bool {
        match self {
            Self::Role => overrides.role.is_some(),
            Self::Vitality => overrides.max_vitality.is_some(),
            Self::Protection => overrides.protection.is_some(),
            Self::Capacity => overrides.inventory_capacity.is_some(),
            Self::Flees => overrides.flees_danger.is_some(),
        }
    }

    fn changed(self, before: &ActorBlueprintDefaults, after: &ActorBlueprintDefaults) -> bool {
        match self {
            Self::Role => before.role != after.role,
            Self::Vitality => before.max_vitality != after.max_vitality,
            Self::Protection => before.protection != after.protection,
            Self::Capacity => before.inventory_capacity != after.inventory_capacity,
            Self::Flees => before.flees_danger != after.flees_danger,
        }
    }

    /// Pin the current value even when it equals the model. Presence records intent.
    pub(super) fn pin(
        self,
        overrides: &mut ActorBlueprintOverrides,
        defaults: &ActorBlueprintDefaults,
    ) {
        let effective = overrides.resolve(defaults);
        match self {
            Self::Role => overrides.role = Some(effective.role),
            Self::Vitality => overrides.max_vitality = Some(effective.max_vitality),
            Self::Protection => overrides.protection = Some(effective.protection),
            Self::Capacity => overrides.inventory_capacity = Some(effective.inventory_capacity),
            Self::Flees => overrides.flees_danger = Some(effective.flees_danger),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BlueprintImpact {
    pub(super) affected: usize,
    pub(super) protected_fields: usize,
    pub(super) fields: Vec<(BlueprintField, usize, usize)>,
}

pub(super) fn impact(
    before: &ActorBlueprintDefaults,
    after: &ActorBlueprintDefaults,
    bindings: &[ActorBlueprintOverrides],
) -> BlueprintImpact {
    let fields = BlueprintField::ALL
        .into_iter()
        .filter(|field| field.changed(before, after))
        .map(|field| {
            let protected = bindings
                .iter()
                .filter(|binding| field.is_local(binding))
                .count();
            (field, bindings.len() - protected, protected)
        })
        .collect::<Vec<_>>();
    let affected = bindings
        .iter()
        .filter(|binding| fields.iter().any(|(field, _, _)| !field.is_local(binding)))
        .count();
    let protected_fields = fields.iter().map(|(_, _, protected)| protected).sum();
    BlueprintImpact {
        affected,
        protected_fields,
        fields,
    }
}
