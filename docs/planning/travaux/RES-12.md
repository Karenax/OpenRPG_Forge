# RES-12 · Comparer les transports avec un serveur et deux clients installés distincts

Niveau 4 · Coopération privée · N01 N03 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Le choix tient compte de la latence, du coût de maintenance et d’une interaction partagée.

## Entrées à obtenir avant exécution

- [SIM-31](SIM-31.md) · La même suite d’entrées donne le même état avec et sans fenêtre de jeu.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/quic.rs](../../../apps/forge_runtime/src/module_game/cooperative/quic.rs)
- [apps/forge_runtime/src/module_game/cooperative/mod.rs](../../../apps/forge_runtime/src/module_game/cooperative/mod.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/client.rs](../../../apps/forge_runtime/src/module_game/cooperative/client.rs)
- [scripts/gate8/Invoke-CooperativeReplay.ps1](../../../scripts/gate8/Invoke-CooperativeReplay.ps1)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Suivre Link et les chemins TCP et QUIC effectivement présents. Comparer flux fiable et mouvement par datagrammes sans nouvelle dépendance. Utiliser uniquement des variantes locales déjà supportées. Conserver l’authentification de la cible Internet.
2. **Essai de référence.** Exécuter le même trajet et la même prise dans trois processus, serveur et deux clients, plan installé identique. Pour chaque chemin disponible, mesurer démarrage, délai de confirmation, débit et reprise. Documenter les coûts de maintenance.
3. **Contre-épreuve.** Désactiver les datagrammes uniquement dans le test prévu puis vérifier la commande fiable. Si une variante n’est plus disponible, justifier la comparaison historique ou déclarer la limite.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib moves_both_ways_alongside_a_reliable_command
```

Pour le témoin automatique à deux clients, fournir en PowerShell le plan installé dans $plan, le binaire correspondant dans $runtime et deux chemins neufs dans $travail et $preuve. Vérifier les empreintes. Le script couvre un sous-ensemble du trajet. Ne pas lui attribuer les autres cas.

```powershell
./scripts/gate8/Invoke-CooperativeReplay.ps1 -LaunchPlan $plan -Runtime $runtime -Work $travail -Evidence $preuve -Quic -VerifyRestart -VerifyPositionCheckpoint
```

## Remise et reprise

**Preuve spécifique** — Table des variantes, versions, identifiants de processus, mesures et justification du transport retenu. Aucun changement de pile implicite.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-12/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [LIV-13](LIV-13.md), [REC-14](REC-14.md), [RES-13](RES-13.md), [RES-21](RES-21.md), [RPG-23](RPG-23.md), [RPG-31](RPG-31.md), [SIM-32](SIM-32.md).
