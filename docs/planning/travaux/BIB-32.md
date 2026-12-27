# BIB-32 · Reconstruire et contrôler l’index de tout le catalogue actif à chaque publication

Niveau 4 · BIB.3 Publication et conservation · [Index](../TRAVAUX_FORGE.md#bib) · [Action](../ACTIONS_FORGE.md#bib) · [Stratégie](../STRATEGIE_FORGE.md#bib)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Aucune fiche active ne manque et aucune fiche retirée ne revient dans les résultats.

## Contexte et prérequis

La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-31](BIB-31.md) — Une interruption laisse la précédente version utilisable et la reprise évite les doublons.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/ASSET_STORAGE_POLICY.md](../../../docs/ASSET_STORAGE_POLICY.md).

## Périmètre technique

- [apps/forge_studio/src/asset_library_native/semantic.rs](../../../apps/forge_studio/src/asset_library_native/semantic.rs)
- [apps/forge_studio/src/asset_library_native.rs](../../../apps/forge_studio/src/asset_library_native.rs)
- [apps/forge_studio/examples/library_probe.rs](../../../apps/forge_studio/examples/library_probe.rs)

Sources du produit en lecture seule. Décrire le lot, les entrées, les sorties et les écarts par objet. Réserver les opérations de données au périmètre explicitement confié. Aucune écriture directe du Vault, suppression ou publication implicite.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Comparer l’ensemble des identités actives au cache partagé Studio et MCP. Réutiliser les vecteurs identiques et recalculer les descripteurs manquants de la révision complète.
2. **Essai de référence.** Après publication autorisée, actualiser la bibliothèque avec Kiara. Vérifier la révision et la couverture hybride, puis chercher un ajout, une modification et un retrait.
3. **Contre-épreuve.** Interrompre l’indexation sur banc et reprendre. Une réponse partielle ou portant une ancienne révision ne solde pas la publication.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Examiner SemanticSearch::prepare, index et read_cache. L’index avec EmbeddingGemma 2 doit annoncer coverage = hybrid sur la révision publiée. Utiliser le dossier auteur réel et le parcours library_probe documenté si le Studio est fermé. Un cache partiellement écrit doit pouvoir reprendre.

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

**Résultat utilisé ensuite par** · [BIB-33](BIB-33.md), [BIB-34](BIB-34.md).
