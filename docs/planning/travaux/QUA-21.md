# QUA-21 · Vérifier les permissions, les données partagées et les entrées invalides

Niveau 4 · Coopération privée · N05 N09 N11 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#qua)

**Résultat à obtenir** — Les refus n’altèrent ni partie ni projet et les diagnostics masquent les secrets.

## Entrées à obtenir avant exécution

- [QUA-11](QUA-11.md) · Chaque essai désigne versions, entrées, profil, matériel, observateur et preuve attendue.

Demander le manifeste des entrées suivies, modifiées et non suivies, les versions et empreintes des paquets, la plateforme, les profils et les limites matérielles. Pour la première préparation, établir les éléments absents et les signaler.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [tools/forge_delivery/src/cooperative_status/authority.rs](../../../tools/forge_delivery/src/cooperative_status/authority.rs)
- [tools/forge_delivery/src/cooperative_status/polling.rs](../../../tools/forge_delivery/src/cooperative_status/polling.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [apps/forge_runtime/src/module_game/cooperative/quic.rs](../../../apps/forge_runtime/src/module_game/cooperative/quic.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Cartographier les données reçues, affichées et conservées pour hôte et invité. Examiner les vérifications de portée de session et la rédaction des diagnostics avec des identifiants fictifs. Respecter les décisions H1 et H2 sans déclarer ces risques résolus.
2. **Essai de référence.** Sur fixtures isolées, exécuter les cas autorisés et refusés pour invitation, statut, contrôle et arrêt. Comparer les documents de campagne et projet avant et après refus. Rechercher les marqueurs fictifs dans les seules sorties destinées au partage.
3. **Contre-épreuve.** Présenter les entrées invalides du banc existant et l’état d’une session terminée. Aucun changement de campagne ni donnée sensible dans la sortie expurgée. Ne jamais collecter de secrets utilisateur.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Pour cette revue, contrôler le reçu du test témoin sur le candidat. La commande permet de le reproduire si nécessaire. Ce test ne tient pas lieu de décision ni de preuve du protocole entier. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --lib stop_marker_cannot_escape_the_session_directory
```

## Remise et reprise

**Preuve spécifique** — Matrice des rôles et données, liste des sorties examinées, empreintes comparées et réserves à transmettre en privé.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/QUA-21/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-23](RES-23.md), [QUA-22](QUA-22.md).
