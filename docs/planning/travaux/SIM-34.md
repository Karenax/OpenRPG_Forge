# SIM-34 · Comparer les trajectoires dans les angles et sur les pentes

Niveau 4 · Coopération privée · N01 N03 N05 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sim)

**Résultat à obtenir** — Après perte de visibilité puis retour, les positions convergent sans franchir l’obstacle.

## Entrées à obtenir avant exécution

- [SIM-33](SIM-33.md) · Les deux clients retrouvent la même porte, la même collision et un seul état après reprise.
- [RES-13](RES-13.md) · Les mesures distinguent première image, confirmation, affichage distant et écart de position.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/cooperative/client.rs](../../../apps/forge_runtime/src/module_game/cooperative/client.rs)
- [apps/forge_runtime/src/module_game/cooperative/client/timing.rs](../../../apps/forge_runtime/src/module_game/cooperative/client/timing.rs)
- [apps/forge_runtime/src/module_game/cooperative/motion.rs](../../../apps/forge_runtime/src/module_game/cooperative/motion.rs)
- [scripts/gate8/read_remote_projection.py](../../../scripts/gate8/read_remote_projection.py)
- [apps/forge_runtime/src/module_game/cooperative/zone/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/client.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [SAV-31](SAV-31.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Tracer apply_authoritative_motion, project_remote et la mise à jour des cellules autour des joueurs. Associer position prédite, position serveur et position rendue au même instant de simulation.
2. **Essai de référence.** Rejouer un virage à angle droit, un seuil et une pente. Séparer les joueurs jusqu’à la sortie de visibilité puis les réunir. Mesurer distance de correction, fréquence et délai de convergence.
3. **Contre-épreuve.** Introduire une perte de mises à jour près du mur. Distinguer une téléportation prévue d’une traversée d’obstacle. Faire observer les trajectoires par les deux joueurs.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib authoritative_player_walks_across_the_old_spawn_enclosure_and_retires_its_cells
```

**Mesure.** Figer le profil avant le premier passage. Pour les comparaisons courtes, deux minutes de chauffe puis cinq passages alternés de dix minutes par configuration. Pour l’endurance, appliquer les blocs de trente minutes. Noter effectif, p50, p95, p99, maximum, dispersion et valeurs rares. Repères proposés à quatre en nominal, à confirmer par QUA-11. Entrée locale p95 ≤ 33 ms à 60 images/s, confirmation ≤ RTT p95 + deux périodes + 15 ms, projection p95 ≤ 150 ms, correction p95 ≤ 0,25 m hors téléportation, pas p99 ≤ 75 % de la période, échéances manquées < 0,1 %, surcoût du panneau p99 ≤ 5 %, débits moyens descendant et montant ≤ 256 et 64 kbit/s par client. N’évaluer que les mesures applicables, sans transformer une absence en zéro.

Pour les traces, fournir $rapport, le numéro $place et les bornes en microsecondes $min et $max du décalage source moins observateur. Dans l’autre sens, inverser les bornes et leurs signes. Conserver l’incertitude avant et après essai.

```powershell
python scripts/gate8/read_remote_projection.py $rapport --source-seat $place --source-minus-observer-min-us $min --source-minus-observer-max-us $max
```

## Remise et reprise

**Preuve spécifique** — Trajectoires horodatées et écarts en mètres, corrections par minute et captation du retour dans la zone visible.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SIM-34/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-35](RES-35.md).
