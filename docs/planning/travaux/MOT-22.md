# MOT-22 · Ajuster le chargement progressif et la libération des zones

Niveau 4 · MOT.2 Déplacement et mémoire · [Index](../TRAVAUX_FORGE.md#mot) · [Action](../ACTIONS_FORGE.md#mot) · [Stratégie](../STRATEGIE_FORGE.md#mot)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Trois allers-retours n’accumulent pas les anciennes zones et ne laissent aucun trou visible.

## Contexte et prérequis

Le chargement progressif, les niveaux de détail groupés et quatre profils graphiques ont été exercés sur des parcours Windows. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [MOT-21](MOT-21.md) — Le passage le plus lent est localisé sur un trajet reproductible.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE7_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE7_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_engine/src/cell_streaming.rs](../../../crates/forge_engine/src/cell_streaming.rs)
- [crates/forge_world/src/cell_streaming.rs](../../../crates/forge_world/src/cell_streaming.rs)
- [apps/forge_runtime/src/module_game/streamed.rs](../../../apps/forge_runtime/src/module_game/streamed.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_engine/src/cell_streaming.rs`, `crates/forge_world/tests/terrain_lod.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Identifier le cycle demande, préparation, activation et libération par secteur. Borner le travail par image tout en gardant les données physiques utiles actives.
2. **Essai de référence.** Effectuer trois allers-retours entre deux zones et relever cellules, mémoire, pauses et délai de retour du détail proche.
3. **Contre-épreuve.** Faire demi-tour avant la fin d’un chargement. Aucune réponse obsolète ne réactive une cellule abandonnée.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Sur matériel, pilote, scène et réglages identiques, distinguer démarrage à froid et régime stabilisé. Conserver nombre d’images, moyenne, p95 des durées et 1 % low. Séparer profils demandés et obtenus. Capturer plans fixes et parcours en mouvement pour la revue humaine.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_world/tests/terrain_lod.rs](../../../crates/forge_world/tests/terrain_lod.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_world --test terrain_lod
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [MOT-23](MOT-23.md).
