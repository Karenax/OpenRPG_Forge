# QUA-32 · Comparer mesures avant et après correction sur le même trajet

Niveau 4 · Coopération privée · N01 N03 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#qua)

**Résultat à obtenir** — Chaque écart indique dispersion, fréquence, conditions, limite et résultat du nouvel essai.

## Entrées à obtenir avant exécution

- [QUA-31](QUA-31.md) · Les essais restent reproductibles avec un bilan des volumes temporaires et résiduels.
- [RES-33](RES-33.md) · Après deux heures de charge stabilisée, surcoût, mémoire et délais de sauvegarde sont mesurés.

Demander le manifeste des entrées suivies, modifiées et non suivies, les versions et empreintes des paquets, la plateforme, les profils et les limites matérielles. Pour la première préparation, établir les éléments absents et les signaler.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [scripts/gate8/read_step_trace.py](../../../scripts/gate8/read_step_trace.py)
- [scripts/gate8/read_remote_projection.py](../../../scripts/gate8/read_remote_projection.py)
- [scripts/gate8/verify_endurance.py](../../../scripts/gate8/verify_endurance.py)
- [apps/forge_runtime/src/module_game/cooperative/status.rs](../../../apps/forge_runtime/src/module_game/cooperative/status.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Définir les deux révisions comparées et documenter la seule variation intentionnelle. Aligner machine, profil, trajets, populations, captures et méthodes de calcul. Comparer durées de pas, temps d’image et projection dans des séries distinctes.
2. **Essai de référence.** Alterner avant et après sur le même banc. Recalculer effectifs, moyenne, p50, p95, p99, maxima, dispersion entre passages et 1 % des images les plus lentes. Reproduire le défaut sur le témoin puis rejouer le cas corrigé.
3. **Contre-épreuve.** Introduire une série avec horloge incertaine ou profil différent et vérifier son exclusion motivée. Sans paire comparable, rendre un état initial et marquer le gain non démontré.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Pour cette revue, contrôler le reçu du test témoin sur le candidat. La commande permet de le reproduire si nécessaire. Ce test ne tient pas lieu de décision ni de preuve du protocole entier. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib authority_step_trace_flushes_tick_range_and_all_rank_samples
```

**Mesure.** Figer le profil avant le premier passage. Pour les comparaisons courtes, deux minutes de chauffe puis cinq passages alternés de dix minutes par configuration. Pour l’endurance, appliquer les blocs de trente minutes. Noter effectif, p50, p95, p99, maximum, dispersion et valeurs rares. Repères proposés à quatre en nominal, à confirmer par QUA-11. Entrée locale p95 ≤ 33 ms à 60 images/s, confirmation ≤ RTT p95 + deux périodes + 15 ms, projection p95 ≤ 150 ms, correction p95 ≤ 0,25 m hors téléportation, pas p99 ≤ 75 % de la période, échéances manquées < 0,1 %, surcoût du panneau p99 ≤ 5 %, débits moyens descendant et montant ≤ 256 et 64 kbit/s par client. N’évaluer que les mesures applicables, sans transformer une absence en zéro.

Sur la trace serveur $trace, les relevés du panneau $mesures et le répertoire des quatre blocs $dossier, vérifier les données brutes avant toute conclusion.

```powershell
python scripts/gate8/read_step_trace.py $trace $mesures --block-seconds 1800
python scripts/gate8/verify_endurance.py $dossier
```

## Remise et reprise

**Preuve spécifique** — Tableau par profil avec valeurs absolues, écarts, dispersion et premier défaut reproduit. Conserver les échantillons rares individuellement.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/QUA-32/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [QUA-12](QUA-12.md), [QUA-33](QUA-33.md).
