# STU-35 · Retirer les anciens accès après comparaison par profil

Niveau 4 · STU.3 Essai et retour à l’atelier · [Index](../TRAVAUX_FORGE.md#stu) · [Action](../ACTIONS_FORGE.md#stu) · [Stratégie](../STRATEGIE_FORGE.md#stu)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Remplacement autorisé sous condition. Vérifier les usages, l’absence de régression et la restauration avant tout retrait.

**Résultat à obtenir** — Chaque commande et raccourci reste accessible sur projet neuf et existant avec retour possible.

## Contexte et prérequis

Une réplique modifiée a été retrouvée après redémarrage du Studio dans Les Trois Cairns. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [STU-34](STU-34.md) — L’auteur réimporte le module et installe séparément le jeu sans modifier les sources.
- [STU-24](STU-24.md) — L’auteur retrouve chaque lien à réparer et peut renoncer sans perte.
- [UX-23](UX-23.md) — Sur les trois tailles, aucun bouton essentiel ne disparaît et le focus reste visible.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/design/PLAN_REFONTE_STUDIO_20261212.md](../../../docs/design/PLAN_REFONTE_STUDIO_20261212.md).

## Périmètre technique

- [apps/forge_studio/src/authoring_controls.rs](../../../apps/forge_studio/src/authoring_controls.rs)
- [apps/forge_studio/src/authoring_shortcuts.rs](../../../apps/forge_studio/src/authoring_shortcuts.rs)
- [apps/forge_studio/src/atelier_ui.rs](../../../apps/forge_studio/src/atelier_ui.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Rapprocher la liste STU-11 des usages encore actifs. Soumettre au propriétaire la liste des accès à retirer, leurs remplaçants, le risque et la méthode de retour par famille.
2. **Essai de référence.** Après accord, basculer une seule famille et rejouer menus, clavier et restauration sur projet neuf puis existant.
3. **Contre-épreuve.** Toute commande orpheline impose de conserver son accès initial.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver un seul état du projet. Les mutations passent par les commandes du domaine avec aperçu, révision, inverse et audit. Mesurer aussi la continuité de la sélection, de la caméra et du brouillon entre deux vues.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [apps/forge_studio/tests/atelier_selection.rs](../../../apps/forge_studio/tests/atelier_selection.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_studio --test atelier_selection
```

Le jeu de données [apps/forge_studio/tests/ux_editor_fixture.rs](../../../apps/forge_studio/tests/ux_editor_fixture.rs) requiert une copie de données UX isolée et le Studio fermé. Ne pas le lancer dans le projet de travail.

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Studio et projets.
