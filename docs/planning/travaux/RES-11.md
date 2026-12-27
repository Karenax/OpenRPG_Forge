# RES-11 · Mesurer le parcours en solo et recenser les besoins du serveur

Niveau 4 · Coopération privée · N01 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Le trajet de référence couvre marche, rencontre, quête, changement de zone et reprise sur la version retenue.

## Entrées à obtenir avant exécution

- [QUA-11](QUA-11.md) · Chaque essai désigne versions, entrées, profil, matériel, observateur et preuve attendue.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [tools/forge_delivery/src/launch.rs](../../../tools/forge_delivery/src/launch.rs)
- [tools/forge_delivery/src/module_runtime.rs](../../../tools/forge_delivery/src/module_runtime.rs)
- [crates/forge_gameplay/src/simulation.rs](../../../crates/forge_gameplay/src/simulation.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/mod.rs](../../../apps/forge_runtime/src/module_game/mod.rs)
- [crates/forge_gameplay/tests/first_loop.rs](../../../crates/forge_gameplay/tests/first_loop.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Relever depuis le plan installé la zone initiale, les règles, les ressources et les paramètres de simulation. Repérer les besoins du serveur en séparant géométrie physique et présentation. Ne pas ajouter de branche propre à Tidewater.
2. **Essai de référence.** Sur le jeu installé hors ligne, suivre un trajet balisé, se déplacer, terminer une rencontre, obtenir un objet, faire avancer la quête, changer de zone, sauvegarder et reprendre. Noter temps et états aux mêmes repères.
3. **Contre-épreuve.** Rejouer au même profil avec la même graine puis avec une destination indisponible sur copie. Un échec du trajet solo reste une réserve distincte du réseau.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_gameplay --test first_loop first_loop_accepts_quest_picks_up_seal_and_turns_it_in
```

## Remise et reprise

**Preuve spécifique** — Fiche du trajet solo reproductible, inventaire des données serveur, captures des repères et état de référence de la campagne.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-11/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SAV-12](SAV-12.md), [SIM-31](SIM-31.md).
