# RES-23 · Tester les limites de débit, de taille et les droits des invités

Niveau 4 · Coopération privée · N09 N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Un message invalide est refusé avec un coût borné et seul l’hôte administre la campagne.

## Entrées à obtenir avant exécution

- [RES-22](RES-22.md) · Une invitation expirée ou révoquée échoue et le joueur autorisé peut revenir en cours de partie.
- [QUA-21](QUA-21.md) · Les refus n’altèrent ni partie ni projet et les diagnostics masquent les secrets.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/quic.rs](../../../apps/forge_runtime/src/module_game/cooperative/quic.rs)
- [apps/forge_runtime/src/module_game/cooperative/motion.rs](../../../apps/forge_runtime/src/module_game/cooperative/motion.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [tools/forge_delivery/src/cooperative_status/polling.rs](../../../tools/forge_delivery/src/cooperative_status/polling.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/quic.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Recenser les limites codées de trame, file, admission et durée. Vérifier les droits de chaque rôle sur l’interface de contrôle. Employer exclusivement les tests défensifs du dépôt sur données synthétiques en mémoire.
2. **Essai de référence.** Comparer les cas valides et les cas de refus déjà couverts par le décodeur et le contrôle de session. Mesurer libération de la place, maintien de la partie valide et visibilité du motif.
3. **Contre-épreuve.** Vérifier par tests locaux que les droits d’un invité ne permettent pas d’administrer. Aucun essai de charge sur une adresse externe. Un champ sans borne documentée reste à examiner.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib source_admission_limit_preserves_active_streams_and_recovers_a_slot
```

## Remise et reprise

**Preuve spécifique** — Table des limites et responsables, droits par commande, temps de libération, mémoire et effets observés sur la session légitime.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-23/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-32](RES-32.md).
