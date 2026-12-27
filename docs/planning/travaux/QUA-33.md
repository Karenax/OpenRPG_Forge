# QUA-33 · Vérifier la restauration d’un kit et de ses données de référence

Niveau 4 · QUA.3 Mesures et reproductibilité · [Index](../TRAVAUX_FORGE.md#qua) · [Action](../ACTIONS_FORGE.md#qua) · [Stratégie](../STRATEGIE_FORGE.md#qua)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Le kit restauré reproduit un parcours positif et un refus sur les mêmes entrées.

## Contexte et prérequis

Des essais locaux couvrent plusieurs parcours complets. Les résultats restent attachés à leur version, leur scène et leur environnement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [QUA-32](QUA-32.md) — Chaque écart indique dispersion, fréquence, conditions, limite et résultat du nouvel essai.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/HANDOFF.md](../../../docs/HANDOFF.md).

## Périmètre technique

- [tools/forge_delivery/src/archive.rs](../../../tools/forge_delivery/src/archive.rs)
- [tools/forge_delivery/src/install.rs](../../../tools/forge_delivery/src/install.rs)
- [tools/forge_delivery/src/launch.rs](../../../tools/forge_delivery/src/launch.rs)

Lecture seule sur les sources. Fournir l’inventaire ou les mesures, le premier écart reproductible et la correction proposée avec son périmètre. Utiliser uniquement des données d’essai autorisées.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Inventorier le kit, ses empreintes, ses dépendances et la version de lecture. Restaurer uniquement dans une destination neuve autorisée.
2. **Essai de référence.** Comparer chaque fichier restauré, démarrer le jeu hors ligne et rejouer le scénario réussi puis le refus prévu du même kit.
3. **Contre-épreuve.** Une archive manquante ou une empreinte divergente doit empêcher l’usage de la copie comme preuve.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Séparer résultat constaté, jugement humain et décision du propriétaire. Relever les preuves manquantes et l’environnement exact de reproduction. Aucun échec ne disparaît par changement de filtre ou de seuil après mesure.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/standalone_install.rs](../../../tools/forge_delivery/tests/standalone_install.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test standalone_install
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [QUA-34](QUA-34.md).
