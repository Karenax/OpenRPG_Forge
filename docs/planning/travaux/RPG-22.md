# RPG-22 · Définir relations de faction, détection et sortie de rencontre

Niveau 4 · RPG.2 Rencontres et groupe · [Index](../TRAVAUX_FORGE.md#rpg) · [Action](../ACTIONS_FORGE.md#rpg) · [Stratégie](../STRATEGIE_FORGE.md#rpg)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Le même personnage réagit différemment après un choix et reprend sa routine au retour au calme.

## Contexte et prérequis

Des profils distincts ont été exercés avec acteurs, inventaire, capacités, effets, rencontres et récompenses. En essai de prise concurrente, un seul inventaire a changé. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [RPG-21](RPG-21.md) — Le joueur peut franchir un obstacle par deux interactions qui laissent des traces distinctes.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/faction_runtime.rs](../../../crates/forge_gameplay/src/faction_runtime.rs)
- [crates/forge_gameplay/src/faction_observation.rs](../../../crates/forge_gameplay/src/faction_observation.rs)
- [crates/forge_gameplay/src/temporal_schedule.rs](../../../crates/forge_gameplay/src/temporal_schedule.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_gameplay/src/faction_runtime.rs`, `crates/forge_gameplay/tests/factions_contract.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [REC-23](REC-23.md), [SIM-22](SIM-22.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Définir l’enchaînement observation, changement d’attitude, poursuite et retour à la routine. Relier la réaction au fait connu par la faction.
2. **Essai de référence.** Comparer le même passant avant et après un choix, puis l’éloigner jusqu’à la fin de la rencontre et reprendre.
3. **Contre-épreuve.** Un acteur sans connaissance de l’événement ne doit pas réagir par simple proximité de nom ou de faction.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Les valeurs et conditions viennent du module. Relever les états par acteur et par événement, les coûts avant et après, les refus et la reprise. La règle doit être disponible dans le moteur commun et réglable dans le Studio.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/factions_contract.rs](../../../crates/forge_gameplay/tests/factions_contract.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test factions_contract
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [RPG-25](RPG-25.md), [REC-23](REC-23.md).
