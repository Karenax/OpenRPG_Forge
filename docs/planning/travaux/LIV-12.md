# LIV-12 · Résoudre dépendances, identité, profils et notices depuis le projet

Niveau 4 · LIV.1 Deux résultats d’export · [Index](../TRAVAUX_FORGE.md#liv) · [Action](../ACTIONS_FORGE.md#liv) · [Stratégie](../STRATEGIE_FORGE.md#liv)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Le module se réimporte et le lanceur du jeu installé démarre hors ligne sans environnement de création.

## Contexte et prérequis

Le Grand Plateau a été exporté, installé, repris et désinstallé sur le poste de développement. Un autre candidat a été testé sur Windows propre. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [LIV-11](LIV-11.md) — L’auteur retrouve format, contenu et destination avant de créer chaque résultat.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE7_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE7_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_project/src/workspace/export.rs](../../../crates/forge_project/src/workspace/export.rs)
- [tools/forge_delivery/src/game_builder.rs](../../../tools/forge_delivery/src/game_builder.rs)
- [tools/forge_delivery/src/manifest.rs](../../../tools/forge_delivery/src/manifest.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_project/src/workspace/export.rs`, `tools/forge_delivery/tests/game_builder.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [MON-24](MON-24.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Construire la fermeture des dépendances du projet. Relier identité, profils, contenus, notices et empreintes au manifeste du jeu et du lanceur.
2. **Essai de référence.** Créer deux jeux de noms et ressources différents. Réimporter leur module et démarrer chaque installation hors ligne sans checkout.
3. **Contre-épreuve.** Une notice ou dépendance requise absente bloque la production du paquet concerné sans emprunt implicite à Aube.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Distinguer paquet, installation active, lanceur, données personnelles et version du module. Relever les empreintes et tester en profil isolé. Aucune diffusion publique, modification d’une installation utilisateur ou suppression réelle de données.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/game_builder.rs](../../../tools/forge_delivery/tests/game_builder.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test game_builder
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [STU-34](STU-34.md).
