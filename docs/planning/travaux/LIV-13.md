# LIV-13 · Installer le jeu et les options d’hôte sur deux machines

Niveau 4 · Coopération privée · N01 N02 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#liv)

**Résultat à obtenir** — Le serveur fonctionne sans affichage 3D et les prérequis de sa fenêtre sont identifiés.

## Entrées à obtenir avant exécution

- [RES-12](RES-12.md) · Le choix tient compte de la latence, du coût de maintenance et d’une interaction partagée.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_studio/src/native_game_export.rs](../../../apps/forge_studio/src/native_game_export.rs)
- [tools/forge_delivery/src/game_builder.rs](../../../tools/forge_delivery/src/game_builder.rs)
- [tools/forge_delivery/src/standalone.rs](../../../tools/forge_delivery/src/standalone.rs)
- [tools/forge_delivery/src/launch.rs](../../../tools/forge_delivery/src/launch.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [tools/forge_delivery/tests/standalone_install.rs](../../../tools/forge_delivery/tests/standalone_install.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Suivre la configuration multijoueur du projet jusqu’au paquet installé et au plan de lancement. Recenser exécutables, dépendances, profils, versions et notices nécessaires à l’hôte et aux clients.
2. **Essai de référence.** Sur deux postes autorisés, installer dans des profils de test sans checkout. Lancer l’hôte sans client, rejoindre depuis l’autre poste, puis lancer un joueur sur l’hôte. Vérifier séparément les besoins graphiques de la fenêtre et ceux de la simulation.
3. **Contre-épreuve.** Avec une copie de paquet invalide, vérifier le refus avant démarrage. Si aucune machine sans pilote 3D n’est disponible, laisser cette limite ouverte sans désinstaller un pilote utilisateur.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test standalone_install corrupt_active_game_is_refused_before_launcher_or_module_spawn
```

**Interface.** Sur les surfaces affectées, contrôler clavier, focus, refus et reprise à 1920 × 1080, 2560 × 1440 et 3840 × 2160. Inspecter les captures et relever les limites. Suivre la [matrice UX](../../tooling/UX_UI_SYSTEM.md) et les compétences indiquées dans AGENTS.md avant toute édition visuelle.

## Remise et reprise

**Preuve spécifique** — Inventaire et empreintes des deux installations, processus et dépendances observées, critères réellement exercés par machine.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/LIV-13/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [LIV-14](LIV-14.md), [LIV-21](LIV-21.md), [RES-32](RES-32.md), [RES-33](RES-33.md).
