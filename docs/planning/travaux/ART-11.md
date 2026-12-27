# ART-11 · Définir des palettes, matières et repères visuels par univers

Niveau 4 · ART.1 Identité des lieux · [Index](../TRAVAUX_FORGE.md#art) · [Action](../ACTIONS_FORGE.md#art) · [Stratégie](../STRATEGIE_FORGE.md#art)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une même construction adopte deux styles sans référence imposée au premier jeu.

## Contexte et prérequis

Les modules transportent des ressources visuelles et audio. Une direction artistique complète et sa continuité sonore restent à démontrer. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

Aucun prédécesseur formel. Les données, accès et décisions indiqués dans la fiche restent nécessaires.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_project/src/module_gameplay_visuals.rs](../../../crates/forge_project/src/module_gameplay_visuals.rs)
- [apps/forge_studio/src/authoring_materials.rs](../../../apps/forge_studio/src/authoring_materials.rs)
- [crates/forge_engine/src/material_composition.rs](../../../crates/forge_engine/src/material_composition.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_project/src/module_gameplay_visuals.rs`, `crates/forge_project/tests/module_gameplay_visuals.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Associer références de matière, couleur et repères au projet plutôt qu’au nom du jeu. Rendre les valeurs héritées et locales distinguables.
2. **Essai de référence.** Appliquer deux directions artistiques à la même construction dans deux projets. Comparer l’export autonome de chacun.
3. **Contre-épreuve.** Une matière manquante doit être signalée sans charger la palette de l’autre jeu.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

L’intention artistique appartient au projet. Comparer les réglages effectifs du Studio et du jeu installé, aux mêmes repères temporels. Exiger une revue humaine. Distinguer une ressource valide, sa lecture effective et sa qualité perçue.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/module_gameplay_visuals.rs](../../../crates/forge_project/tests/module_gameplay_visuals.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test module_gameplay_visuals
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [ART-12](ART-12.md).
