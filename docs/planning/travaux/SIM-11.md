# SIM-11 · Visualiser séparément forme visible, collision et sol praticable

Niveau 4 · SIM.1 Surfaces et obstacles · [Index](../TRAVAUX_FORGE.md#sim) · [Action](../ACTIONS_FORGE.md#sim) · [Stratégie](../STRATEGIE_FORGE.md#sim)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une arche creuse et une marche révèlent les écarts entre modèle et obstacle.

## Contexte et prérequis

Les parcours locaux ont exercé des interactions physiques et des passages vers un intérieur. Tous les décors recréés ne sont pas qualifiés. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

Aucun prédécesseur formel. Les données, accès et décisions indiqués dans la fiche restent nécessaires.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [apps/forge_studio/src/authoring_physics.rs](../../../apps/forge_studio/src/authoring_physics.rs)
- [crates/forge_engine/src/physics/scene_queries.rs](../../../crates/forge_engine/src/physics/scene_queries.rs)
- [crates/forge_engine/src/navigation/geometry.rs](../../../crates/forge_engine/src/navigation/geometry.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `apps/forge_studio/src/authoring_physics.rs`, `crates/forge_engine/tests/gameplay_physics.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [MON-22](MON-22.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Afficher indépendamment le maillage, les volumes solides et les surfaces navigables à partir des données effectivement utilisées. Conserver l’identité de l’objet diagnostiqué.
2. **Essai de référence.** Comparer une arche, une marche et une pente avec trois superpositions puis tenter le trajet dans le jeu.
3. **Contre-épreuve.** Une surface visible sans support physique ne doit pas devenir praticable par le seul affichage du diagnostic.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Figer gabarit, pas de simulation et géométrie. Séparer détection de collision, surface navigable et trajet effectivement parcouru. Comparer le premier point divergent et le délai de recalcul sur le même trajet.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_engine/tests/gameplay_physics.rs](../../../crates/forge_engine/tests/gameplay_physics.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_engine --test gameplay_physics
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [MON-22](MON-22.md), [BIB-15](BIB-15.md), [SIM-12](SIM-12.md).
