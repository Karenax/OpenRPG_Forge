# SIM-31 · Recenser les dépendances à la caméra, au rendu et à l’horloge locale

Niveau 4 · Coopération privée · N01 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sim)

**Résultat à obtenir** — La même suite d’entrées donne le même état avec et sans fenêtre de jeu.

## Entrées à obtenir avant exécution

- [RES-11](RES-11.md) · Le trajet de référence couvre marche, rencontre, quête, changement de zone et reprise sur la version retenue.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/client.rs](../../../apps/forge_runtime/src/module_game/cooperative/client.rs)
- [apps/forge_runtime/src/module_game/cooperative/client/avatars.rs](../../../apps/forge_runtime/src/module_game/cooperative/client/avatars.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/zone.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [RPG-23](RPG-23.md), [SIM-33](SIM-33.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Tracer Zone::step, prepare_terrain, synchronize et le déclenchement dans advance. Cartographier caméra, temps de présentation, animations et terrain chargés. Affecter à la simulation les seules données requises pour collisions et règles.
2. **Essai de référence.** Figer graine, entrée et numéro de pas. Rejouer avec un client graphique local puis avec le serveur seul alimenté par les mêmes entrées. Comparer positions, contacts, état des entités et effets durables à pas égaux.
3. **Contre-épreuve.** Modifier seulement la cadence de rendu et tourner la caméra hors du trajet. Exclure de la comparaison les horodatages et références d’affichage, jamais les événements métier.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib two_exported_areas_step_independent_physics_and_interactions
```

## Remise et reprise

**Preuve spécifique** — Liste des dépendances avec consommateur et justification, premier pas divergent ou états normalisés concordants.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SIM-31/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-12](RES-12.md).
