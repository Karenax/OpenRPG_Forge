# SAV-33 · Tester le retour à une version compatible du jeu

Niveau 4 · Coopération privée · N09 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sav)

**Résultat à obtenir** — Une campagne plus récente reste protégée et l’ancienne s’ouvre avec ses modules.

## Entrées à obtenir avant exécution

- [SAV-23](SAV-23.md) · Les références et récompenses restent exactes et l’original est réutilisable en cas de refus.
- [LIV-22](LIV-22.md) · Une mise à jour incomplète préserve les réglages et toutes les campagnes.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [tools/forge_delivery/src/standalone.rs](../../../tools/forge_delivery/src/standalone.rs)
- [apps/forge_launcher/src/maintenance.rs](../../../apps/forge_launcher/src/maintenance.rs)
- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [tools/forge_delivery/tests/standalone_install.rs](../../../tools/forge_delivery/tests/standalone_install.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Séparer révision du jeu, schéma de campagne et génération de sauvegarde. Identifier la version visée par le plan de retour et les décisions de compatibilité de Campaign::open.
2. **Essai de référence.** Installer A, sauvegarder puis conserver une copie. Installer B, faire progresser une seconde copie et revenir à A. Reprendre la partie A avec son module puis contrôler la protection de la campagne B.
3. **Contre-épreuve.** Présenter à A une campagne incompatible et comparer ses empreintes. Revenir à B et retrouver sa progression. Ne jamais déduire une restauration de partie d’un simple retour du lanceur.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test standalone_install two_games_upgrade_and_rollback_keep_separate_user_saves
```

## Remise et reprise

**Preuve spécifique** — Matrice version du jeu et génération de campagne, empreintes avant et après chaque tentative, résultat de la réouverture sous B.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SAV-33/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SAV-34](SAV-34.md), [RES-35](RES-35.md).
