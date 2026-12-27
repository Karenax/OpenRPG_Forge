# RPG-33 · Contrôler récompense et échec de quête après reconnexion

Niveau 4 · Coopération privée · N06 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#rpg)

**Résultat à obtenir** — La même demande rejouée ne produit qu’un effet durable et le journal concorde.

## Entrées à obtenir avant exécution

- [RPG-32](RPG-32.md) · La somme des quantités et des paiements reste exacte après interruption.
- [SAV-21](SAV-21.md) · Couper avant puis après confirmation laisse zéro ou un effet conforme au journal.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/server/tests/reward.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests/reward.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/client/story.rs](../../../apps/forge_runtime/src/module_game/cooperative/client/story.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/server/tests/reward.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Partir de la coupure entre écriture et accusé de réception du test reward. Relier la séquence appliquée, la récompense et la révision du journal. Vérifier la même chaîne pour l’échec prévu par le module.
2. **Essai de référence.** Remettre une quête, interrompre après écriture avant retour du reçu, redémarrer puis renvoyer la même intention. Comparer récompense, objectif et journal sur l’hôte et l’invité.
3. **Contre-épreuve.** Sur une autre copie, provoquer l’échec de la quête ou une condition de remise non satisfaite. Distinguer une quête échouée d’une simple commande refusée. Aucun gain supplémentaire.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib guest_disconnects_after_reward_is_written_and_before_acknowledgement
```

## Remise et reprise

**Preuve spécifique** — État de quête, reçu durable et différence d’inventaire sur les deux branches, avant et après reconnexion.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RPG-33/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RPG-34](RPG-34.md), [RES-35](RES-35.md).
