# SAV-11 · Séparer dossiers de projet, essais et parties persistantes

Niveau 4 · SAV.1 Frontières de sauvegarde · [Index](../TRAVAUX_FORGE.md#sav) · [Action](../ACTIONS_FORGE.md#sav) · [Stratégie](../STRATEGIE_FORGE.md#sav)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Un essai abandonné ne modifie ni la campagne ni les sources de l’auteur.

## Contexte et prérequis

Les essais locaux couvrent des sauvegardes multi-zones et la reprise de campagne après arrêt du serveur sur des cas ciblés. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

Aucun prédécesseur formel. Les données, accès et décisions indiqués dans la fiche restent nécessaires.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE8_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE8_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_project/src/authoring/game_save.rs](../../../crates/forge_project/src/authoring/game_save.rs)
- [crates/forge_project/src/authoring/playtest.rs](../../../crates/forge_project/src/authoring/playtest.rs)
- [tools/forge_delivery/src/launch.rs](../../../tools/forge_delivery/src/launch.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_project/src/authoring/game_save.rs`, `crates/forge_project/tests/game_save_host.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [STU-32](STU-32.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Tracer les racines d’écriture du projet, de la partie d’essai et de la campagne installée. Valider leur séparation avant de lancer une session.
2. **Essai de référence.** Enregistrer à trois endroits avec des noms de personnage identiques, abandonner le test et comparer les empreintes des deux autres espaces.
3. **Contre-épreuve.** Sur copie isolée, refuser une destination confondant projet et campagne avant la première écriture.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Utiliser uniquement des copies identifiées et vérifier les empreintes des originaux avant et après. Comparer dernière révision confirmée, effets, propriétaire et références de contenu. Aucun nettoyage automatique des générations précédentes.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/game_save_host.rs](../../../crates/forge_project/tests/game_save_host.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test game_save_host
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Sauvegardes et campagnes.
