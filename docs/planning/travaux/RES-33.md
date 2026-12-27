# RES-33 · Comparer hôte joueur et serveur dédié avec et sans administration

Niveau 4 · Coopération privée · N01 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Après deux heures de charge stabilisée, surcoût, mémoire et délais de sauvegarde sont mesurés.

## Entrées à obtenir avant exécution

- [RES-25](RES-25.md) · Processeur, mémoire, disque, débit et files correspondent aux relevés et une mesure absente est signalée.
- [RES-14](RES-14.md) · Le temps de simulation et le retard distant tiennent les budgets retenus sur chaque poste.
- [LIV-13](LIV-13.md) · Le serveur fonctionne sans affichage 3D et les prérequis de sa fenêtre sont identifiés.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/status.rs](../../../apps/forge_runtime/src/module_game/cooperative/status.rs)
- [apps/forge_launcher/src/cooperative/metrics.rs](../../../apps/forge_launcher/src/cooperative/metrics.rs)
- [scripts/gate8/read_step_trace.py](../../../scripts/gate8/read_step_trace.py)
- [scripts/gate8/verify_endurance.py](../../../scripts/gate8/verify_endurance.py)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Identifier l’instance suivie et l’état du panneau à chaque intervalle. Conserver le serveur sur la même machine pour chaque paire ouverte et fermée. Distinguer explicitement le client du joueur hôte de la fenêtre d’administration.
2. **Essai de référence.** Après chauffe, exécuter quatre blocs de 30 minutes dans l’ordre ouverte, fermée, fermée, ouverte. Refaire en serveur dédié et en hôte joueur. Comparer pas p99 et consommation à charge identique, ponctuer les blocs de sauvegardes.
3. **Contre-épreuve.** Refuser tout bloc incomplet ou dont le processus a changé. Vérifier le retour au point confirmé après arrêt et expliquer chaque écart de durée. Une vérification hors ligne ne remplace pas l’endurance.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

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

**Preuve spécifique** — Deux séries de deux heures, enregistrements bruts, surcoût relatif ouvert contre fermé, mémoire, débit, durées de sauvegarde et verdict du lecteur indépendant.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-33/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [QUA-32](QUA-32.md), [RES-35](RES-35.md).
