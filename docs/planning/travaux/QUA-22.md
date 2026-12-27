# QUA-22 · Revoir les correctifs et les risques acceptés sur la version concernée

Niveau 4 · QUA.2 Protection et erreurs · [Index](../TRAVAUX_FORGE.md#qua) · [Action](../ACTIONS_FORGE.md#qua) · [Stratégie](../STRATEGIE_FORGE.md#qua)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Chaque réserve conserve sa date, sa portée et son motif de réexamen.

## Contexte et prérequis

Des essais locaux couvrent plusieurs parcours complets. Les résultats restent attachés à leur version, leur scène et leur environnement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [QUA-21](QUA-21.md) — Les refus n’altèrent ni partie ni projet et les diagnostics masquent les secrets.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/HANDOFF.md](../../../docs/HANDOFF.md).

## Périmètre technique

- [tools/forge_delivery/src/manifest.rs](../../../tools/forge_delivery/src/manifest.rs)
- [tools/forge_delivery/src/cooperative_status/authority.rs](../../../tools/forge_delivery/src/cooperative_status/authority.rs)
- [crates/forge_project/src/workspace/file_session.rs](../../../crates/forge_project/src/workspace/file_session.rs)

Lecture seule sur les sources. Fournir l’inventaire ou les mesures, le premier écart reproductible et la correction proposée avec son périmètre. Utiliser uniquement des données d’essai autorisées.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Rapprocher chaque correctif du suivi du 2 décembre de sa portée, de son test de non-régression et de la version examinée. Séparer risques acceptés et corrections prouvées.
2. **Essai de référence.** Sur données synthétiques, rejouer les contrôles défensifs ciblés et comparer les décisions d’accès et de restauration attendues aux observations.
3. **Contre-épreuve.** Ne reclasser ni H1 ni H2 comme corrigé sans preuve nouvelle. Identifier tout changement de contexte nécessitant une décision.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Consulter le rapport interne suivi-corrections-securite-20261202.md. Mentionner la portée du risque et son responsable sans copier de données sensibles dans les livrables publics.

Séparer résultat constaté, jugement humain et décision du propriétaire. Relever les preuves manquantes et l’environnement exact de reproduction. Aucun échec ne disparaît par changement de filtre ou de seuil après mesure.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/delivery.rs](../../../tools/forge_delivery/tests/delivery.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test delivery
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [QUA-23](QUA-23.md).
