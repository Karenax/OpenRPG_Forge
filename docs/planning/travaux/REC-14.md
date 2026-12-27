# REC-14 · Vérifier choix simultanés et progression personnelle ou commune

Niveau 4 · Coopération privée · N04 N06 N07 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#rec)

**Résultat à obtenir** — Un nouvel arrivant retrouve les seuls objectifs et récompenses qui lui reviennent.

## Entrées à obtenir avant exécution

- [RES-12](RES-12.md) · Le choix tient compte de la latence, du coût de maintenance et d’une interaction partagée.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/client/story.rs](../../../apps/forge_runtime/src/module_game/cooperative/client/story.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [crates/forge_gameplay/src/narrative_runtime.rs](../../../crates/forge_gameplay/src/narrative_runtime.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests/narrative.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests/narrative.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/client/story.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Écriture commune à coordonner avec** [UX-32](UX-32.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Repérer choose_dialogue, receive_journal, journal_page et la validation de la réponse. Déterminer pour chaque quête si le propriétaire de la progression est le joueur ou le groupe. Relever la révision de l’offre.
2. **Essai de référence.** Sur deux quêtes de portées différentes, choisir en même temps deux réponses incompatibles puis faire entrer un troisième joueur. Comparer les journaux, les objectifs et les bénéficiaires après réouverture.
3. **Contre-épreuve.** Rejouer un ancien choix après fermeture du dialogue. Une offre périmée ne modifie aucun fait. Si une portée n’est pas éditable, conserver la réserve correspondante.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib provider_failures_preserve_authoritative_combat_quest_and_pickup
```

## Remise et reprise

**Preuve spécifique** — Matrice choix, portée, ordre confirmé, faits et récompenses des trois joueurs, y compris le nouvel arrivant.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/REC-14/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-35](RES-35.md).
