# RPG-32 · Vérifier consommation, échange, capacité et coûts en cas de refus

Niveau 4 · Coopération privée · N04 N06 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#rpg)

**Résultat à obtenir** — La somme des quantités et des paiements reste exacte après interruption.

## Entrées à obtenir avant exécution

- [RPG-31](RPG-31.md) · Un joueur reçoit l’objet et l’autre un refus, y compris après répétition de la demande.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [crates/forge_gameplay/src/campaign_inventory.rs](../../../crates/forge_gameplay/src/campaign_inventory.rs)
- [crates/forge_gameplay/src/actions.rs](../../../crates/forge_gameplay/src/actions.rs)
- [crates/forge_gameplay/src/simulation.rs](../../../crates/forge_gameplay/src/simulation.rs)
- [apps/forge_runtime/src/module_game/cooperative/mod.rs](../../../apps/forge_runtime/src/module_game/cooperative/mod.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [crates/forge_gameplay/tests/save_integrity.rs](../../../crates/forge_gameplay/tests/save_integrity.rs)

En cas de correction explicitement confiée, limiter le diff à `crates/forge_gameplay/src/campaign_inventory.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Distinguer carry_campaign_inventory_to entre zones et transfert volontaire entre joueurs. Inventorier commandes de consommation, paiement et échange dans les règles et dans Intent. Si une commande manque, décrire le contrat manquant et arrêter ce sous-cas avant toute extension du protocole.
2. **Essai de référence.** Avec deux inventaires connus, vérifier séparément consommation, transaction acceptée puis capacité pleine. Contrôler variation des deux soldes, coûts déclarés et quantités consommées. Interrompre au moment de la confirmation et reprendre.
3. **Contre-épreuve.** Répéter le même identifiant et tester fonds insuffisants. Aucun débit isolé, objet orphelin ou dépassement de capacité. Une réussite entre zones ne couvre pas un échange entre joueurs.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_gameplay --test save_integrity campaign_handover_respects_capacity_and_replays_each_local_ledger
```

## Remise et reprise

**Preuve spécifique** — Grand livre avant et après par acteur, coût, variation justifiée et liste des opérations réellement exposées dans le jeu.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RPG-32/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RPG-33](RPG-33.md).
