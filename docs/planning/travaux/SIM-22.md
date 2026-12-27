# SIM-22 · Régler perception, poursuite et perte de vue

Niveau 4 · SIM.2 Déplacement des compagnons · [Index](../TRAVAUX_FORGE.md#sim) · [Action](../ACTIONS_FORGE.md#sim) · [Stratégie](../STRATEGIE_FORGE.md#sim)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Un obstacle opaque fait perdre la cible selon le délai choisi.

## Contexte et prérequis

Les parcours locaux ont exercé des interactions physiques et des passages vers un intérieur. Tous les décors recréés ne sont pas qualifiés. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [SIM-21](SIM-21.md) — Le compagnon rejoint le joueur ou indique le passage trop étroit.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_gameplay/src/faction_observation.rs](../../../crates/forge_gameplay/src/faction_observation.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [crates/forge_engine/src/physics/scene_queries.rs](../../../crates/forge_engine/src/physics/scene_queries.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_gameplay/src/faction_observation.rs`, `crates/forge_gameplay/tests/factions_contract.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [RPG-22](RPG-22.md), [REC-23](REC-23.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Relier champ de perception, distance, occlusion et durée de mémoire au changement d’état. Séparer connaissance d’une position et vue actuelle.
2. **Essai de référence.** Faire passer le joueur derrière un mur puis le réintroduire avant et après expiration. Comparer poursuite et retour.
3. **Contre-épreuve.** Un obstacle opaque empêche toute nouvelle acquisition à travers le mur.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Figer gabarit, pas de simulation et géométrie. Séparer détection de collision, surface navigable et trajet effectivement parcouru. Comparer le premier point divergent et le délai de recalcul sur le même trajet.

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

**Résultat utilisé ensuite par** · [SIM-23](SIM-23.md).
