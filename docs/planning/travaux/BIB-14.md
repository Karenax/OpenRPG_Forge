# BIB-14 · Comparer textures, matériaux, transparence et détails selon la distance

Niveau 4 · BIB.1 Recréation des modèles · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une vue rapprochée et un trajet lointain révèlent les variantes manquantes.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-13](BIB-13.md) — La pose au sol et les pièces mobiles correspondent aux dimensions attendues.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [crates/forge_assets/src/source_material_parameters.rs](../../../crates/forge_assets/src/source_material_parameters.rs)
- [crates/forge_engine/src/material_composition.rs](../../../crates/forge_engine/src/material_composition.rs)
- [crates/forge_engine/src/distance_lod.rs](../../../crates/forge_engine/src/distance_lod.rs)

Sources du produit en lecture seule. Décrire le lot, les entrées, les sorties et les écarts par objet. Réserver les opérations de données au périmètre explicitement confié. Aucune écriture directe du Vault, suppression ou publication implicite.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Rapprocher chaque primitive de ses textures, espaces colorimétriques, transparence, faces et niveau de détail. Identifier les substitutions de matériau.
2. **Essai de référence.** Inspecter sur fond clair et sombre, en lumière rasante puis en mouvement sur les seuils de détail. Comparer silhouettes et textures.
3. **Contre-épreuve.** Retirer une texture sur copie et vérifier que le défaut ne passe pas pour un niveau simplifié valide.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Travailler sur les données autorisées, sans créer de carte ou de projet de test pour le placement. Préserver la scène existante et ses retouches. Seul le pilote du projet publie. Toute modification de fiche ou publication impose dans la même opération le contrôle de l’index du catalogue actif entier, même si la fiche BIB-32 suit BIB-31 dans le plan. Conserver les données de provenance, licences, révisions et reprise selon la politique du Vault.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_assets/tests/media_glb_usage.rs](../../../crates/forge_assets/tests/media_glb_usage.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_assets --test media_glb_usage
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Conserver uniquement le bilan utile et les références fonctionnelles selon la politique du Vault. Ne pas accumuler les traces détaillées des créations closes. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [BIB-15](BIB-15.md).
