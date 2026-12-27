# REC-36 · Évaluer la cohérence du village après un vol puis une restitution

Niveau 4 · REC.3 Village vivant à étudier · [Index](../TRAVAUX_FORGE.md#rec) · [Action](../ACTIONS_FORGE.md#rec) · [Stratégie](../STRATEGIE_FORGE.md#rec)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Travail autorisé sur le village et ses habitants. Le comportement doit rester disponible sans service IA.

**Résultat à obtenir** — Témoin, rumeur et réaction du chef restent explicables sur plusieurs sessions, avec coût et intérêt comparés au récit écrit.

## Contexte et prérequis

Des dialogues conditionnels, un journal et plusieurs voies vers une même récompense ont été joués localement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [REC-35](REC-35.md) — Seules les intentions permises et les informations connues de l’habitant sont acceptées.
- [REC-33](REC-33.md) — Sans modèle, la campagne reprend et aucune conséquence ne dépend d’un texte généré à la volée.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/faction_observation.rs](../../../crates/forge_gameplay/src/faction_observation.rs)
- [crates/forge_gameplay/src/faction_ledger.rs](../../../crates/forge_gameplay/src/faction_ledger.rs)
- [crates/forge_gameplay/src/save.rs](../../../crates/forge_gameplay/src/save.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Établir la table des faits du village du forgeron, leurs témoins et les réactions permises avant et après restitution. Définir la version scriptée de comparaison.
2. **Essai de référence.** Jouer vol observé et non observé, transmission de la rumeur, restitution et réaction du chef sur plusieurs sessions.
3. **Contre-épreuve.** Une restitution ne doit pas faire oublier un témoignage encore valide ni informer instantanément toute la population.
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

**Résultat utilisé ensuite par** · [REC-37](REC-37.md).
