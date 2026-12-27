# RES-34 · Simuler un fournisseur lent, absent ou en concurrence avec le jeu

Niveau 4 · Coopération privée · N03 N06 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Le texte local reste disponible, les réponses périmées disparaissent et la simulation ne les attend jamais.

## Entrées à obtenir avant exécution

- [RES-14](RES-14.md) · Le temps de simulation et le retard distant tiennent les budgets retenus sur chaque poste.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/narrative_provider.rs](../../../apps/forge_runtime/src/narrative_provider.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests/narrative.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests/narrative.rs)
- [scripts/gate8/compare_model_contention.py](../../../scripts/gate8/compare_model_contention.py)
- [scripts/gate8/drive_local_model.py](../../../scripts/gate8/drive_local_model.py)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Suivre Broker::try_submit, poll et validation du contexte. Limites de référence de 750 ms, une requête active, quatre en attente et une par joueur. Garder le texte local et la simulation indépendants du fournisseur.
2. **Essai de référence.** Rejouer les mêmes entrées avec service désactivé, lent, indisponible puis incohérent. Comparer combat, prise, journal et reprise. Si le banc local est configuré, comparer avec et sans inférence concurrente, à modèle et profil constants.
3. **Contre-épreuve.** Faire disparaître le personnage ou changer de contexte avant réponse. Rejeter le texte périmé, annuler le travail et observer la file. Ne pas activer de fournisseur distant ni inscrire la reformulation dans la campagne.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib provider_failures_preserve_authoritative_combat_quest_and_pickup
```

**Mesure.** Figer le profil avant le premier passage. Pour les comparaisons courtes, deux minutes de chauffe puis cinq passages alternés de dix minutes par configuration. Pour l’endurance, appliquer les blocs de trente minutes. Noter effectif, p50, p95, p99, maximum, dispersion et valeurs rares. Repères proposés à quatre en nominal, à confirmer par QUA-11. Entrée locale p95 ≤ 33 ms à 60 images/s, confirmation ≤ RTT p95 + deux périodes + 15 ms, projection p95 ≤ 150 ms, correction p95 ≤ 0,25 m hors téléportation, pas p99 ≤ 75 % de la période, échéances manquées < 0,1 %, surcoût du panneau p99 ≤ 5 %, débits moyens descendant et montant ≤ 256 et 64 kbit/s par client. N’évaluer que les mesures applicables, sans transformer une absence en zéro.

## Remise et reprise

**Preuve spécifique** — Échéances et annulations, évolution de la file, comparaison des effets durables, coût CPU et GPU et limites du banc local.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-34/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-35](RES-35.md), [RES-37](RES-37.md).
