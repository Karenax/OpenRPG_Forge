# RPG-23 · Vérifier cible, menace, santé, interruption, mort et retour en groupe

Niveau 4 · Coopération privée · N03 N05 N06 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#rpg)

**Résultat à obtenir** — Deux actions simultanées et un sort interrompu donnent le même résultat sur les clients.

## Entrées à obtenir avant exécution

- [RES-12](RES-12.md) · Le choix tient compte de la latence, du coût de maintenance et d’une interaction partagée.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/client.rs](../../../apps/forge_runtime/src/module_game/cooperative/client.rs)
- [crates/forge_gameplay/src/ability_runtime.rs](../../../crates/forge_gameplay/src/ability_runtime.rs)
- [crates/forge_gameplay/src/simulation.rs](../../../crates/forge_gameplay/src/simulation.rs)
- [crates/forge_gameplay/tests/first_loop.rs](../../../crates/forge_gameplay/tests/first_loop.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/zone.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [SIM-31](SIM-31.md), [SIM-33](SIM-33.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Suivre execute_actions, confirm_combat et project_combat. Relever les règles du module pour cible, menace, coût, interruption, mort et retour. Ne jamais calculer une seconde conséquence côté client.
2. **Essai de référence.** À deux contre la même cible, envoyer deux actions au même pas puis inverser l’ordre. Interrompre une capacité avant effet et reconnecter un joueur au moment de la mort. Comparer ressources, états et cible à chaque pas confirmé.
3. **Contre-épreuve.** Refuser une action sans endurance et contrôler que le coût ne s’applique pas. Si la capacité ou la menace ne peut pas être pilotée dans l’export, isoler le manque par règle.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_gameplay --test first_loop exhausted_stamina_refuses_attack_atomically_and_survives_resume
```

## Remise et reprise

**Preuve spécifique** — Chronologie par acteur et séquence avec état serveur et deux projections, coûts et effets avant et après retour.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RPG-23/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RPG-24](RPG-24.md).
