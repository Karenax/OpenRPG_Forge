# Tidewater · Charge géométrique dans le jeu natif

## Résultat

**Aucun plafond à 60 images/s validé dans cette zone.** Le palier sans coffre dépasse déjà 16,67 ms au p95, même en 1080p Low. Le passage 4K High sans capture intermédiaire confirme que l'ajout de 64 coffres (4 640 368 triangles) fait passer la sélection caméra de 1 143 201 à 5 783 569 triangles. Le temps moyen passe de 43,81 à 46,70 ms et le p95 de 52,97 à 54,11 ms. Les 120 observations de chaque palier sont disponibles, avec simulation active. À 96 coffres en 1080p Low, le moteur a retenu 8 193 953 triangles pour la caméra, avec un p95 de 52,23 ms.

Ces quantités sont des charges essayées. L'objectif de 1,5 million d'accessoires proposé dans le banc isolé ne doit pas servir de plafond validé pour le jeu. Le premier jalon est de ramener la zone sans charge ajoutée sous la cible de cadence. Il faut ensuite rejouer la même progression.

## Configuration

- Zone Tidewater e620dd19-ead9-5913-a6d6-0f93109148c0, archive locale MOT-11 à horloge fixe, tête 6ecb995fed80a64fcd65cd86a7e06f2dd602b9b88d24bafe27e3cfde6ae9de4a. Module admis par le runtime, cache partagé et sauvegarde isolée. Aucun changement de la zone source, de l'installation ou des sauvegardes joueur.
- Position de départ (40, 4,5843, −115), vue à la troisième personne depuis l'étal. 55 tuiles terrain actives, bâtiments et objets du village, végétation source avec 538 988 triangles sélectionnés, eau, ombres, interface, simulation et collisions. Les personnages de cette révision sont des capsules de jeu. Aucun personnage détaillé animé n'a été ajouté. Le joueur reste immobile.
- Les trois modèles originaux sont instanciés à tour de rôle. Les racines de scène GLB sont temporaires. Chaque coffre reçoit une collision fixe Rapier, posée par lancer de rayon vertical. Aucune hauteur de secours utilisée. Les coffres sont fermés et ne reçoivent pas de commande d'inventaire. La population passe de 459 à 523 colliders lors du contrôle 4K à 64 coffres, puis revient à 459.
- Windows, Radeon RX 7800 XT confirmée par le filtre du projet et le périphérique créé, Vulkan, pilote AMD 26.12.1. Compilation de développement avec optimisation et symboles de ligne. Des compilations concurrentes ont eu lieu. Le journal signale un double préenregistrement GLB et quelques messages de lecture GPU lors de la fermeture. Le jeu a terminé les essais. Aucun verdict de distribution.

## Lecture des chiffres

| Configuration | Coffres | Triangles caméra | Moyenne ms | p95 ms | 1 % bas i/s |
|---|---:|---:|---:|---:|---:|
| 1080p Low | 0 | 1 143 201 | 33,94 | 41,60 | 20,35 |
| 1080p Low | 96 | 8 193 953 | 42,39 | 52,23 | 15,51 |
| 1080p High | 0 | 1 143 201 | 39,16 | 46,22 | 19,87 |
| 1080p High | 64 | 5 782 545 | 49,69 | 105,23 | 8,47 |
| 1440p High | 0 | 1 143 201 | 37,32 | 44,10 | 22,04 |
| 1440p High | 64 | 5 782 545 | 46,05 | 55,09 | 17,28 |
| 4K High sans capture intermédiaire | 0 | 1 143 201 | 43,81 | 52,97 | 17,24 |
| 4K High sans capture intermédiaire | 32 | 3 406 029 | 45,80 | 55,84 | 16,56 |
| 4K High sans capture intermédiaire | 64 | 5 783 569 | 46,70 | 54,11 | 16,30 |
| 4K High sans capture intermédiaire | Retour à 0 | 1 143 201 | 43,89 | 53,43 | 17,78 |

La première montée 4K a présenté une interruption de la projection juste après une capture intermédiaire. Au palier 64 de la série 1080p High, 14 observations sur 80 sont indisponibles. Elles restent dans le calcul et invalident le palier. Le contrôle 4K sans captures intermédiaires conserve une disponibilité complète sur les fenêtres mesurées. Le lien causal entre capture et interruption reste à confirmer.

Le binaire natif existant, sans ajout de coffres ni sonde de géométrie, a également échoué au seuil sur les images 260 à 609. En 1080p High, la moyenne était de 47,17 ms et le p95 de 59,21 ms. En 4K High, la moyenne était de 37,98 ms et le p95 de 50,40 ms. Les écarts entre passages ne constituent pas une mesure de coût par résolution.

- Les intervalles sont ceux de la boucle du jeu, avec préparation et ordonnancement. La cible est un p95 ≤ 16,667 ms, un 1 % bas ≥ 50 i/s et aucune indisponibilité. Les 40 premières images de chaque palier sont écartées. Le centième lent est arrondi au nombre supérieur d'images. Chaque palier garde 60, 80 ou 120 observations.
- La sélection caméra est le nombre médian de triangles des Mesh3d retenus par la visibilité de la caméra principale, relevé toutes les 10 images. Elle inclut les objets occultés derrière d'autres. Elle ne compte pas les primitives procédurales hors Mesh3d. Les ombres et prépasses ne sont pas ajoutées une seconde fois.
- Les colonnes GPU d'entrée et de sortie sont les compteurs Vulkan d'invocations du clipper et de primitives après découpage, additionnés sur les passes principales opaque, transmissive et transparente. Elles comptent le travail des passes et peuvent compter plusieurs fois une surface. En 4K avec 64 coffres, 5 607 569 primitives entrent dans ces passes, contre 967 201 sans coffre. Le temps médian de la portée GPU caméra passe de 16,04 à 18,61 ms. La prépasse et l'ombre des objets ont leurs propres colonnes. Aucune mesure du nombre de triangles effectivement visibles pixel par pixel ou de la latence de présentation.

## Fichiers et reprise

[Mesures des 37 paliers](mesures.csv) · [Vue de référence](../../../../Preuves-et-analyses/gate10/zone-coffres/1440-high-0.png) · [32 coffres en 1440p](../../../../Preuves-et-analyses/gate10/zone-coffres/1440-high-32.png) · [64 coffres en 4K](../../../../Preuves-et-analyses/gate10/zone-coffres/4k-high-64.png) · [64 coffres en 1080p Low](../../../../Preuves-et-analyses/gate10/zone-coffres/1080-low-64.png)

La sonde [zone.rs](zone.rs) a été branchée temporairement dans module_app de scene.rs. Les trois insertions ont été retirées après compilation. Pour reproduire le banc, ajouter le module avec le chemin relatif ../../../../docs/evidence/gate10/zone-coffres/zone.rs, appeler zone_bench::register(&mut app) avant DefaultPlugins et zone_bench::install(&mut app) après leur ajout. Compiler forge_runtime avec --no-default-features --features module-game --lib dans le cache commun, puis lier [main.rs](main.rs) à cette bibliothèque pour obtenir .build/tmp/zone-coffres/zone.exe. Le [pilote PowerShell](run.ps1) réutilise le paquet MOT-11 et les modèles dans E:/Test3D/coffre. Le [calcul](analyse.py) prend les dossiers de passages en arguments.

Contrôle 4K utilisé : `pwsh -NoProfile -File docs/evidence/gate10/zone-coffres/run.ps1 -Tag repeat4k -Width 3840 -Frames 1390 -Period 160 -Levels 0,8,24,32,64,0 -NoShots`.
