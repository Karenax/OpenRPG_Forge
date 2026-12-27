# RPG-24 · Rejouer les règles de groupe et le partage d’expérience

Niveau 4 · Coopération privée · N05 N06 N07 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#rpg)

**Résultat à obtenir** — Un départ puis un retour pendant la rencontre ne doublent aucune attribution.

## Entrées à obtenir avant exécution

- [RPG-23](RPG-23.md) · Deux actions simultanées et un sort interrompu donnent le même résultat sur les clients.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [crates/forge_gameplay/src/simulation.rs](../../../crates/forge_gameplay/src/simulation.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [crates/forge_gameplay/tests/save_integrity.rs](../../../crates/forge_gameplay/tests/save_integrity.rs)

En cas de correction explicitement confiée, limiter le diff à `crates/forge_gameplay/src/simulation.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Identifier la règle de partage du module, les membres admissibles et le moment d’attribution. Tracer new_cooperative_party et la restauration de roster. Vérifier la persistance du bénéficiaire avant la projection.
2. **Essai de référence.** Créer deux membres de progression différente. Faire quitter le second juste avant la fin d’une rencontre puis juste après sur une autre copie. Revenir et comparer les gains à la règle retenue.
3. **Contre-épreuve.** Rejouer le même résultat après reconnexion et tenter une reprise avec les places inversées. Si le module ne prévoit aucune expérience, signaler le cas non couvert, sans inventer de barème.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_gameplay --test save_integrity cooperative_save_requires_the_original_ordered_party
```

## Remise et reprise

**Preuve spécifique** — Tableau par personnage, éligibilité, gain prévu et reçu, rang après reprise et identifiant d’événement.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RPG-24/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-35](RES-35.md).
