# RES-22 · Lier la reprise au joueur et au personnage autorisés

Niveau 4 · Coopération privée · N07 N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Une invitation expirée ou révoquée échoue et le joueur autorisé peut revenir en cours de partie.

## Entrées à obtenir avant exécution

- [RES-21](RES-21.md) · Un code invalide, une session complète ou un module différent donnent chacun un refus compréhensible.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [tools/forge_delivery/src/cooperative_status/invitations.rs](../../../tools/forge_delivery/src/cooperative_status/invitations.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `tools/forge_delivery/src/cooperative_status/invitations.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Distinguer identité durable, place, génération d’admission et invitation de session. Examiner admission et is_current_admission avec les transitions d’expiration, de révocation et de remplacement.
2. **Essai de référence.** Faire entrer un invité en cours de campagne. Couper la liaison puis le faire revenir avec sa place valide. Renouveler cette place et répéter après arrêt et restauration avec les nouveaux accès autorisés.
3. **Contre-épreuve.** À l’aide d’une horloge de test, comparer juste avant et à l’échéance. L’ancienne session ne récupère pas une place restaurée et le retour valide ne duplique pas le corps.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib previous_session_invitation_cannot_claim_the_restored_guest
```

## Remise et reprise

**Preuve spécifique** — Table anonymisée des générations, présence, personnage et état durable avant et après chaque transition.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-22/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-23](RES-23.md), [RES-26](RES-26.md), [SAV-31](SAV-31.md).
