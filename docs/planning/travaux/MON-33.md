# MON-33 · Recalculer les seuls secteurs affectés et leurs bordures

Niveau 4 · MON.3 Régénération locale · [Index](../TRAVAUX_FORGE.md#mon) · [Action](../ACTIONS_FORGE.md#mon) · [Stratégie](../STRATEGIE_FORGE.md#mon)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Les secteurs intacts restent identiques et la jonction ne crée pas de marche.

## Contexte et prérequis

Des essais locaux couvrent le terrain et les placements. Une variante assistée a préservé une porte et une réplique. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [MON-32](MON-32.md) — Déplacer la rive préserve le personnage et le chemin verrouillés.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_project/src/zone_authoring/regeneration.rs](../../../crates/forge_project/src/zone_authoring/regeneration.rs)
- [crates/forge_world/src/cell_streaming.rs](../../../crates/forge_world/src/cell_streaming.rs)
- [crates/forge_world/src/terrain_lod.rs](../../../crates/forge_world/src/terrain_lod.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_project/src/zone_authoring/regeneration.rs`, `crates/forge_project/tests/zone_delta_archive.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [MON-31](MON-31.md), [MON-32](MON-32.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Identifier secteurs directement affectés et voisinage nécessaire au raccord. Invalider séparément géométrie, collision et données de trajet dérivées.
2. **Essai de référence.** Modifier un bord et comparer à une reconstruction complète sur copie. Relever secteurs reconstruits, temps et empreintes des secteurs intacts.
3. **Contre-épreuve.** Annuler un calcul en cours. Refuser toute réponse issue de l’ancienne révision.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver la recette en mètres, Y vertical, la graine et les identités des objets. Distinguer les documents des caches dérivés. Contrôler le diff des secteurs intacts, le trait annulé puis rétabli et le trajet dans le jeu installé.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/zone_delta_archive.rs](../../../crates/forge_project/tests/zone_delta_archive.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test zone_delta_archive
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [MON-34](MON-34.md).
