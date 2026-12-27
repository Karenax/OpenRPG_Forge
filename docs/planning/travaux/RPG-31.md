# RPG-31 · Arbitrer le ramassage concurrent d’un objet unique

Niveau 4 · Coopération privée · N04 N06 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#rpg)

**Résultat à obtenir** — Un joueur reçoit l’objet et l’autre un refus, y compris après répétition de la demande.

## Entrées à obtenir avant exécution

- [RES-12](RES-12.md) · Le choix tient compte de la latence, du coût de maintenance et d’une interaction partagée.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/server/tests.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Suivre Intent::Pickup de apply_reliable_input à execute_actions puis au checkpoint. Regrouper les réponses par propriétaire et séquence, distinguer la reprise de la requête et une seconde prise réelle.
2. **Essai de référence.** Placer deux joueurs à portée du même objet unique. Demander la prise simultanément, inverser le premier arrivant sur une copie neuve puis relancer la campagne. Comparer le sol et les deux inventaires.
3. **Contre-épreuve.** Rejouer la séquence gagnante après perte de réponse puis envoyer une autre séquence pour le même objet. Compter une mutation et un refus concurrent, sans exiger deux gains.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib reliable_action_after_newer_motion_is_retained_once
```

Pour le témoin automatique à deux clients, fournir en PowerShell le plan installé dans $plan, le binaire correspondant dans $runtime et deux chemins neufs dans $travail et $preuve. Vérifier les empreintes. Le script couvre un sous-ensemble du trajet. Ne pas lui attribuer les autres cas.

```powershell
./scripts/gate8/Invoke-CooperativeReplay.ps1 -LaunchPlan $plan -Runtime $runtime -Work $travail -Evidence $preuve -Quic -VerifyRestart -VerifyPositionCheckpoint
```

## Remise et reprise

**Preuve spécifique** — Reçus des deux places, identifiant de l’objet et conservation de la quantité totale au sol et en inventaire.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RPG-31/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RPG-32](RPG-32.md).
