# REC-32 · Simuler métiers, ressources et échanges à l’échelle du village

Niveau 4 · REC.3 Village vivant à étudier · [Index](../TRAVAUX_FORGE.md#rec) · [Action](../ACTIONS_FORGE.md#rec) · [Stratégie](../STRATEGIE_FORGE.md#rec)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Travail autorisé sur le village et ses habitants. Le comportement doit rester disponible sans service IA.

**Résultat à obtenir** — Sur plusieurs journées les stocks se justifient et la quête principale reste accessible.

## Contexte et prérequis

Des dialogues conditionnels, un journal et plusieurs voies vers une même récompense ont été joués localement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [REC-31](REC-31.md) — Un témoin se souvient du passage et un absent ne connaît aucun fait privé.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/temporal_schedule.rs](../../../crates/forge_gameplay/src/temporal_schedule.rs)
- [crates/forge_gameplay/src/containers.rs](../../../crates/forge_gameplay/src/containers.rs)
- [crates/forge_gameplay/src/temporal_clock.rs](../../../crates/forge_gameplay/src/temporal_clock.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Proposer une journée de village bornée avec horaires, besoins, entrées et sorties de stock. Définir les ressources réservées aux quêtes et le coût de simulation maximal.
2. **Essai de référence.** Tracer trois journées complètes puis la même période avec interruption. Rapprocher quantités produites, consommées, échangées et restantes.
3. **Contre-épreuve.** Un commerce épuisé ne doit pas rendre la quête principale impossible sans solution déterministe.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Documenter les faits avant et après chaque choix, la portée des variables et l’ordre des événements. Confronter la réponse, le journal et le décor. Aucun texte généré ne peut modifier directement les faits durables.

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

**Résultat utilisé ensuite par** · [REC-33](REC-33.md).
