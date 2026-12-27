# SAV-24 · Préparer la destination puis confirmer une seule arrivée

Niveau 4 · Coopération privée · N06 N08 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#sav)

**Résultat à obtenir** — Chaque membre du groupe séparé entre deux zones revient au bon endroit après coupure du chargement.

## Entrées à obtenir avant exécution

- [SAV-21](SAV-21.md) · Couper avant puis après confirmation laisse zéro ou un effet conforme au journal.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées. Conserver les originaux hors écriture et travailler sur copies distinctes avec empreintes avant et après.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/server/passage.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/passage.rs)
- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_runtime/src/module_game/cooperative/zone.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

En cas de correction explicitement confiée, limiter le diff à `apps/forge_runtime/src/module_game/cooperative/server/passage.rs`. Reproduire d’abord le défaut et placer le test de non-régression dans le périmètre attribué si possible. Si un autre fichier ou un contrat commun doit changer, rendre le constat et demander une répartition à la coordination avant écriture.

## Déroulement

1. **Repérage.** Tracer prepare_crossing, confirm_crossing et refuse_crossing, la résidence enregistrée et le déplacement du corps. Vérifier la correspondance des retraits et dépôts entre les deux zones.
2. **Essai de référence.** Laisser l’hôte en A et envoyer l’invité en B avec un objet de quête. Interrompre la préparation puis, dans un autre essai, la notification après écriture. Redémarrer depuis l’invitation valide et compter corps et routes.
3. **Contre-épreuve.** Refuser un transfert d’inventaire non apparié. Répéter la séquence de passage. Aucun deuxième corps, aucun double transfert, aucun effacement de la zone A.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib crossing_persists_before_moving_the_body_or_notifying_the_client
```

## Remise et reprise

**Preuve spécifique** — Résidence, corps physique, route, position de reprise, inventaire et journal par place aux deux interruptions.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/SAV-24/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [SAV-31](SAV-31.md).
