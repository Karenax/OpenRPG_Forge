# QUA-14 · Faire créer et reprendre une aventure par un nouvel auteur sans assistance extérieure

Niveau 4 · QUA.1 Campagne de vérification · [Index](../TRAVAUX_FORGE.md#qua) · [Action](../ACTIONS_FORGE.md#qua) · [Stratégie](../STRATEGIE_FORGE.md#qua)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Les appels à l’aide, erreurs et abandons sont enregistrés pour chaque étape manuelle et assistée.

## Contexte et prérequis

Des essais locaux couvrent plusieurs parcours complets. Les résultats restent attachés à leur version, leur scène et leur environnement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

Aucun prédécesseur formel. Les données, accès et décisions indiqués dans la fiche restent nécessaires.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/HANDOFF.md](../../../docs/HANDOFF.md).

## Périmètre technique

- [apps/forge_studio/src/workspace_controls.rs](../../../apps/forge_studio/src/workspace_controls.rs)
- [apps/forge_studio/src/authoring_playtest_controls.rs](../../../apps/forge_studio/src/authoring_playtest_controls.rs)
- [apps/forge_studio/src/assistant_ui.rs](../../../apps/forge_studio/src/assistant_ui.rs)

Lecture seule sur les sources. Fournir l’inventaire ou les mesures, le premier écart reproductible et la correction proposée avec son périmètre. Utiliser uniquement des données d’essai autorisées.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Construire un protocole d’observation allant du projet vide à l’aventure installée. Donner au nouvel auteur une intention et des critères de fin sans procédure pas à pas.
2. **Essai de référence.** Faire réaliser le parcours manuel puis son équivalent assisté dans un ordre alterné. Relever temps, hésitations, retours, erreurs, demandes d’aide et reprise du lendemain.
3. **Contre-épreuve.** Une intervention du développeur pour modifier un fichier invalide l’autonomie de l’étape concernée.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Séparer résultat constaté, jugement humain et décision du propriétaire. Relever les preuves manquantes et l’environnement exact de reproduction. Aucun échec ne disparaît par changement de filtre ou de seuil après mesure.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

## Vérification de chaque essai

Contrôle de proximité dans [apps/forge_studio/tests/game_export_form.rs](../../../apps/forge_studio/tests/game_export_form.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_studio --test game_export_form
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [IA-33](IA-33.md).
