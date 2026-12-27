# RES-24 · Vérifier présence, expulsion, arrêt explicite et sauvegarde depuis la fenêtre hôte

Niveau 4 · Coopération privée · N07 N10 N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Fermer la fenêtre laisse tourner la partie et arrêter le serveur avertit les joueurs du résultat.

## Entrées à obtenir avant exécution

- [RES-21](RES-21.md) · Un code invalide, une session complète ou un module différent donnent chacun un refus compréhensible.
- [UX-24](UX-24.md) · Un invité comprend comment revenir après un refus et l’hôte retrouve la session au clavier.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [apps/forge_launcher/canonical-ui/app.js](../../../apps/forge_launcher/canonical-ui/app.js)
- [tools/forge_delivery/src/cooperative_status/authority.rs](../../../tools/forge_delivery/src/cooperative_status/authority.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_launcher/src/cooperative.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [RES-21](RES-21.md), [SAV-32](SAV-32.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Tracer start_host, reattach, change_guest_invitation, stop et authority_control. Distinguer la fin de la fenêtre, le départ de l’hôte joueur et l’arrêt explicite du service.
2. **Essai de référence.** Lancer une campagne, inviter deux joueurs, fermer puis rouvrir l’administration. Expulser uniquement l’un d’eux. Déclencher ensuite un arrêt explicite puis vérifier la campagne sauvegardée.
3. **Contre-épreuve.** Tester la fermeture de l’interface sans ordre d’arrêt et la répétition de l’ordre pendant la sauvegarde. L’autre joueur ne doit pas perdre sa place lors de l’expulsion.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib unbounded_host_requires_the_launcher_stop_command
```

**Interface.** Sur les surfaces affectées, contrôler clavier, focus, refus et reprise à 1920 × 1080, 2560 × 1440 et 3840 × 2160. Inspecter les captures et relever les limites. Suivre la [matrice UX](../../tooling/UX_UI_SYSTEM.md) et les compétences indiquées dans AGENTS.md avant toute édition visuelle.

## Remise et reprise

**Preuve spécifique** — Chronologie des présences et du processus, messages côté invités, résultat de l’arrêt et reprise au dernier état confirmé.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-24/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-25](RES-25.md).
