# LIV-22 · Vérifier le paquet puis réparer ou restaurer la version précédente

Niveau 4 · Coopération privée · Maintenance N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#liv)

**Résultat à obtenir** — Une mise à jour incomplète préserve les réglages et toutes les campagnes.

## Entrées à obtenir avant exécution

- [LIV-21](LIV-21.md) · Une coupure ou un disque plein laisse l’installation précédente jouable.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_launcher/src/maintenance.rs](../../../apps/forge_launcher/src/maintenance.rs)
- [tools/forge_delivery/src/standalone.rs](../../../tools/forge_delivery/src/standalone.rs)
- [tools/forge_delivery/src/install.rs](../../../tools/forge_delivery/src/install.rs)
- [tools/forge_delivery/src/installed_modules/recovery.rs](../../../tools/forge_delivery/src/installed_modules/recovery.rs)
- [tools/forge_delivery/tests/standalone_install.rs](../../../tools/forge_delivery/tests/standalone_install.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_launcher/src/maintenance.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [LIV-21](LIV-21.md). Relire le diff du dernier intervenant avant de reprendre.

**Écriture commune à coordonner avec** [LIV-21](LIV-21.md), [LIV-23](LIV-23.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Distinguer validation du paquet, activation, réparation et retour à la tête précédente. Vérifier la révision examinée au moment de confirmer. Isoler les données utilisateur de l’installation de test.
2. **Essai de référence.** Installer A, préparer B, interrompre avant activation, rouvrir puis vérifier A. Activer B valide, contrôler la réparation d’une copie altérée et revenir à A. Comparer les sauvegardes et réglages après chaque étape.
3. **Contre-épreuve.** Refuser un ancien plan après changement de version et une archive altérée. N’enlever que les fichiers du candidat défaillant dans le profil jetable. Une réinstallation complète ne vaut pas preuve de réparation ciblée.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test standalone_install rejected_update_cleans_only_its_new_package_and_preserves_rollback
```

**Interface.** Sur les surfaces affectées, contrôler clavier, focus, refus et reprise à 1920 × 1080, 2560 × 1440 et 3840 × 2160. Inspecter les captures et relever les limites. Suivre la [matrice UX](../../tooling/UX_UI_SYSTEM.md) et les compétences indiquées dans AGENTS.md avant toute édition visuelle.

## Remise et reprise

**Preuve spécifique** — Table des versions actives et de secours, empreintes des paquets et des données, essais de démarrage et absence de modification du second jeu.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/LIV-22/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SAV-33](SAV-33.md), [LIV-23](LIV-23.md), [LIV-24](LIV-24.md), [LIV-25](LIV-25.md).
