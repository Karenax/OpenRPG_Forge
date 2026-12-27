# SOC-21 · Déclarer capacités, dépendances et limites de chaque extension

Niveau 4 · SOC.2 Extensions et passerelles · [Index](../TRAVAUX_FORGE.md#soc) · [Action](../ACTIONS_FORGE.md#soc) · [Stratégie](../STRATEGIE_FORGE.md#soc)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une demande non déclarée est refusée sans accès arbitraire au système.

## Contexte et prérequis

Le projet sépare documents, commandes et rendu. Une passerelle de compatibilité a fait l’objet d’essais partiels. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [SOC-11](SOC-11.md) — Chaque format annonce son lecteur et une version inconnue est refusée avant modification.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [tools/forge_delivery/src/orpmod.rs](../../../tools/forge_delivery/src/orpmod.rs)
- [crates/forge_project/src/module_package.rs](../../../crates/forge_project/src/module_package.rs)
- [crates/forge_gameplay/src/script_validation.rs](../../../crates/forge_gameplay/src/script_validation.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `tools/forge_delivery/src/orpmod.rs`, `tools/forge_delivery/tests/orpmod.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [LIV-32](LIV-32.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Rattacher au format de module les capacités déclarées et limites des scripts. Vérifier les demandes au chargement puis à l’exécution sans autoriser de code natif externe.
2. **Essai de référence.** Importer un module minimal puis une extension déclarative autorisée. Comparer les commandes réellement accessibles aux capacités annoncées.
3. **Contre-épreuve.** Une opération inconnue ou non déclarée est refusée avant de modifier le projet.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver les formats indépendants du moteur et les commandes typées. Vérifier explicitement les consommateurs natifs, web et outils touchés. Une décision structurante nécessite une revue et un ADR avant mise en œuvre.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/orpmod.rs](../../../tools/forge_delivery/tests/orpmod.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test orpmod
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [LIV-32](LIV-32.md), [SOC-22](SOC-22.md).
