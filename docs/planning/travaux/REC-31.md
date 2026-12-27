# REC-31 · Définir une mémoire limitée des faits connus par chaque habitant

Niveau 4 · REC.3 Village vivant à étudier · [Index](../TRAVAUX_FORGE.md#rec) · [Action](../ACTIONS_FORGE.md#rec) · [Stratégie](../STRATEGIE_FORGE.md#rec)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Travail autorisé sur le village et ses habitants. Le comportement doit rester disponible sans service IA.

**Résultat à obtenir** — Un témoin se souvient du passage et un absent ne connaît aucun fait privé.

## Contexte et prérequis

Des dialogues conditionnels, un journal et plusieurs voies vers une même récompense ont été joués localement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [REC-23](REC-23.md) — Rejouer les mêmes décisions reproduit la réaction et identifie la condition déclenchante.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/faction_observation.rs](../../../crates/forge_gameplay/src/faction_observation.rs)
- [crates/forge_gameplay/src/narrative_conditions.rs](../../../crates/forge_gameplay/src/narrative_conditions.rs)
- [crates/forge_gameplay/src/save.rs](../../../crates/forge_gameplay/src/save.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Soumettre un modèle séparant faits de campagne, observations personnelles et rumeurs avec source, date et règle d’oubli. Définir les faits interdits par personnage.
2. **Essai de référence.** Comparer témoin direct, absent et destinataire tardif d’une rumeur après sauvegarde puis oubli contrôlé.
3. **Contre-épreuve.** Un absent ne peut pas révéler une information secrète au seul motif qu’elle existe dans le projet.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Documenter les faits avant et après chaque choix, la portée des variables et l’ordre des événements. Confronter la réponse, le journal et le décor. Aucun texte généré ne peut modifier directement les faits durables.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/factions_contract.rs](../../../crates/forge_gameplay/tests/factions_contract.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test factions_contract
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [REC-32](REC-32.md), [REC-34](REC-34.md).
