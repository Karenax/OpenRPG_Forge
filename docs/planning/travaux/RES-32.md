# RES-32 · Tester la coopération sur deux accès Internet indépendants

Niveau 4 · Coopération privée · N02 N07 N09 · [Index](../TRAVAUX_FORGE.md) · [Action de référence](../ACTIONS_FORGE.md#res)

**Résultat à obtenir** — Entrée, jeu, départ et retour sont documentés des deux côtés avec trajet, horloges et incertitude.

## Entrées à obtenir avant exécution

- [RES-23](RES-23.md) · Un message invalide est refusé avec un coût borné et seul l’hôte administre la campagne.
- [RES-31](RES-31.md) · Perte, variation, désordre, doublon et coupure ne produisent ni second effet ni divergence persistante.
- [LIV-13](LIV-13.md) · Le serveur fonctionne sans affichage 3D et les prérequis de sa fenêtre sont identifiés.

Le jeu installé doit provenir du plan de lancement vérifié. Utiliser une campagne privée jetable et des profils d’essai. Relever module, révision, empreintes, machine, rôle et graine. Vérifier les prérequis sur le même candidat ou justifier explicitement les preuves réutilisées.

Depuis la racine du checkout partagé Rust, lire les [règles du projet](../../../AGENTS.md), le [protocole](../GATE8_IMPLEMENTATION_PLAN.md) et les [observations par lot](../../evidence/gate8/GATE8_PROGRESS_20261118.md). La base de préparation est 821c47c2 avec changements locaux. Relever la révision réelle, les écarts et les fichiers concernés avant de démarrer. La fiche décrit une mission à vérifier.

## Périmètre technique

- [scripts/gate8/Read-InternetQualificationContext.ps1](../../../scripts/gate8/Read-InternetQualificationContext.ps1)
- [scripts/gate8/measure_clock_offset.py](../../../scripts/gate8/measure_clock_offset.py)
- [scripts/gate8/observe_internet_match.py](../../../scripts/gate8/observe_internet_match.py)
- [scripts/gate8/read_remote_projection.py](../../../scripts/gate8/read_remote_projection.py)
- [apps/forge_launcher/src/cooperative.rs](../../../apps/forge_launcher/src/cooperative.rs)
- [apps/forge_runtime/src/module_game/cooperative/quic.rs](../../../apps/forge_runtime/src/module_game/cooperative/quic.rs)

Mission de mesure ou de revue en lecture seule sur les sources. Produire les résultats dans le dossier d’essai. En cas d’écart, isoler la première divergence, le symbole concerné et la correction proposée pour le responsable du code.

## Déroulement

1. **Repérage.** Réunir deux personnes sur deux postes avec deux accès indépendants autorisés. Utiliser Read-InternetQualificationContext.ps1 avec Role host ou guest, GameDirectory, CandidateIndex et même Trial. Établir la route effective sans exposer les adresses. Prévoir un étalonnage avant et après.
2. **Essai de référence.** Démarrer l’observation sur le registre de l’hôte avant l’arrivée de l’invité. Rejoindre depuis le lanceur, marcher, interagir, quitter puis revenir. Faire relever les délais et le confort dans les deux sens. Garder les reçus de présence et d’horloge.
3. **Contre-épreuve.** Un seul réseau local, un relais simulé ou une horloge sans incertitude exploitable ne valide pas les délais Internet. Sans deux accès, déclarer le cas non exécuté. Ne modifier aucun routeur ou pare-feu dans cette mission.
4. **Rejeu.** Comparer les résultats à la cible ci-dessus. Après correction, rejouer les cas positifs et négatifs avec les mêmes entrées puis un parcours voisin intact. Pour toute règle de jeu touchée, contrôler l’édition dans le Studio, la sauvegarde, la réouverture et l’export installé.

## Vérification de chaque essai

Le test ciblé sert de témoin technique. Son succès seul ne démontre pas le résultat demandé. Commande proposée depuis la racine, à vérifier sur la révision confiée. Contrôler le nom du test exécuté et son résultat. Zéro test sélectionné ou test ignoré signifie absence de preuve.

```powershell
cargo test -p forge_runtime --features module-game --lib invitation_pin_authenticates_the_same_certificate_on_quic
```

**Mesure.** Figer le profil avant le premier passage. Pour les comparaisons courtes, deux minutes de chauffe puis cinq passages alternés de dix minutes par configuration. Pour l’endurance, appliquer les blocs de trente minutes. Noter effectif, p50, p95, p99, maximum, dispersion et valeurs rares. Repères proposés à quatre en nominal, à confirmer par QUA-11. Entrée locale p95 ≤ 33 ms à 60 images/s, confirmation ≤ RTT p95 + deux périodes + 15 ms, projection p95 ≤ 150 ms, correction p95 ≤ 0,25 m hors téléportation, pas p99 ≤ 75 % de la période, échéances manquées < 0,1 %, surcoût du panneau p99 ≤ 5 %, débits moyens descendant et montant ≤ 256 et 64 kbit/s par client. N’évaluer que les mesures applicables, sans transformer une absence en zéro.

Pour les traces, fournir $rapport, le numéro $place et les bornes en microsecondes $min et $max du décalage source moins observateur. Dans l’autre sens, inverser les bornes et leurs signes. Conserver l’incertitude avant et après essai.

```powershell
python scripts/gate8/read_remote_projection.py $rapport --source-seat $place --source-minus-observer-min-us $min --source-minus-observer-max-us $max
```

Depuis chaque poste, fournir $role (host ou guest), $jeu, $index et un identifiant $essai identique. Pour la seconde ligne, utiliser uniquement sur l’hôte le registre de la campagne de test dans $registre. Ne pas verser les valeurs privées au rapport partagé.

```powershell
./scripts/gate8/Read-InternetQualificationContext.ps1 -Role $role -GameDirectory $jeu -CandidateIndex $index -Trial $essai
python scripts/gate8/observe_internet_match.py $registre --trial $essai
```

## Remise et reprise

**Preuve spécifique** — Deux relevés anonymisés liés au même essai, route et version, RTT, intervalles de projection, mouvements et appréciations des deux joueurs.

- Remplacer le dernier segment par un identifiant unique. Remettre sous `Preuves-et-analyses/gate8/RES-32/<identifiant-essai>/` un compte rendu daté avec auteur, candidat, entrées, commandes exactes, attendu et observé pour chaque cas, mesures et chemins des preuves. Ne pas inclure de secret ni de donnée personnelle. Traiter les traces privées selon les règles du projet.
- Si du code a changé, fournir le diff limité à la mission, les contrôles de format, compilation, tests et analyse statique applicables. Fermer uniquement les processus et onglets d’essai créés. Pour revenir en arrière, reprendre la copie initiale et isoler son propre diff sans restaurer globalement le checkout.
- Déclarer chaque cas réussi, échoué ou non exécuté avec la cause et l’étape de reprise. Toute perte ou duplication d’un effet confirmé bloque la validation. Un autre vérificateur doit rejouer le cas décisif avant intégration. Ne modifier ni le verdict de gate, ni les preuves d’origine, ni le site.

**Résultat utilisé ensuite par** · [RES-35](RES-35.md).
