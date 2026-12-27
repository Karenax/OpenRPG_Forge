# SIM-33 · Arbitrer deux commandes opposées sur une ouverture

Niveau 4 · Coopération privée · N05 N08 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sim)

**Résultat à obtenir** — Les deux clients retrouvent la même porte, la même collision et un seul état après reprise.

## Entrées à obtenir avant exécution

- [SIM-32](SIM-32.md) · Une valeur incohérente de vitesse, quantité ou dégâts ne modifie pas le résultat autorisé.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/passage.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/passage.rs)
- [apps/forge_runtime/src/module_game/cooperative/client.rs](../../../apps/forge_runtime/src/module_game/cooperative/client.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/zone.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [SIM-31](SIM-31.md), [RPG-23](RPG-23.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Différencier traversée de zone et porte interactive. Localiser la propriété d’ouverture dans les règles et les volumes physiques correspondants. Contrôler l’ordre des intentions au pas du serveur puis la mise à jour des deux vues.
2. **Essai de référence.** Avec une porte éditable du module, ouvrir et fermer au même pas depuis deux places. Inverser les arrivées, tenter un franchissement après confirmation puis reprendre la sauvegarde.
3. **Contre-épreuve.** Renvoyer l’ordre perdant avec sa séquence d’origine. Un simple passage de zone ne prouve pas une fermeture physique. Si l’interaction manque, décrire la capacité à exposer.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib crossing_persists_before_moving_the_body_or_notifying_the_client
```

## Remise et reprise

**Preuve spécifique** — Séquence retenue, état de la porte, résultat du contact et position de chaque joueur après reprise.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SIM-33/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SIM-34](SIM-34.md).
