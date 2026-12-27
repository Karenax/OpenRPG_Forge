# SAV-21 · Relier chaque confirmation à une écriture durable et dédupliquée

Niveau 4 · Coopération privée · N06 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sav)

**Résultat à obtenir** — Couper avant puis après confirmation laisse zéro ou un effet conforme au journal.

## Entrées à obtenir avant exécution

- [SAV-13](SAV-13.md) · Le second hôte reçoit un refus et le premier conserve la main.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests/reward.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests/reward.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/campaign.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

**Missions à ne pas modifier en parallèle** · [SAV-12](SAV-12.md), [SAV-22](SAV-22.md), [SAV-23](SAV-23.md). Relire le diff du dernier intervenant avant de reprendre.

## Déroulement

1. **Repérage.** Tracer stage, poll, finish et confirm_checkpoint. Suivre SeatProgress.applied et le résultat de la commande jusqu’à la réponse du serveur. Séparer intention reçue, écriture achevée et accusé transmis.
2. **Essai de référence.** Sur trois copies d’un état initial, interrompre avant validation du stockage, après écriture avant réponse puis après confirmation. Redémarrer et soumettre le même identifiant.
3. **Contre-épreuve.** Ne pas considérer une réponse perdue comme une annulation. Récupérer l’état écrit et dédupliquer la répétition. Toute perte d’un effet confirmé bloque la validation.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib guest_disconnects_after_reward_is_written_and_before_acknowledgement
```

Pour le témoin automatique à deux clients, fournir en PowerShell le plan installé dans $plan, le binaire correspondant dans $runtime et deux chemins neufs dans $travail et $preuve. Vérifier les empreintes. Le script couvre un sous-ensemble du trajet. Ne pas lui attribuer les autres cas.

```powershell
./scripts/gate8/Invoke-CooperativeReplay.ps1 -LaunchPlan $plan -Runtime $runtime -Work $travail -Evidence $preuve -Quic -VerifyRestart -VerifyPositionCheckpoint
```

## Remise et reprise

**Preuve spécifique** — Tableau par point de coupure avec séquence, reçu, état durable et nombre d’effets avant et après rejeu.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SAV-21/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SAV-22](SAV-22.md), [SAV-24](SAV-24.md), [RPG-33](RPG-33.md).
