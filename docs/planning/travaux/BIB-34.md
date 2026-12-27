# BIB-34 · Mutualiser les fichiers identiques après essai de restauration

Niveau 4 · BIB.3 Publication et conservation · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Remplacement autorisé sous condition. Vérifier les usages, l’absence de régression et la restauration avant tout retrait.

**Résultat à obtenir** — Les références historiques, sources utiles et retouches restent lisibles et le volume résiduel est mesuré.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-32](BIB-32.md) — Aucune fiche active ne manque et aucune fiche retirée ne revient dans les résultats.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [crates/forge_project/src/workspace/source_blobs.rs](../../../crates/forge_project/src/workspace/source_blobs.rs)
- [tools/forge_delivery/src/vault_storage.rs](../../../tools/forge_delivery/src/vault_storage.rs)
- [apps/forge_studio/src/asset_library_native.rs](../../../apps/forge_studio/src/asset_library_native.rs)
- [docs/ADR/ADR-0067-consolidated-owner-model-revisions.md](../../../docs/ADR/ADR-0067-consolidated-owner-model-revisions.md)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Inventorier propriétaires, empreintes réelles, références actives et historiques avant de proposer un partage de contenu. Soumettre le plan de retour et les gains mesurables.
2. **Essai de référence.** Restaurer sur copie les révisions d’origine, ouvrir deux scènes puis comparer dépendances, licences, retouches et volume physique après mutualisation simulée.
3. **Contre-épreuve.** Une empreinte discordante, un propriétaire absent ou une restauration impossible exclut le fichier du retrait.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Travailler sur les données autorisées, sans créer de carte ou de projet de test pour le placement. Préserver la scène existante et ses retouches. Seul le pilote du projet publie. Toute modification de fiche ou publication impose dans la même opération le contrôle de l’index du catalogue actif entier, même si la fiche BIB-32 suit BIB-31 dans le plan. Conserver les données de provenance, licences, révisions et reprise selon la politique du Vault.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/source_blobs.rs](../../../crates/forge_project/tests/source_blobs.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test source_blobs
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Conserver uniquement le bilan utile et les références fonctionnelles selon la politique du Vault. Ne pas accumuler les traces détaillées des créations closes. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Création des assets et bibliothèque.
