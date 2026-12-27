# QUA-12 · Rejouer indépendamment les onze scénarios réseau et les parcours humains

Niveau 4 · Coopération privée · N01–N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#qua)

**Résultat à obtenir** — Chaque exigence identifie résultat, version, plateforme, écart et preuve consultable.

## Entrées à obtenir avant exécution

- [RES-36](RES-36.md) · Le groupe reprend par les invitations valides et les écarts de cadence restent documentés.
- [LIV-14](LIV-14.md) · Port occupé, adresse inaccessible et réseau indisponible proposent chacun une action utile.
- [QUA-32](QUA-32.md) · Chaque écart indique dispersion, fréquence, conditions, limite et résultat du nouvel essai.

Demander le manifeste des entrées suivies, modifiées et non suivies, les versions et empreintes des paquets, la plateforme, les profils et les limites matérielles. Pour la première préparation, établir les éléments absents et les signaler.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [docs/planning/GATE8_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE8_IMPLEMENTATION_PLAN.md)
- [docs/evidence/gate8/GATE8_PROGRESS_20261118.md](../../../docs/evidence/gate8/GATE8_PROGRESS_20261118.md)
- [docs/planning/preparation-parallele-20260926/GATES6_8_CONTRATS_ET_PREUVES.md](../../../docs/planning/preparation-parallele-20260926/GATES6_8_CONTRATS_ET_PREUVES.md)
- [scripts/gate8/verify_endurance.py](../../../scripts/gate8/verify_endurance.py)
- [scripts/gate8/read_step_trace.py](../../../scripts/gate8/read_step_trace.py)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Confier cette fiche à un vérificateur distinct des réalisateurs. Rapprocher les preuves de la matrice finale et des trois axes complémentaires hôte, endurance et assistance. Vérifier hash, version, plateforme, protocole et identifiant d’essai avant comparaison.
2. **Essai de référence.** Rejouer les onze cas dans un environnement isolé sur le même candidat, notamment le retour sur deux accès réels et la reprise après écriture. Examiner les observations humaines, recalculer les centiles et la conservation des effets.
3. **Contre-épreuve.** Présenter une copie de reçu périmée ou issue d’un autre candidat. Elle doit être écartée. Une ligne sans preuve reste non exécutée, toute divergence reproductible est renvoyée à la fiche responsable.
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
cargo test -p forge_runtime --features module-game --lib split_party_resumes_one_physical_body_and_one_network_route_per_seat
```

**Mesure.** Figer le profil avant le premier passage. Pour les comparaisons courtes, deux minutes de chauffe puis cinq passages alternés de dix minutes par configuration. Pour l’endurance, appliquer les blocs de trente minutes. Noter effectif, p50, p95, p99, maximum, dispersion et valeurs rares. Repères proposés à quatre en nominal, à confirmer par QUA-11. Entrée locale p95 ≤ 33 ms à 60 images/s, confirmation ≤ RTT p95 + deux périodes + 15 ms, projection p95 ≤ 150 ms, correction p95 ≤ 0,25 m hors téléportation, pas p99 ≤ 75 % de la période, échéances manquées < 0,1 %, surcoût du panneau p99 ≤ 5 %, débits moyens descendant et montant ≤ 256 et 64 kbit/s par client. N’évaluer que les mesures applicables, sans transformer une absence en zéro.

Profils proposés en aller-retour. Prévoir 5 ms sans pertes en local, 60 ms avec variation de ±5 ms et 0,5 % de pertes par sens en nominal, 120 ms avec ±15 ms et 2 % de pertes par sens en dégradé. Vérifier les valeurs réellement obtenues.

Sur la trace serveur $trace, les relevés du panneau $mesures et le répertoire des quatre blocs $dossier, vérifier les données brutes avant toute conclusion.

```powershell
python scripts/gate8/read_step_trace.py $trace $mesures --block-seconds 1800
python scripts/gate8/verify_endurance.py $dossier
```

## Remise et reprise

**Preuve spécifique** — Matrice prévu, observé, référence de preuve, environnement, verdict et réserves par exigence. Signer la revue de son identité de vérificateur.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/QUA-12/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [QUA-13](QUA-13.md).
