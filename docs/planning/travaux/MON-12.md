# MON-12 · Régler les brosses de hauteur, lissage et matériaux

Niveau 4 · MON.1 Du croquis au terrain · [Index](../TRAVAUX_FORGE.md#mon) · [Action](../ACTIONS_FORGE.md#mon) · [Stratégie](../STRATEGIE_FORGE.md#mon)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Un trait traversant deux secteurs reste continu et son annulation restaure les deux.

## Contexte et prérequis

Des essais locaux couvrent le terrain et les placements. Une variante assistée a préservé une porte et une réplique. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [MON-11](MON-11.md) — La distance entre deux repères correspond à la mesure dans le jeu.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_world/src/terrain_brush_stroke.rs](../../../crates/forge_world/src/terrain_brush_stroke.rs)
- [crates/forge_world/src/terrain_material_brush.rs](../../../crates/forge_world/src/terrain_material_brush.rs)
- [apps/forge_studio/src/authoring_brush.rs](../../../apps/forge_studio/src/authoring_brush.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_world/src/terrain_brush_stroke.rs`, `crates/forge_world/tests/terrain_brush.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Séparer aperçu et engagement du trait. Calculer rayon métrique, force, voisinage du lissage et poids des matériaux sur la frontière commune.
2. **Essai de référence.** Appliquer hauteur, lissage et peinture à cheval sur deux secteurs. Mesurer les deux bords puis annuler chaque trait.
3. **Contre-épreuve.** Interrompre le pointeur en cours de trait. Aucun demi-trait ne doit rester dans la recette.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Conserver la recette en mètres, Y vertical, la graine et les identités des objets. Distinguer les documents des caches dérivés. Contrôler le diff des secteurs intacts, le trait annulé puis rétabli et le trajet dans le jeu installé.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_world/tests/terrain_brush.rs](../../../crates/forge_world/tests/terrain_brush.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_world --test terrain_brush
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [MON-13](MON-13.md).
