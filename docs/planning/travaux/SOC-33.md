# SOC-33 · Regrouper les chemins redondants après comparaison des usages

Niveau 4 · SOC.3 Dépendances et retraits · [Index](../TRAVAUX_FORGE.md#soc) · [Action](../ACTIONS_FORGE.md#soc) · [Stratégie](../STRATEGIE_FORGE.md#soc)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Remplacement autorisé sous condition. Vérifier les usages, l’absence de régression et la restauration avant tout retrait.

**Résultat à obtenir** — L’ancien et le nouveau parcours donnent le même résultat et le retour arrière est démontré.

## Contexte et prérequis

Le projet sépare documents, commandes et rendu. Une passerelle de compatibilité a fait l’objet d’essais partiels. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [SOC-32](SOC-32.md) — Les outils et le jeu se lancent sans fichiers externes implicites ni ressources exclues.
- [SOC-14](SOC-14.md) — Les valeurs prises en charge survivent et une perte potentielle est annoncée avant écriture.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_project/src/authoring/host.rs](../../../crates/forge_project/src/authoring/host.rs)
- [crates/forge_project/src/workspace/session.rs](../../../crates/forge_project/src/workspace/session.rs)
- [tools/forge_delivery/src/launch.rs](../../../tools/forge_delivery/src/launch.rs)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Comparer commandes, garanties et consommateurs des chemins réputés redondants. Proposer le chemin à conserver et la marche arrière par consommateur.
2. **Essai de référence.** Après arbitrage, rejouer projet ancien, projet neuf, erreur et reprise avec chaque chemin sur les mêmes données.
3. **Contre-épreuve.** Toute différence de validation, d’historique ou de restauration interdit le retrait commun.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver les formats indépendants du moteur et les commandes typées. Vérifier explicitement les consommateurs natifs, web et outils touchés. Une décision structurante nécessite une revue et un ADR avant mise en œuvre.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/workspace_host.rs](../../../crates/forge_project/tests/workspace_host.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test workspace_host
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Architecture, formats et extensions.
