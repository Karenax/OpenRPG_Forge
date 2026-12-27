# RES-25 · Confronter les compteurs d’hébergement aux mesures du système

Niveau 4 · Coopération privée · N01 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Processeur, mémoire, disque, débit et files correspondent aux relevés et une mesure absente est signalée.

## Entrées à obtenir avant exécution

- [RES-24](RES-24.md) · Fermer la fenêtre laisse tourner la partie et arrêter le serveur avertit les joueurs du résultat.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_launcher/src/cooperative/metrics.rs](../../../apps/forge_launcher/src/cooperative/metrics.rs)
- [apps/forge_runtime/src/module_game/cooperative/status.rs](../../../apps/forge_runtime/src/module_game/cooperative/status.rs)
- [tools/forge_delivery/src/cooperative_status.rs](../../../tools/forge_delivery/src/cooperative_status.rs)
- [scripts/gate8/read_step_trace.py](../../../scripts/gate8/read_step_trace.py)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_launcher/src/cooperative/metrics.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Rapprocher StatusPublisher, current_status et fresh du processus réellement surveillé. Aligner unité, cadence et fenêtre des mesures système pour les processeurs, la mémoire résidente, les entrées-sorties et le débit. Comparer les files aux compteurs internes.
2. **Essai de référence.** Relever au repos, après admission, en déplacement et pendant une sauvegarde. Pour chaque série identifier source, horloge, intervalle et tolérance convenue avant mesure.
3. **Contre-épreuve.** Interrompre la télémétrie du banc et changer d’instance. Une valeur périmée devient indisponible, jamais zéro mesuré. Exclure les fenêtres incomplètes de débit.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path apps/forge_launcher/Cargo.toml --bin forge-launcher-prototype telemetry_requires_fresh_data_from_the_host_instance
```

**Interface.** Sur les surfaces affectées, contrôler clavier, focus, refus et reprise à 1920 × 1080, 2560 × 1440 et 3840 × 2160. Inspecter les captures et relever les limites. Suivre la [matrice UX](../../tooling/UX_UI_SYSTEM.md) et les compétences indiquées dans AGENTS.md avant toute édition visuelle.

## Remise et reprise

**Preuve spécifique** — Table des écarts absolus et relatifs, intervalles incomplets et état de l’interface sans échantillon valide.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-25/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-33](RES-33.md).
