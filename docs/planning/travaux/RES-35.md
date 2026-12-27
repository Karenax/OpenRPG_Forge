# RES-35 · Rejouer le parcours complet sur une version installée unique

Niveau 4 · Coopération privée · N01 N02 N04 N06 N07 N08 N10 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Deux invités se séparent, reviennent et reprennent après arrêt sans écart de quête, d’objet ni de personnage.

## Entrées à obtenir avant exécution

- [RES-32](RES-32.md) · Entrée, jeu, départ et retour sont documentés des deux côtés avec trajet, horloges et incertitude.
- [RES-33](RES-33.md) · Après deux heures de charge stabilisée, surcoût, mémoire et délais de sauvegarde sont mesurés.
- [RES-34](RES-34.md) · Le texte local reste disponible, les réponses périmées disparaissent et la simulation ne les attend jamais.
- [SAV-31](SAV-31.md) · Le serveur rétablit personnage, position et inventaire sans présence fantôme.
- [SAV-32](SAV-32.md) · Un arrêt annoncé puis une reprise préservent les effets confirmés et indiquent le point restauré.
- [SAV-33](SAV-33.md) · Une campagne plus récente reste protégée et l’ancienne s’ouvre avec ses modules.
- [RPG-24](RPG-24.md) · Un départ puis un retour pendant la rencontre ne doublent aucune attribution.
- [RPG-33](RPG-33.md) · La même demande rejouée ne produit qu’un effet durable et le journal concorde.
- [REC-14](REC-14.md) · Un nouvel arrivant retrouve les seuls objectifs et récompenses qui lui reviennent.
- [SIM-34](SIM-34.md) · Après perte de visibilité puis retour, les positions convergent sans franchir l’obstacle.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/zone/tests/native_passage.rs](../../../apps/forge_runtime/src/module_game/cooperative/zone/tests/native_passage.rs)
- [apps/forge_runtime/src/module_game/cooperative/server.rs](../../../apps/forge_runtime/src/module_game/cooperative/server.rs)
- [apps/forge_runtime/src/module_game/cooperative/client.rs](../../../apps/forge_runtime/src/module_game/cooperative/client.rs)
- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [apps/forge_runtime/src/module_game/cooperative/server/tests.rs](../../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Réunir les reçus préalables sur une même version installée, un même module et des profils répertoriés. Préparer les trois places et les deux zones depuis les commandes livrées. Identifier le personnage et le point de reprise attendus pour chacun.
2. **Essai de référence.** Héberger et accueillir deux invités. Marcher, terminer une rencontre, prendre simultanément le même objet et remettre la quête. Séparer le groupe entre A et B, couper un invité, le faire revenir, arrêter le serveur puis reprendre.
3. **Contre-épreuve.** Comparer les trois journaux et inventaires après reprise avec l’état confirmé. Le rejeu automatisé à deux clients sert de témoin partiel. Toute intervention directe sur une sauvegarde invalide le parcours complet.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib split_party_resumes_one_physical_body_and_one_network_route_per_seat
```

Pour le témoin automatique à deux clients, fournir en PowerShell le plan installé dans $plan, le binaire correspondant dans $runtime et deux chemins neufs dans $travail et $preuve. Vérifier les empreintes. Le script couvre un sous-ensemble du trajet. Ne pas lui attribuer les autres cas.

```powershell
./scripts/gate8/Invoke-CooperativeReplay.ps1 -LaunchPlan $plan -Runtime $runtime -Work $travail -Evidence $preuve -Quic -VerifyRestart -VerifyPositionCheckpoint
```

**Interface.** Sur les surfaces affectées, contrôler clavier, focus, refus et reprise à 1920 × 1080, 2560 × 1440 et 3840 × 2160. Inspecter les captures et relever les limites. Suivre la [matrice UX](../../tooling/UX_UI_SYSTEM.md) et les compétences indiquées dans AGENTS.md avant toute édition visuelle.

## Remise et reprise

**Preuve spécifique** — Chronologie commune et tableau par joueur des présences, zone, corps, état de quête, récompense et résultat après redémarrage.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-35/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-36](RES-36.md).
