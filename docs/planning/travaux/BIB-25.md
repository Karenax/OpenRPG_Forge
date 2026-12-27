# BIB-25 · Distinguer une nouvelle variante de la révision du même objet

Niveau 4 · BIB.2 Recherche et révisions · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une variante a sa propre identité et la révision conserve le lien historique.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-24](BIB-24.md) — Une scène ancienne garde sa géométrie après mise à jour et la nouvelle version reste sélectionnable.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [apps/forge_studio/src/asset_import_protocol.rs](../../../apps/forge_studio/src/asset_import_protocol.rs)
- [apps/forge_studio/src/asset_import_native.rs](../../../apps/forge_studio/src/asset_import_native.rs)
- [crates/forge_project/src/zone_authoring/source_objects.rs](../../../crates/forge_project/src/zone_authoring/source_objects.rs)
- [docs/ADR/ADR-0067-consolidated-owner-model-revisions.md](../../../docs/ADR/ADR-0067-consolidated-owner-model-revisions.md)

Pour une réalisation ultérieure confiée à l’agent, réserver `apps/forge_studio/src/asset_import_protocol.rs`, `apps/forge_studio/tests/asset_import_variant.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Distinguer dans la commande le remplacement de révision et la création d’une identité dérivée. Relier la variante à sa source et conserver ses usages propres.
2. **Essai de référence.** Réviser A puis en dériver B. Comparer propriétaires, chaînes de révisions et références des scènes déjà enregistrées.
3. **Contre-épreuve.** Refuser un nom identique ambigu et vérifier que l’annulation de la variante laisse la révision de A intacte.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Travailler sur les données autorisées, sans créer de carte ou de projet de test pour le placement. Préserver la scène existante et ses retouches. Seul le pilote du projet publie. Toute modification de fiche ou publication impose dans la même opération le contrôle de l’index du catalogue actif entier, même si la fiche BIB-32 suit BIB-31 dans le plan. Conserver les données de provenance, licences, révisions et reprise selon la politique du Vault.

## Vérification de chaque essai

Contrôle de proximité dans [apps/forge_studio/tests/asset_import_variant.rs](../../../apps/forge_studio/tests/asset_import_variant.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_studio --test asset_import_variant
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Conserver uniquement le bilan utile et les références fonctionnelles selon la politique du Vault. Ne pas accumuler les traces détaillées des créations closes. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [BIB-31](BIB-31.md).
