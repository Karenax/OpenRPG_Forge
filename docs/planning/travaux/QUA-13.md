# QUA-13 · Revoir les réserves avec le propriétaire avant tout changement de jalon

Niveau 4 · Coopération privée · N01–N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#qua)

**Résultat à obtenir** — Toute limite est corrigée et rejouée, reportée par décision ou laissée ouverte.

## Entrées à obtenir avant exécution

- [QUA-12](QUA-12.md) · Chaque exigence identifie résultat, version, plateforme, écart et preuve consultable.

Demander le manifeste des entrées suivies, modifiées et non suivies, les versions et empreintes des paquets, la plateforme, les profils et les limites matérielles. Pour la première préparation, établir les éléments absents et les signaler.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [docs/planning/GATE8_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE8_IMPLEMENTATION_PLAN.md)
- [docs/evidence/gate8/GATE8_PROGRESS_20261118.md](../../../docs/evidence/gate8/GATE8_PROGRESS_20261118.md)
- [docs/planning/preparation-parallele-20260926/GATES6_8_CONTRATS_ET_PREUVES.md](../../../docs/planning/preparation-parallele-20260926/GATES6_8_CONTRATS_ET_PREUVES.md)
- [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md)
- [tools/forge_delivery/src/cooperative_status/authority.rs](../../../tools/forge_delivery/src/cooperative_status/authority.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Préparer uniquement un dossier de décision. Distinguer critères techniques restants, réserves héritées du candidat Windows 063, Linux, décisions de sécurité et perspectives hors périmètre. Reconstituer la chaîne des preuves et corrections sur la même version.
2. **Essai de référence.** Relire chaque refus, chaque reprise et le parcours humain avec le propriétaire. Distinguer correction rejouée, report explicite daté, risque accepté et écart ouvert. Vérifier indépendamment le reçu de fin de campagne.
3. **Contre-épreuve.** Écarter une prétendue clôture sans confirmation du propriétaire, sans preuve Internet ou avec perte durable. Ne pas modifier les reçus historiques ni ouvrir la Gate 9. En attente de décision, laisser la qualification ouverte.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Cas à rapprocher séparément

| Cas | Observation indispensable | Mission témoin |
| --- | --- | --- |
| N01 | Serveur et deux clients installés dans des processus distincts, mêmes présences et interactions | RES-12 |
| N02 | Deux accès Internet indépendants avec admission, départ et retour observés des deux côtés | RES-32 |
| N03 | Perte, désordre et reprise sans duplication, corrections et délai distant mesurés | RES-31 |
| N04 | Objet unique, un seul propriétaire, refus de la seconde prise | RPG-31 |
| N05 | Valeurs de déplacement, portée et coûts contrôlés par le serveur | SIM-32 |
| N06 | Coupure au moment d’une récompense, une seule attribution durable | RPG-33 |
| N07 | Reconnexion avec une vue périmée sans écraser la campagne | SAV-31 |
| N08 | Transfert interrompu, un seul corps et une seule résidence par place | SAV-24 |
| N09 | Refus de version, module et entrée invalide, sans mutation | RES-21 |
| N10 | Arrêt pendant écriture puis reprise du dernier point confirmé | SAV-22 |
| N11 | Limites et permissions appliquées, invité révoqué refusé | RES-23 |

Contrôler aussi les reçus de RES-24 et RES-25 pour l’administration, RES-33 pour les quatre blocs de mesure, RES-34 pour le repli sans modèle et RES-35 pour le jeu à trois. Distinguer preuves locales, réseau simulé et Internet réel.

## Vérification de chaque essai

Pour cette revue, contrôler le reçu du test témoin sur le candidat. La commande permet de le reproduire si nécessaire. Ce test ne tient pas lieu de décision ni de preuve du protocole entier. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --lib lock_and_receipt_distinguish_active_shutdown_and_abandonment
```

## Remise et reprise

**Preuve spécifique** — Projet de bilan, tableau des écarts et renvois, date et portée de la décision si elle a effectivement été donnée.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/QUA-13/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · la décision du propriétaire.
