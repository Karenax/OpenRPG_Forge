# RPG-25 · Étudier une pause tactique sur une rencontre courte

Niveau 4 · RPG.2 Rencontres et groupe · [Index](../TRAVAUX_FORGE.md#rpg) · [Action](../ACTIONS_FORGE.md#rpg) · [Stratégie](../STRATEGIE_FORGE.md#rpg)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Étude comparative autorisée. Aucune adoption de la pause à ce stade.

**Résultat à obtenir** — La comparaison décrit contrôle du temps, lisibilité et limites en coopération avant toute adoption.

## Contexte et prérequis

Des profils distincts ont été exercés avec acteurs, inventaire, capacités, effets, rencontres et récompenses. En essai de prise concurrente, un seul inventaire a changé. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [RPG-22](RPG-22.md) — Le même personnage réagit différemment après un choix et reprend sa routine au retour au calme.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/simulation.rs](../../../crates/forge_gameplay/src/simulation.rs)
- [crates/forge_gameplay/src/temporal_clock.rs](../../../crates/forge_gameplay/src/temporal_clock.rs)
- [apps/forge_runtime/src/module_game/input.rs](../../../apps/forge_runtime/src/module_game/input.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Soumettre les règles de temps, d’entrée et d’autorité pour une pause facultative. Distinguer pause solo et attente locale d’un invité.
2. **Essai de référence.** Comparer une courte rencontre avec et sans pause sur les mêmes actions. Relever délais, effets actifs et lisibilité des décisions.
3. **Contre-épreuve.** Une mise en pause locale ne peut pas suspendre unilatéralement le serveur. Reporter si la règle collective manque.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Les valeurs et conditions viennent du module. Relever les états par acteur et par événement, les coûts avant et après, les refus et la reprise. La règle doit être disponible dans le moteur commun et réglable dans le Studio.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/temporal_contract.rs](../../../crates/forge_gameplay/tests/temporal_contract.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test temporal_contract
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Personnages, règles et progression.
