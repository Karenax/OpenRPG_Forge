# SOC-12 · Vérifier validation, aperçu, révision, inverse et audit des commandes communes

Niveau 4 · SOC.1 Documents et commandes · [Index](../TRAVAUX_FORGE.md#soc) · [Action](../ACTIONS_FORGE.md#soc) · [Stratégie](../STRATEGIE_FORGE.md#soc)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une commande rejouée ou périmée ne produit pas de seconde modification.

## Contexte et prérequis

Le projet sépare documents, commandes et rendu. Une passerelle de compatibilité a fait l’objet d’essais partiels. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [SOC-11](SOC-11.md) — Chaque format annonce son lecteur et une version inconnue est refusée avant modification.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_project/src/zone_authoring/session.rs](../../../crates/forge_project/src/zone_authoring/session.rs)
- [crates/forge_project/src/authoring/history.rs](../../../crates/forge_project/src/authoring/history.rs)
- [crates/forge_project/src/audit.rs](../../../crates/forge_project/src/audit.rs)

Lecture seule sur les sources. Fournir l’inventaire ou les mesures, le premier écart reproductible et la correction proposée avec son périmètre. Utiliser uniquement des données d’essai autorisées.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Rapprocher ZoneRequest, ZoneReceipt, inverse et révision. Contrôler que les interfaces délèguent la mutation à la même validation avec un audit attribuable.
2. **Essai de référence.** Simuler, appliquer, annuler puis rétablir une commande. Comparer les révisions et vérifier qu’un seul reçu correspond à chaque engagement.
3. **Contre-épreuve.** Renvoyer le même identifiant puis une base périmée. Aucun deuxième effet silencieux.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver les formats indépendants du moteur et les commandes typées. Vérifier explicitement les consommateurs natifs, web et outils touchés. Une décision structurante nécessite une revue et un ADR avant mise en œuvre.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/zone_session.rs](../../../crates/forge_project/tests/zone_session.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test zone_session
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [IA-22](IA-22.md), [SOC-13](SOC-13.md).
