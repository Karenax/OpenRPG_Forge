# REC-23 · Expliquer les réactions de faction et l’ordre des événements

Niveau 4 · REC.2 Scènes et événements · [Index](../TRAVAUX_FORGE.md#rec) · [Action](../ACTIONS_FORGE.md#rec) · [Stratégie](../STRATEGIE_FORGE.md#rec)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Rejouer les mêmes décisions reproduit la réaction et identifie la condition déclenchante.

## Contexte et prérequis

Des dialogues conditionnels, un journal et plusieurs voies vers une même récompense ont été joués localement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [REC-22](REC-22.md) — Une boucle invalide s’arrête avec une cause lisible et ne bloque pas la partie.
- [RPG-22](RPG-22.md) — Le même personnage réagit différemment après un choix et reprend sa routine au retour au calme.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/faction_ledger.rs](../../../crates/forge_gameplay/src/faction_ledger.rs)
- [crates/forge_gameplay/src/faction_runtime.rs](../../../crates/forge_gameplay/src/faction_runtime.rs)
- [crates/forge_gameplay/src/temporal_schedule.rs](../../../crates/forge_gameplay/src/temporal_schedule.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_gameplay/src/faction_ledger.rs`, `crates/forge_gameplay/tests/factions_contract.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [RPG-22](RPG-22.md), [SIM-22](SIM-22.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Relier le changement de relation à l’observation, au fait déclencheur et à son ordre de traitement. Conserver l’identité de la cause au diagnostic.
2. **Essai de référence.** Faire précéder puis suivre une conversation par un événement de faction au même instant simulé. Rejouer chaque ordre à graine fixe.
3. **Contre-épreuve.** Une réaction sans fait accessible ou un ordre dépendant de l’affichage invalide la démonstration.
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

**Résultat utilisé ensuite par** · [REC-31](REC-31.md).
