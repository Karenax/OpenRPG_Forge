# QUA-31 · Prévoir l’espace des essais, les données communes et la conservation des résultats

Niveau 4 · Coopération privée · Endurance · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#qua)

**Résultat à obtenir** — Les essais restent reproductibles avec un bilan des volumes temporaires et résiduels.

## Entrées à obtenir avant exécution

- [QUA-11](QUA-11.md) · Chaque essai désigne versions, entrées, profil, matériel, observateur et preuve attendue.

Demander le manifeste des entrées suivies, modifiées et non suivies, les versions et empreintes des paquets, la plateforme, les profils et les limites matérielles. Pour la première préparation, établir les éléments absents et les signaler.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [docs/planning/GATE8_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE8_IMPLEMENTATION_PLAN.md)
- [docs/evidence/gate8/GATE8_PROGRESS_20261118.md](../../../docs/evidence/gate8/GATE8_PROGRESS_20261118.md)
- [scripts/gate8/verify_endurance.py](../../../scripts/gate8/verify_endurance.py)
- [scripts/gate8/read_step_trace.py](../../../scripts/gate8/read_step_trace.py)
- [apps/forge_runtime/src/module_game/cooperative/status.rs](../../../apps/forge_runtime/src/module_game/cooperative/status.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Inventorier tailles du kit, des copies nécessaires, des traces par seconde et de la conservation résiduelle. Référencer les ressources immuables par empreinte. Séparer preuves, copies de campagne et temporaires régénérables.
2. **Essai de référence.** Mesurer un court extrait représentatif et extrapoler aux répétitions, à deux heures par mode et aux reprises. Vérifier l’espace disponible avant lancement puis rapprocher l’estimation de la taille réelle. Prévoir le coût des captures.
3. **Contre-épreuve.** Simuler un quota insuffisant dans le calcul et écarter un dossier déjà utilisé. Ne supprimer ni archive, ni preuve commune, ni données utilisateur. Signaler toute impossibilité de conserver les éléments requis.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Pour cette revue, contrôler le reçu du test témoin sur le candidat. La commande permet de le reproduire si nécessaire. Ce test ne tient pas lieu de décision ni de preuve du protocole entier. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib authority_step_trace_flushes_tick_range_and_all_rank_samples
```

## Remise et reprise

**Preuve spécifique** — Budget par essai et par volume, marge de sécurité justifiée, entrées réutilisables et inventaire des fichiers à conserver après revue.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/QUA-31/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [QUA-32](QUA-32.md).
