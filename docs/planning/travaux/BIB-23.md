# BIB-23 · Vérifier la recherche sémantique sur un jeu de requêtes métier

Niveau 4 · BIB.2 Recherche et révisions · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Les résultats indiquent les variantes pertinentes et expliquent une absence de résultat.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-22](BIB-22.md) — Une recherche par usage distingue une arche franchissable d’un décor plein.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [apps/forge_studio/src/asset_library_native/semantic.rs](../../../apps/forge_studio/src/asset_library_native/semantic.rs)
- [apps/forge_studio/src/asset_library_native.rs](../../../apps/forge_studio/src/asset_library_native.rs)
- [apps/forge_studio/src/assistant_assets_native.rs](../../../apps/forge_studio/src/assistant_assets_native.rs)

Sources du produit en lecture seule. Décrire le lot, les entrées, les sorties et les écarts par objet. Réserver les opérations de données au périmètre explicitement confié. Aucune écriture directe du Vault, suppression ou publication implicite.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Constituer des requêtes métier avec résultats attendus, synonymes, termes ambigus et contre-exemples. Comparer le classement lexical et hybride à révision identique.
2. **Essai de référence.** Mesurer présence et rang des réponses pertinentes dans les cinq premiers résultats depuis le Studio et le client MCP.
3. **Contre-épreuve.** Tester une demande sans réponse et une indisponibilité de l’index. Afficher la portée réelle de la recherche.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Contrôler SemanticSearch::prepare et la recherche scores. Relever le rang des réponses, la révision du catalogue et le mode de couverture réellement obtenu.

Travailler sur les données autorisées, sans créer de carte ou de projet de test pour le placement. Préserver la scène existante et ses retouches. Seul le pilote du projet publie. Toute modification de fiche ou publication impose dans la même opération le contrôle de l’index du catalogue actif entier, même si la fiche BIB-32 suit BIB-31 dans le plan. Conserver les données de provenance, licences, révisions et reprise selon la politique du Vault.

## Vérification de chaque essai

Contrôle de proximité dans [apps/forge_studio/src/asset_library_native/semantic.rs](../../../apps/forge_studio/src/asset_library_native/semantic.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_studio --lib asset_library_native::semantic::
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Conserver uniquement le bilan utile et les références fonctionnelles selon la politique du Vault. Ne pas accumuler les traces détaillées des créations closes. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [IA-36](IA-36.md).
