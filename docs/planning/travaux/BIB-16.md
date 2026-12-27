# BIB-16 · Réessayer les familles en échec avant de poursuivre le lot suivant

Niveau 4 · BIB.1 Recréation des modèles · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Le registre isole collision, rendu, placement ou dépendance en cause et rapporte les objets réellement jouables.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-15](BIB-15.md) — Poser, rouvrir et jouer dans l’export confirme les contacts sans altérer la scène initiale.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [apps/forge_studio/src/asset_import_native.rs](../../../apps/forge_studio/src/asset_import_native.rs)
- [crates/forge_assets/src/glb_preflight.rs](../../../crates/forge_assets/src/glb_preflight.rs)
- [crates/forge_engine/src/physics/manual_readiness.rs](../../../crates/forge_engine/src/physics/manual_readiness.rs)

Sources du produit en lecture seule. Décrire le lot, les entrées, les sorties et les écarts par objet. Réserver les opérations de données au périmètre explicitement confié. Aucune écriture directe du Vault, suppression ou publication implicite.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Classer chaque échec par première cause reproductible. Établir la correction minimale commune à la famille et sa liste de consommateurs.
2. **Essai de référence.** Rejouer le cas initial, un objet voisin et un témoin auparavant validé sur le même profil. Comparer le nombre d’objets utilisables.
3. **Contre-épreuve.** Une seule variante encore en défaut interdit de déclarer la famille intégralement vérifiée.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Travailler sur les données autorisées, sans créer de carte ou de projet de test pour le placement. Préserver la scène existante et ses retouches. Seul le pilote du projet publie. Toute modification de fiche ou publication impose dans la même opération le contrôle de l’index du catalogue actif entier, même si la fiche BIB-32 suit BIB-31 dans le plan. Conserver les données de provenance, licences, révisions et reprise selon la politique du Vault.

## Vérification de chaque essai

Contrôle de proximité dans [apps/forge_studio/tests/asset_import_export.rs](../../../apps/forge_studio/tests/asset_import_export.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_studio --test asset_import_export
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Conserver uniquement le bilan utile et les références fonctionnelles selon la politique du Vault. Ne pas accumuler les traces détaillées des créations closes. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [BIB-31](BIB-31.md).
