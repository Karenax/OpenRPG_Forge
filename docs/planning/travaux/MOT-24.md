# MOT-24 · Ajuster ombres, transparence, effets volumétriques et eau selon le profil

Niveau 4 · MOT.2 Déplacement et mémoire · [Index](../TRAVAUX_FORGE.md#mot) · [Action](../ACTIONS_FORGE.md#mot) · [Stratégie](../STRATEGIE_FORGE.md#mot)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Chaque compromis indique le coût gagné et la différence visuelle constatée.

## Contexte et prérequis

Le chargement progressif, les niveaux de détail groupés et quatre profils graphiques ont été exercés sur des parcours Windows. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [MOT-23](MOT-23.md) — Les détails proches reviennent sans disparition brutale ni perte de collision.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE7_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE7_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [crates/forge_engine/src/shadow_quality.rs](../../../crates/forge_engine/src/shadow_quality.rs)
- [crates/forge_engine/src/post_process_quality.rs](../../../crates/forge_engine/src/post_process_quality.rs)
- [crates/forge_project/src/quality.rs](../../../crates/forge_project/src/quality.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_engine/src/shadow_quality.rs`, `crates/forge_engine/tests/terrain_shadow_rectangular_gpu.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Isoler le coût de chaque effet par profil et vérifier le réglage effectif de l’eau, des ombres, des transparences et des effets atmosphériques.
2. **Essai de référence.** Comparer chaque effet seul puis le profil complet sur un rivage éclairé et un sous-bois. Mesurer le gain et noter l’écart visible.
3. **Contre-épreuve.** Revenir au profil initial doit rétablir les effets sans redémarrage caché ni artefact persistant.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Sur matériel, pilote, scène et réglages identiques, distinguer démarrage à froid et régime stabilisé. Conserver nombre d’images, moyenne, p95 des durées et 1 % low. Séparer profils demandés et obtenus. Capturer plans fixes et parcours en mouvement pour la revue humaine.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_engine/src/shadow_quality.rs](../../../crates/forge_engine/src/shadow_quality.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_engine --lib shadow_quality::
```

Le contrôle graphique complémentaire [crates/forge_engine/tests/terrain_shadow_rectangular_gpu.rs](../../../crates/forge_engine/tests/terrain_shadow_rectangular_gpu.rs) est ignoré par défaut. Vérifier le matériel et les ressources indiqués dans le fichier avant de le sélectionner explicitement. Il ne couvre pas seul le trajet demandé.

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [MOT-31](MOT-31.md).
