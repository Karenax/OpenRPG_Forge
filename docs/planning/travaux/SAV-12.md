# SAV-12 · Identifier campagne, joueur, zone et révision de chaque module

Niveau 4 · Coopération privée · N07 N09 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sav)

**Résultat à obtenir** — Une reprise dans une version incompatible s’arrête avant écriture.

## Entrées à obtenir avant exécution

- [RES-11](RES-11.md) · Le trajet de référence couvre marche, rencontre, quête, changement de zone et reprise sur la version retenue.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/mod.rs](../../../apps/forge_runtime/src/module_game/cooperative/mod.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [crates/forge_gameplay/src/save.rs](../../../crates/forge_gameplay/src/save.rs)
- [crates/forge_gameplay/tests/save_integrity.rs](../../../crates/forge_gameplay/tests/save_integrity.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/campaign.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [SAV-21](SAV-21.md), [SAV-22](SAV-22.md), [SAV-23](SAV-23.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Relier Identity, owners, roster, residence et la révision du module au plan de lancement. Repérer le contrôle dans Campaign::open avant tout changement d’état durable.
2. **Essai de référence.** Créer une campagne de deux places sur une copie de travail, rouvrir dans le même ordre puis changer séparément la version du module, la zone et l’ordre des joueurs sur trois copies.
3. **Contre-épreuve.** Comparer les empreintes des sauvegardes avant et après refus. Un autre jeu ne peut pas récupérer la campagne par simple égalité de noms. Distinguer fichiers de verrou temporaires et contenu persistant.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_gameplay --test save_integrity cooperative_save_requires_the_original_ordered_party
```

## Remise et reprise

**Preuve spécifique** — Table de compatibilité et empreintes des documents conservés, identifiants de joueurs pseudonymisés.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SAV-12/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SAV-13](SAV-13.md).
