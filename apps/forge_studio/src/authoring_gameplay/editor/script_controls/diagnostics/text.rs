//! French presentation of known script diagnostics. Unknown messages remain visible.

pub(crate) fn translate<'a>(cause: &'a str, remedy: &'a str) -> (&'a str, &'a str) {
    let cause = match cause {
        "script output exceeds the remaining game event budget" => {
            "Le script dépasse le budget d’événements restant pour ce pas."
        }
        "instruction budget or depth exceeded" => {
            "Le script dépasse la limite d’instructions ou de profondeur."
        }
        "repeat count is outside its bounds" | "draft repetition is outside its bounds" => {
            "Le nombre de répétitions doit être compris entre 1 et 16."
        }
        "repeat requires one to 16 iterations and a nonempty body" => {
            "Une répétition doit contenir des instructions et s’exécuter de 1 à 16 fois."
        }
        "reference is not permitted for this operation" => {
            "Cette instruction n’a pas la permission d’utiliser cette référence."
        }
        "message length is invalid" | "message is empty or exceeds its byte limit" => {
            "Le message est vide ou dépasse la taille autorisée."
        }
        "comparison has incompatible value types" => {
            "Les valeurs comparées doivent être du même type."
        }
        "ordered comparison requires integer values"
        | "ordered comparisons require integer variables" => {
            "Cette comparaison exige des valeurs entières."
        }
        "unsupported script version or script quota exceeded" => {
            "La version du script n’est pas prise en charge ou le nombre maximal de scripts est atteint."
        }
        "script identity or name is invalid" => "L’identité ou le nom du script est invalide.",
        "permission reference quota exceeded" => "Le nombre de références autorisées est dépassé.",
        "permission names an absent variable" => "Une permission désigne une variable absente.",
        "permission names an absent door" => "Une permission désigne une porte absente.",
        "script must contain at least one instruction" => {
            "Le script doit contenir au moins une instruction."
        }
        "script node identity, depth or quota is invalid"
        | "draft instruction identity, depth or node quota is invalid" => {
            "Une instruction a une identité invalide ou dépasse une limite de profondeur ou de nombre."
        }
        "instruction names an absent door" => "L’instruction désigne une porte absente.",
        "instruction destination is absent or has another branch kind" => {
            "La destination est absente ou n’est pas du bon type de branche."
        }
        "insertion index is outside the selected branch" => {
            "La position d’insertion est hors de la branche choisie."
        }
        "instruction to retouch is absent" => "L’instruction à retoucher est absente.",
        "instruction to remove is absent" => "L’instruction à retirer est absente.",
        "instruction to move is absent" => "L’instruction à déplacer est absente.",
        _ => cause,
    };
    let remedy = match remedy {
        "Declare the required reference in this script's permissions." => {
            "Ajoutez la référence aux permissions du script."
        }
        "Reduce repetitions or split this program into bounded calls." => {
            "Réduisez les répétitions ou répartissez le programme en appels plus courts."
        }
        "Correct this instruction's references, value or structural bounds." => {
            "Vérifiez les références, la valeur et les limites de cette instruction."
        }
        "Inspect the referenced game state and satisfy the action preconditions." => {
            "Vérifiez l’état de la cible et les conditions nécessaires à cette action."
        }
        "Use version 1 and at most 32 scripts." => "Utilisez la version 1 et au plus 32 scripts.",
        _ => remedy,
    };
    (cause, remedy)
}

#[cfg(test)]
mod tests {
    use super::translate;

    #[test]
    fn budget_and_repetition_have_actionable_french_text() {
        let (cause, remedy) = translate(
            "script output exceeds the remaining game event budget",
            "Reduce repetitions or split this program into bounded calls.",
        );
        assert!(cause.contains("budget d’événements"));
        assert!(remedy.contains("Réduisez"));
        assert!(
            translate("instruction budget or depth exceeded", "")
                .0
                .contains("profondeur")
        );
        assert!(
            translate("draft repetition is outside its bounds", "")
                .0
                .contains("1 et 16")
        );
    }

    #[test]
    fn unknown_messages_are_preserved_independently() {
        assert_eq!(
            translate("new game cause", "new remedy"),
            ("new game cause", "new remedy")
        );
        assert_eq!(
            translate(
                "new game cause",
                "Reduce repetitions or split this program into bounded calls."
            )
            .0,
            "new game cause"
        );
        assert_eq!(
            translate("instruction to move is absent", "new remedy").1,
            "new remedy"
        );
    }
}
