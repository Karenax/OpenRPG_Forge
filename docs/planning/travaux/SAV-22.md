# SAV-22 · Reprendre après espace insuffisant, écriture interrompue ou copie corrompue

Niveau 4 · Coopération privée · N06 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sav)

**Résultat à obtenir** — La dernière version saine reste récupérable et aucune réussite fictive n’est annoncée.

## Entrées à obtenir avant exécution

- [SAV-21](SAV-21.md) · Couper avant puis après confirmation laisse zéro ou un effet conforme au journal.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [tools/forge_delivery/src/cooperative_status.rs](../../../tools/forge_delivery/src/cooperative_status.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/campaign.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [SAV-12](SAV-12.md), [SAV-21](SAV-21.md), [SAV-23](SAV-23.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Contrôler write_checkpoints et inspect_campaign_recovery. Introduire les fautes dans le banc de stockage ou sur un volume d’essai borné, sans saturer un disque utilisateur. Identifier le dernier point récupérable.
2. **Essai de référence.** Après un premier état confirmé, simuler espace insuffisant, interruption d’écriture puis copie courante tronquée dans trois cas isolés. Relancer, examiner le diagnostic et reprendre la dernière copie saine.
3. **Contre-épreuve.** Rendre les deux copies invalides sur une autre fixture. Exiger un arrêt explicite sans réinitialisation de la campagne ni faux accusé. Rétablir l’espace et rejouer la commande une fois.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib crossing_persists_before_moving_the_body_or_notifying_the_client
```

## Remise et reprise

**Preuve spécifique** — Empreintes des générations, erreur affichée, dernier effet retrouvé et succès du nouvel essai. Noter séparément une récupération manuelle.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SAV-22/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SAV-23](SAV-23.md), [SAV-32](SAV-32.md).
