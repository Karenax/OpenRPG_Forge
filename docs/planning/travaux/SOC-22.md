# SOC-22 · Isoler les importeurs historiques du fonctionnement normal

Niveau 4 · SOC.2 Extensions et passerelles · [Index](../TRAVAUX_FORGE.md#soc) · [Action](../ACTIONS_FORGE.md#soc) · [Stratégie](../STRATEGIE_FORGE.md#soc)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Un projet neuf démarre sans les anciens outils et les éléments incompatibles sont listés.

## Contexte et prérequis

Le projet sépare documents, commandes et rendu. Une passerelle de compatibilité a fait l’objet d’essais partiels. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [SOC-21](SOC-21.md) — Une demande non déclarée est refusée sans accès arbitraire au système.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_aurora_bridge/src/import.rs](../../../crates/forge_aurora_bridge/src/import.rs)
- [apps/forge_studio/src/aurora_import.rs](../../../apps/forge_studio/src/aurora_import.rs)
- [tools/forge_delivery/src/legacy_reference.rs](../../../tools/forge_delivery/src/legacy_reference.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_aurora_bridge/src/import.rs`, `crates/forge_aurora_runtime/tests/m2_projection.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Relever les dépendances des importeurs et séparer lecture de format historique, projection neutre et exécution courante. Lister les pertes de comportement.
2. **Essai de référence.** Créer un projet neuf sans sources historiques puis importer un exemple autorisé dans un autre projet. Réouvrir le premier sans l’importeur actif.
3. **Contre-épreuve.** Une ressource non prise en charge reste signalée et ne déclenche pas l’installation d’un ancien moteur.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver les formats indépendants du moteur et les commandes typées. Vérifier explicitement les consommateurs natifs, web et outils touchés. Une décision structurante nécessite une revue et un ADR avant mise en œuvre.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_aurora_runtime/tests/m2_projection.rs](../../../crates/forge_aurora_runtime/tests/m2_projection.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_aurora_runtime --test m2_projection
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [SOC-23](SOC-23.md).
