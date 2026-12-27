# RPG-11 · Rendre éditables caractéristiques, origine, progression et plafonds

Niveau 4 · RPG.1 Règles des personnages · [Index](../TRAVAUX_FORGE.md#rpg) · [Action](../ACTIONS_FORGE.md#rpg) · [Stratégie](../STRATEGIE_FORGE.md#rpg)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Deux profils progressent selon des règles distinctes après rechargement.

## Contexte et prérequis

Des profils distincts ont été exercés avec acteurs, inventaire, capacités, effets, rencontres et récompenses. En essai de prise concurrente, un seul inventaire a changé. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

Aucun prédécesseur formel. Les données, accès et décisions indiqués dans la fiche restent nécessaires.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE5_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE5_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_gameplay/src/rules.rs](../../../crates/forge_gameplay/src/rules.rs)
- [crates/forge_gameplay/src/document.rs](../../../crates/forge_gameplay/src/document.rs)
- [apps/forge_studio/src/quest_settings.rs](../../../apps/forge_studio/src/quest_settings.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_gameplay/src/rules.rs`, `crates/forge_gameplay/tests/creator_contract.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Relier les caractéristiques et plafonds au profil de règles du module et rendre leurs contraintes éditables. Distinguer valeurs initiales et progression acquise.
2. **Essai de référence.** Comparer deux profils aux seuils différents avant et après franchissement d’un niveau puis reprise.
3. **Contre-épreuve.** Une progression dépassant la borne doit suivre la règle explicite du profil, sans valeur négative ou perte silencieuse.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

RulesProfile porte notamment portée, coût, endurance maximale et bornes d’événements. Rechercher séparément les données de progression et d’origine. Signaler les champs manquants avant tout changement de schéma.

Les valeurs et conditions viennent du module. Relever les états par acteur et par événement, les coûts avant et après, les refus et la reprise. La règle doit être disponible dans le moteur commun et réglable dans le Studio.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/creator_contract.rs](../../../crates/forge_gameplay/tests/creator_contract.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test creator_contract
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [RPG-12](RPG-12.md), [RPG-21](RPG-21.md).
