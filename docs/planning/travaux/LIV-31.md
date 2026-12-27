# LIV-31 · Distinguer usage privé, partage autorisé et contenu exclu

Niveau 4 · LIV.3 Droits de distribution · [Index](../TRAVAUX_FORGE.md#liv) · [Action](../ACTIONS_FORGE.md#liv) · [Stratégie](../STRATEGIE_FORGE.md#liv)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Une dépendance sans autorisation interrompt la diffusion et désigne sa source.

## Contexte et prérequis

Le Grand Plateau a été exporté, installé, repris et désinstallé sur le poste de développement. Un autre candidat a été testé sur Windows propre. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [BIB-21](BIB-21.md) — Un droit inconnu bloque la diffusion et la source reste identifiable.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE7_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE7_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [tools/forge_delivery/src/manifest.rs](../../../tools/forge_delivery/src/manifest.rs)
- [tools/forge_delivery/src/archive.rs](../../../tools/forge_delivery/src/archive.rs)
- [crates/forge_assets/src/governed_import.rs](../../../crates/forge_assets/src/governed_import.rs)

Lecture seule sur les sources. Fournir l’inventaire ou les mesures, le premier écart reproductible et la correction proposée avec son périmètre. Utiliser uniquement des données d’essai autorisées.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Propager les restrictions de chaque dépendance au paquet final. Distinguer ressources privées, redistribuables avec notice et éléments non autorisés.
2. **Essai de référence.** Comparer une exportation privée et une destinée au partage sur le même projet. Rapprocher fichiers présents, droits et notices.
3. **Contre-épreuve.** Une dépendance indirecte sans droit clair doit arrêter la diffusion et désigner son origine.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Distinguer paquet, installation active, lanceur, données personnelles et version du module. Relever les empreintes et tester en profil isolé. Aucune diffusion publique, modification d’une installation utilisateur ou suppression réelle de données.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/delivery.rs](../../../tools/forge_delivery/tests/delivery.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test delivery
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [LIV-32](LIV-32.md).
