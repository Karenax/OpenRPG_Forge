# RES-36 · Vérifier les résultats sous charge et après renouvellement des places

Niveau 4 · Coopération privée · N01 N03 N07 N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Le groupe reprend par les invitations valides et les écarts de cadence restent documentés.

## Entrées à obtenir avant exécution

- [RES-26](RES-26.md) · Une adresse remplacée ne donne plus accès et une ancienne invitation encore valide reste lisible.
- [RES-16](RES-16.md) · La limite de charge est localisée et l’essai de capacité reste distinct du verdict à quatre.
- [RES-15](RES-15.md) · Les limites observées ne changent pas la capacité annoncée à deux ou quatre.
- [RES-35](RES-35.md) · Deux invités se séparent, reviennent et reprennent après arrêt sans écart de quête, d’objet ni de personnage.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [tools/forge_delivery/src/cooperative_status/invitations.rs](../../../tools/forge_delivery/src/cooperative_status/invitations.rs)
- [apps/forge_runtime/src/module_game/cooperative/status.rs](../../../apps/forge_runtime/src/module_game/cooperative/status.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [scripts/gate8/read_step_trace.py](../../../scripts/gate8/read_step_trace.py)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Assembler les profils de charge validés avec les transitions d’admission. Distinguer renouvellement d’une même place, remplacement d’un joueur et retour du propriétaire légitime. Suivre génération et pas du serveur.
2. **Essai de référence.** À quatre en rencontre, renouveler une place, revenir avec la bonne invitation et vérifier la continuité des autres. Rejouer pendant une sauvegarde puis en population répartie. Comparer aux mesures sans renouvellement.
3. **Contre-épreuve.** Une adresse remplacée doit échouer sans reprendre l’identité ni consommer de place. Consigner séparément l’essai de capacité à huit même si la population réellement accessible est inférieure.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path apps/forge_launcher/Cargo.toml --bin forge-launcher-prototype four_player_invitations_preserve_distinct_guest_seats
```

**Mesure.** Figer le profil avant le premier passage. Pour les comparaisons courtes, deux minutes de chauffe puis cinq passages alternés de dix minutes par configuration. Pour l’endurance, appliquer les blocs de trente minutes. Noter effectif, p50, p95, p99, maximum, dispersion et valeurs rares. Repères proposés à quatre en nominal, à confirmer par QUA-11. Entrée locale p95 ≤ 33 ms à 60 images/s, confirmation ≤ RTT p95 + deux périodes + 15 ms, projection p95 ≤ 150 ms, correction p95 ≤ 0,25 m hors téléportation, pas p99 ≤ 75 % de la période, échéances manquées < 0,1 %, surcoût du panneau p99 ≤ 5 %, débits moyens descendant et montant ≤ 256 et 64 kbit/s par client. N’évaluer que les mesures applicables, sans transformer une absence en zéro.

## Remise et reprise

**Preuve spécifique** — Table avant et après rotation, nombre de présences, séquences, écarts de cadence et écarts de progression par rapport au témoin.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-36/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [QUA-12](QUA-12.md).
