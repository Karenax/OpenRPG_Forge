# RES-31 · Rejouer réseau local, Internet simulé et réseau dégradé

Niveau 4 · Coopération privée · N03 N06 N07 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Perte, variation, désordre, doublon et coupure ne produisent ni second effet ni divergence persistante.

## Entrées à obtenir avant exécution

- [RES-13](RES-13.md) · Les mesures distinguent première image, confirmation, affichage distant et écart de position.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [scripts/gate8/Invoke-CooperativeReplay.ps1](../../../scripts/gate8/Invoke-CooperativeReplay.ps1)
- [scripts/gate8/relay_stream_delay.py](../../../scripts/gate8/relay_stream_delay.py)
- [apps/forge_runtime/src/module_game/cooperative/motion.rs](../../../apps/forge_runtime/src/module_game/cooperative/motion.rs)
- [apps/forge_runtime/src/module_game/cooperative/quic.rs](../../../apps/forge_runtime/src/module_game/cooperative/quic.rs)
- [apps/forge_runtime/src/module_game/cooperative/client.rs](../../../apps/forge_runtime/src/module_game/cooperative/client.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Raccorder les profils du relais de test aux reçus du mouvement et des requêtes fiables. Conserver même graine et trajet. Comparer les paramètres demandés aux délais, pertes et volumes réellement observés.
2. **Essai de référence.** Exécuter séparément lan, nominal, degraded, reordered et upload-limited. Ajouter une coupure contrôlée durant la prise puis resynchroniser. Vérifier les séquences et la cadence des deux clients.
3. **Contre-épreuve.** Après doublons ou désordre, aucune commande fiable ne doit être effacée par une position plus récente. Distinguer dégradation admise de la fluidité et perte interdite de progression.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib keeps_latest_motion_across_reorder_and_duplicates
```

Pour le témoin automatique à deux clients, fournir en PowerShell le plan installé dans $plan, le binaire correspondant dans $runtime et deux chemins neufs dans $travail et $preuve. Vérifier les empreintes. Le script couvre un sous-ensemble du trajet. Ne pas lui attribuer les autres cas.

```powershell
./scripts/gate8/Invoke-CooperativeReplay.ps1 -LaunchPlan $plan -Runtime $runtime -Work $travail -Evidence $preuve -NetworkProfile $profil -NetworkSeed 3701
```

**Mesure.** Figer le profil avant le premier passage. Pour les comparaisons courtes, deux minutes de chauffe puis cinq passages alternés de dix minutes par configuration. Pour l’endurance, appliquer les blocs de trente minutes. Noter effectif, p50, p95, p99, maximum, dispersion et valeurs rares. Repères proposés à quatre en nominal, à confirmer par QUA-11. Entrée locale p95 ≤ 33 ms à 60 images/s, confirmation ≤ RTT p95 + deux périodes + 15 ms, projection p95 ≤ 150 ms, correction p95 ≤ 0,25 m hors téléportation, pas p99 ≤ 75 % de la période, échéances manquées < 0,1 %, surcoût du panneau p99 ≤ 5 %, débits moyens descendant et montant ≤ 256 et 64 kbit/s par client. N’évaluer que les mesures applicables, sans transformer une absence en zéro.

Profils proposés en aller-retour. Prévoir 5 ms sans pertes en local, 60 ms avec variation de ±5 ms et 0,5 % de pertes par sens en nominal, 120 ms avec ±15 ms et 2 % de pertes par sens en dégradé. Vérifier les valeurs réellement obtenues.

## Remise et reprise

**Preuve spécifique** — Rapport par profil avec graine, délai, pertes, retour à convergence, résultat unique et taille de la file.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-31/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-32](RES-32.md).
