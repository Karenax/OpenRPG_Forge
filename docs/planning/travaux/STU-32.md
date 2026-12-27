# STU-32 · Lancer le jeu séparément depuis une sélection

Niveau 4 · STU.3 Essai et retour à l’atelier · [Index](../TRAVAUX_FORGE.md#stu) · [Action](../ACTIONS_FORGE.md#stu) · [Stratégie](../STRATEGIE_FORGE.md#stu)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Le retour replace la caméra et le curseur sans inscrire la partie dans le projet.

## Contexte et prérequis

Une réplique modifiée a été retrouvée après redémarrage du Studio dans Les Trois Cairns. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [STU-31](STU-31.md) — Une fermeture imprévue conserve la dernière révision valide et distingue le brouillon.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/design/PLAN_REFONTE_STUDIO_20261212.md](../../../docs/design/PLAN_REFONTE_STUDIO_20261212.md).

## Périmètre technique

- [apps/forge_studio/src/authoring_native_game.rs](../../../apps/forge_studio/src/authoring_native_game.rs)
- [apps/forge_studio/src/authoring_playtest_controls.rs](../../../apps/forge_studio/src/authoring_playtest_controls.rs)
- [crates/forge_project/src/authoring/playtest.rs](../../../crates/forge_project/src/authoring/playtest.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `apps/forge_studio/src/authoring_native_game.rs`, `crates/forge_project/tests/game_save_host.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [SAV-11](SAV-11.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Capturer sélection, caméra et révision avant le lancement séparé. Donner au jeu un espace de sauvegarde d’essai et restituer la vue à la fin du processus.
2. **Essai de référence.** Lancer depuis le gué, traverser puis quitter. Comparer caméra, sélection, brouillon et empreintes des sources.
3. **Contre-épreuve.** Simuler un échec au démarrage puis un arrêt imprévu. Le bouton redevient disponible sans importer la partie.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver un seul état du projet. Les mutations passent par les commandes du domaine avec aperçu, révision, inverse et audit. Mesurer aussi la continuité de la sélection, de la caméra et du brouillon entre deux vues.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/game_save_host.rs](../../../crates/forge_project/tests/game_save_host.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test game_save_host
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [STU-33](STU-33.md).
