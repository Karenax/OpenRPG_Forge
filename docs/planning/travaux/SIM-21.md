# SIM-21 · Rejouer pentes, seuils et obstacles avec plusieurs gabarits

Niveau 4 · SIM.2 Déplacement des compagnons · [Index](../TRAVAUX_FORGE.md#sim) · [Action](../ACTIONS_FORGE.md#sim) · [Stratégie](../STRATEGIE_FORGE.md#sim)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Le compagnon rejoint le joueur ou indique le passage trop étroit.

## Contexte et prérequis

Les parcours locaux ont exercé des interactions physiques et des passages vers un intérieur. Tous les décors recréés ne sont pas qualifiés. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [SIM-12](SIM-12.md) — Seule la zone touchée change et l’annulation rouvre l’ancien trajet.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_engine/src/player_controller.rs](../../../crates/forge_engine/src/player_controller.rs)
- [crates/forge_engine/src/navigation/reachable.rs](../../../crates/forge_engine/src/navigation/reachable.rs)
- [crates/forge_engine/src/physics/motion_bounds.rs](../../../crates/forge_engine/src/physics/motion_bounds.rs)

Lecture seule sur les sources. Fournir l’inventaire ou les mesures, le premier écart reproductible et la correction proposée avec son périmètre. Utiliser uniquement des données d’essai autorisées.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Rapprocher le gabarit du contrôleur et les dimensions transmises à la navigation. Identifier les seuils de pente, marche et hauteur libre effectivement utilisés.
2. **Essai de référence.** Faire emprunter le même trajet au joueur et au compagnon avec deux tailles et mesurer le premier point bloquant.
3. **Contre-épreuve.** Un passage plus étroit que le gabarit doit provoquer un détour ou une attente expliquée.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Figer gabarit, pas de simulation et géométrie. Séparer détection de collision, surface navigable et trajet effectivement parcouru. Comparer le premier point divergent et le délai de recalcul sur le même trajet.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_engine/tests/gameplay_navigation.rs](../../../crates/forge_engine/tests/gameplay_navigation.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_engine --test gameplay_navigation
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [SIM-22](SIM-22.md).
