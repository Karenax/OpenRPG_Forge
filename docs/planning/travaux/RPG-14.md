# RPG-14 · Déplacer les constantes propres au jeu vers ses réglages

Niveau 4 · RPG.1 Règles des personnages · [Index](../TRAVAUX_FORGE.md#rpg) · [Action](../ACTIONS_FORGE.md#rpg) · [Stratégie](../STRATEGIE_FORGE.md#rpg)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Extraction autorisée vers les réglages du jeu, avec conservation du comportement historique.

**Résultat à obtenir** — Un ancien module relu conserve ses résultats et un second change ses règles sans toucher au moteur.

## Contexte et prérequis

Des profils distincts ont été exercés avec acteurs, inventaire, capacités, effets, rencontres et récompenses. En essai de prise concurrente, un seul inventaire a changé. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [RPG-13](RPG-13.md) — L’aperçu explique le refus et les coûts constatés dans l’export correspondent au profil.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/rules.rs](../../../crates/forge_gameplay/src/rules.rs)
- [crates/forge_gameplay/src/document.rs](../../../crates/forge_gameplay/src/document.rs)
- [crates/forge_project/src/module_package.rs](../../../crates/forge_project/src/module_package.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Recenser les constantes liées à un univers, leur valeur historique et leurs consommateurs. Soumettre l’extraction vers les données versionnées avec valeur de lecture compatible.
2. **Essai de référence.** Comparer un module antérieur et un profil volontairement différent sur le même trajet et la même graine.
3. **Contre-épreuve.** Conserver la lecture antérieure si une ancienne partie change de résultat sans décision de migration.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Les valeurs et conditions viennent du module. Relever les états par acteur et par événement, les coûts avant et après, les refus et la reprise. La règle doit être disponible dans le moteur commun et réglable dans le Studio.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/gameplay_module_ownership.rs](../../../crates/forge_project/tests/gameplay_module_ownership.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test gameplay_module_ownership
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Personnages, règles et progression.
