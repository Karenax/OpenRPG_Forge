# BIB-24 · Épingler la révision utilisée par une scène

Niveau 4 · BIB.2 Recherche et révisions · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une scène ancienne garde sa géométrie après mise à jour et la nouvelle version reste sélectionnable.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-21](BIB-21.md) — Un droit inconnu bloque la diffusion et la source reste identifiable.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [crates/forge_project/src/zone_authoring/source_objects.rs](../../../crates/forge_project/src/zone_authoring/source_objects.rs)
- [crates/forge_project/src/workspace/source_blobs.rs](../../../crates/forge_project/src/workspace/source_blobs.rs)
- [apps/forge_studio/src/asset_library_model_wire.rs](../../../apps/forge_studio/src/asset_library_model_wire.rs)
- [docs/ADR/ADR-0067-consolidated-owner-model-revisions.md](../../../docs/ADR/ADR-0067-consolidated-owner-model-revisions.md)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_project/src/zone_authoring/source_objects.rs`, `crates/forge_project/tests/source_object_transitions.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Résoudre la version par propriétaire, identité et révision sauvegardée. Rendre la mise à niveau explicite en présentant les différences de dépendances.
2. **Essai de référence.** Ouvrir une scène en A après création de B. Modifier seulement une seconde scène vers B puis comparer les deux exports.
3. **Contre-épreuve.** En absence de A, signaler la dépendance indisponible au lieu de choisir silencieusement B.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Travailler sur les données autorisées, sans créer de carte ou de projet de test pour le placement. Préserver la scène existante et ses retouches. Seul le pilote du projet publie. Toute modification de fiche ou publication impose dans la même opération le contrôle de l’index du catalogue actif entier, même si la fiche BIB-32 suit BIB-31 dans le plan. Conserver les données de provenance, licences, révisions et reprise selon la politique du Vault.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/source_object_transitions.rs](../../../crates/forge_project/tests/source_object_transitions.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test source_object_transitions
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Conserver uniquement le bilan utile et les références fonctionnelles selon la politique du Vault. Ne pas accumuler les traces détaillées des créations closes. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [BIB-25](BIB-25.md).
