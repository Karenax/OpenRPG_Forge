# REC-13 · Reporter un choix vers une autre zone et une quête ultérieure

Niveau 4 · REC.1 Conséquences des choix · [Index](../TRAVAUX_FORGE.md#rec) · [Action](../ACTIONS_FORGE.md#rec) · [Stratégie](../STRATEGIE_FORGE.md#rec)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Journal, décor et dialogue racontent la même issue après sauvegarde et reprise.

## Contexte et prérequis

Des dialogues conditionnels, un journal et plusieurs voies vers une même récompense ont été joués localement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [REC-12](REC-12.md) — Un refus volontaire reste jouable tandis qu’une impasse involontaire est localisée.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/narrative_runtime.rs](../../../crates/forge_gameplay/src/narrative_runtime.rs)
- [crates/forge_gameplay/src/save.rs](../../../crates/forge_gameplay/src/save.rs)
- [crates/forge_project/src/zone_authoring/gameplay.rs](../../../crates/forge_project/src/zone_authoring/gameplay.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_gameplay/src/narrative_runtime.rs`, `crates/forge_gameplay/tests/narrative_contract.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [REC-11](REC-11.md), [REC-12](REC-12.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Définir le propriétaire du fait persistant et la condition relue par la quête suivante. Synchroniser journal et changement de décor depuis le même résultat.
2. **Essai de référence.** Jouer acceptation et refus en zone A puis charger B après sauvegarde. Comparer réponse, porte et journal après retour en A.
3. **Contre-épreuve.** Recharger plusieurs fois B ne doit pas consommer une seconde fois la récompense.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Documenter les faits avant et après chaque choix, la portée des variables et l’ordre des événements. Confronter la réponse, le journal et le décor. Aucun texte généré ne peut modifier directement les faits durables.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/narrative_contract.rs](../../../crates/forge_gameplay/tests/narrative_contract.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test narrative_contract
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [IA-37](IA-37.md).
