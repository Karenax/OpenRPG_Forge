# LIV-14 · Expliquer les erreurs de connexion depuis le lanceur

Niveau 4 · Coopération privée · N02 N09 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#liv)

**Résultat à obtenir** — Port occupé, adresse inaccessible et réseau indisponible proposent chacun une action utile.

## Entrées à obtenir avant exécution

- [LIV-13](LIV-13.md) · Le serveur fonctionne sans affichage 3D et les prérequis de sa fenêtre sont identifiés.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [apps/forge_launcher/canonical-ui/app.js](../../../apps/forge_launcher/canonical-ui/app.js)
- [apps/forge_launcher/scripts/test-desktop.mjs](../../../apps/forge_launcher/scripts/test-desktop.mjs)
- [apps/forge_runtime/src/module_game/cooperative/quic.rs](../../../apps/forge_runtime/src/module_game/cooperative/quic.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_launcher/canonical-ui/app.js`, `apps/forge_launcher/scripts/test-desktop.mjs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [UX-24](UX-24.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Suivre la propagation d’une erreur de démarrage ou de connexion jusqu’au message du lanceur. Relier type de refus, cause compréhensible et action de récupération. Vérifier le retrait des configurations de lancement temporaires.
2. **Essai de référence.** Sur un banc privé, tester séparément port déjà utilisé par le banc, adresse de test indisponible, réseau simulé absent et version incompatible. Corriger l’entrée depuis la même interface puis recommencer.
3. **Contre-épreuve.** Annuler une tentative et relancer sans quitter le lanceur. Le joueur ne voit ni secret ni diagnostic brut, ne perd pas son profil et ne laisse aucun second processus actif.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path apps/forge_launcher/Cargo.toml --bin forge-launcher-prototype removes_transient_launch_config_when_the_child_fails_to_start
```

**Interface.** Sur les surfaces affectées, contrôler clavier, focus, refus et reprise à 1920 × 1080, 2560 × 1440 et 3840 × 2160. Inspecter les captures et relever les limites. Suivre la [matrice UX](../../tooling/UX_UI_SYSTEM.md) et les compétences indiquées dans AGENTS.md avant toute édition visuelle.

## Remise et reprise

**Preuve spécifique** — Table des messages et actions de récupération, captures au clavier et inventaire des processus de test avant et après.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/LIV-14/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [QUA-12](QUA-12.md).
