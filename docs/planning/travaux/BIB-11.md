# BIB-11 · Rapprocher les 26 632 tâches des objets, variantes et niveaux de détail

Niveau 4 · BIB.1 Recréation des modèles · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Chaque correspondance historique, doublon et version manquante est identifiable sans double compte.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

Aucun prédécesseur formel. Les données, accès et décisions indiqués dans la fiche restent nécessaires.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [crates/forge_assets/src/imported_catalog.rs](../../../crates/forge_assets/src/imported_catalog.rs)
- [apps/forge_studio/src/asset_library_native.rs](../../../apps/forge_studio/src/asset_library_native.rs)
- [crates/forge_assets/src/asset_browser.rs](../../../crates/forge_assets/src/asset_browser.rs)

Sources du produit en lecture seule. Décrire le lot, les entrées, les sorties et les écarts par objet. Réserver les opérations de données au périmètre explicitement confié. Aucune écriture directe du Vault, suppression ou publication implicite.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Lire le registre daté et rapprocher chaque ligne par source, propriétaire, variante, niveau de détail et révision. Ventiler les alias historiques sans compter deux objets.
2. **Essai de référence.** Recomposer le total de 26 632 tâches et les 4 639 objets du relevé de référence. Isoler les écarts du relevé actuel par catégorie.
3. **Contre-épreuve.** Injecter sur extrait un alias et un doublon exact. Aucune progression artificielle du nombre d’objets.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Le relevé historique se répartit entre 16 498 réalisées, 9 334 restantes et 800 à examiner. Côté objets, distinguer 2 152 complets pour les maillages, 1 132 partiels, 1 121 sans création confirmée et 234 sans maillage à recréer. Dater tout écart avant correction.

Travailler sur les données autorisées, sans créer de carte ou de projet de test pour le placement. Préserver la scène existante et ses retouches. Seul le pilote du projet publie. Toute modification de fiche ou publication impose dans la même opération le contrôle de l’index du catalogue actif entier, même si la fiche BIB-32 suit BIB-31 dans le plan. Conserver les données de provenance, licences, révisions et reprise selon la politique du Vault.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_assets/tests/governed_import.rs](../../../crates/forge_assets/tests/governed_import.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_assets --test governed_import
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Conserver uniquement le bilan utile et les références fonctionnelles selon la politique du Vault. Ne pas accumuler les traces détaillées des créations closes. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [BIB-12](BIB-12.md), [BIB-21](BIB-21.md).
