# REF-32 · Installer séparément les deux jeux sur un poste sans sources ni projets témoins

Niveau 4 · REF.3 Second jeu indépendant · [Index](../TRAVAUX_FORGE.md#ref) · [Action](../ACTIONS_FORGE.md#ref) · [Stratégie](../STRATEGIE_FORGE.md#ref)

**[Clôture du 28 décembre 2026](../ACTIONS_FORGE.md#cloture-154)** · Dossier de décision clos après revue documentaire. La réalisation et les essais ci-dessous relèvent de la Gate 9, toujours planifiée. Aucun retrait autorisé.

**Résultat à obtenir** — Chaque lanceur utilise son identité et chaque partie reprend sans charger les fichiers de l’autre jeu.

## Contexte et prérequis

Des parcours ont été vérifiés avec plusieurs projets. La reproduction complète de Tidewater depuis le Studio reste à établir. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [REF-31](REF-31.md) — Un second auteur reproduit les capacités communes sans emprunter les contenus du premier.
- [REF-23](REF-23.md) — Le nouvel export prend en compte la modification et préserve les parties compatibles.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [tools/forge_delivery/src/standalone.rs](../../../tools/forge_delivery/src/standalone.rs)
- [tools/forge_delivery/src/launch.rs](../../../tools/forge_delivery/src/launch.rs)
- [tools/forge_delivery/src/installed_modules.rs](../../../tools/forge_delivery/src/installed_modules.rs)

Lecture seule. Rendre un dossier de décision avec alternatives, coût, bénéfice, risque et retour arrière. Avant une éventuelle mise en œuvre, attribuer les fichiers concernés en fonction de la décision. Aucun retrait, migration ou changement du produit au titre de cette préparation.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Préparer deux environnements sans checkout et sans contenus croisés. Identifier les paquets, profils et sauvegardes attendus pour chaque jeu.
2. **Essai de référence.** Installer A seul puis B seul, lancer hors ligne, sauvegarder et reprendre. Vérifier ensuite la coexistence et les mises à jour séparées.
3. **Contre-épreuve.** Retirer uniquement la copie d’essai de A dans l’environnement jetable. B conserve son identité, ses ressources et ses parties.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

La Gate 9 est planifiée et non ouverte. Préparer l’inventaire et les critères sur documents. Tout essai ultérieur doit passer par les outils communs, le Studio et le lanceur du jeu. Préserver les données privées et les notices de provenance.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/standalone_install.rs](../../../tools/forge_delivery/tests/standalone_install.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test standalone_install
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [REF-33](REF-33.md).
