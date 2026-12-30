# SAV-34 · Retirer un lecteur historique après décision de compatibilité

Niveau 4 · SAV.3 Retours et restauration · [Index](../TRAVAUX_FORGE.md#sav) · [Action](../ACTIONS_FORGE.md#sav) · [Stratégie](../STRATEGIE_FORGE.md#sav)

**[Clôture du 28 décembre 2026](../ACTIONS_FORGE.md#cloture-154)** · La compatibilité des anciennes parties n’est plus exigée. Les lecteurs restent disponibles pour les formats encore écrits. Aucun retrait ni effacement. Les archives de projets et de zones sont hors de cette décision.

**Résultat à obtenir** — Les archives prises en charge se relisent et une version écartée reçoit une explication.

## Contexte et prérequis

Les essais locaux couvrent des sauvegardes multi-zones et la reprise de campagne après arrêt du serveur sur des cas ciblés. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [SAV-33](SAV-33.md) — Une campagne plus récente reste protégée et l’ancienne s’ouvre avec ses modules.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE8_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE8_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [apps/forge_runtime/src/module_game/cooperative/campaign.rs](../../../apps/forge_runtime/src/module_game/cooperative/campaign.rs)
- [crates/forge_gameplay/src/save.rs](../../../crates/forge_gameplay/src/save.rs)
- [crates/forge_project/src/zone_authoring/migration.rs](../../../crates/forge_project/src/zone_authoring/migration.rs)

Lecture seule. Rendre un dossier de décision avec alternatives, coût, bénéfice, risque et retour arrière. Avant une éventuelle mise en œuvre, attribuer les fichiers concernés en fonction de la décision. Aucun retrait, migration ou changement du produit au titre de cette préparation.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Dresser la matrice des lecteurs historiques et des archives encore dépendantes. Soumettre les versions à conserver, la migration récupérable et les conséquences de chaque retrait.
2. **Essai de référence.** Après arbitrage, rouvrir une copie par version admise et comparer identité, inventaire et quêtes avant et après migration.
3. **Contre-épreuve.** Conserver le lecteur tant qu’une seule archive déclarée compatible reste sans voie de reprise testée.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Utiliser uniquement des copies identifiées et vérifier les empreintes des originaux avant et après. Comparer dernière révision confirmée, effets, propriétaire et références de contenu. Aucun nettoyage automatique des générations précédentes.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/save_integrity.rs](../../../crates/forge_gameplay/tests/save_integrity.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test save_integrity
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Sauvegardes et campagnes.
