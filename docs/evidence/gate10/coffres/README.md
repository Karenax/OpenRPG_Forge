# Banc de charge des coffres · 30 décembre 2026

## Décision proposée

Pour le banc isolé, la proposition initiale était de partir de **1,5 million de triangles placés pour les accessoires proches**, avec alerte de revue vers **1,76 million** dans le cadrage dense testé. Ce point de départ laisse une marge pour le reste de la scène. Le [contrôle dans Tidewater](../zone-coffres/README.md) a montré que la zone dépasse déjà le seuil sans coffre. Les cibles de fabrication ont été doublées dans [la grille](../budgets.md). Aucun niveau réduit n'intervient dans le banc.

## Résultat à hauteur du joueur

Le placement alterne les GLB d'origine Three.js (13 312 triangles, 7 primitives), Blender (46 156, 8) et bas-relief (160 868, 11). Les coffres sont fermés, sans animation, dans une grille de pas 1,25 × 1,15 m. La caméra est à 1,70 m du sol, à 7 m du centre, avec un déplacement latéral. Les nombres sont ceux des modèles placés, avant élimination des surfaces hors champ et des faces arrière. Une partie des objets peut sortir du cadre.

| Résolution | Plus grand palier passé deux fois avec Forge | Triangles placés | Pire p95 du palier | Plus faible 1 % bas | Palier suivant |
|---|---:|---:|---:|---:|---:|
| 1920 × 1080 | 24 | 1 762 688 | 14,310 ms | 53,10 i/s | 32, un passage à 17,037 ms |
| 2560 × 1440 | 64 | 4 640 368 | 15,162 ms | 64,68 i/s | 64 est le maximum testé |
| 3840 × 2160 | 24 | 1 762 688 | 14,716 ms | 62,20 i/s | 32, un passage à 16,668 ms |

À 32 coffres, le seuil de 16,667 ms est franchi de très peu en 4K. À 40, les deux passages Forge 4K dépassent le seuil avec 17,014 et 17,472 ms. À 64, le p95 atteint 19,781 ms en 4K. L'écart entre résolutions indique une variabilité de la charge du poste. Les séries se sont succédé avec d'autres compilations en cours. Les chiffres ne permettent pas d'attribuer ces écarts à la résolution seule.

[32 coffres en 4K](../../../../Preuves-et-analyses/gate10/coffres/3840-joueur-32.png) · [64 coffres en 4K](../../../../Preuves-et-analyses/gate10/coffres/3840-joueur-64.png)

## Vue haute, caméra à 58 m

Le banc a recherché les paliers par lots croissants puis par dichotomie. Les colonnes indiquent le plus grand effectif passé au moins deux fois, avec succès à chaque essai du même effectif. Un incident ponctuel peut arrêter une recherche, même à faible charge. Les maxima sont des observations locales. Ils ne constituent pas une courbe monotone.

| Résolution | Three.js | Blender | Bas-relief | Mélange |
|---|---:|---:|---:|---:|
| 1080p | 799 | 274 | 119 | 58 |
| 1440p | 400 | 332 | 64 | 265 |
| 4K | 699 | 382 | 129 | 144 |

Les essais en 1080p à [799 Three.js](../../../../Preuves-et-analyses/gate10/coffres/1920-three-799.png), [274 Blender](../../../../Preuves-et-analyses/gate10/coffres/1920-blender-274.png) et [119 bas-relief](../../../../Preuves-et-analyses/gate10/coffres/1920-relief-119.png) représentent respectivement 10,64, 12,65 et 19,14 millions de triangles placés. Le modèle Three.js multiplie les entités de rendu par rapport au bas-relief à nombre de triangles égal. Le contraste entre ces trois cas montre l'intérêt de suivre les primitives, les instances et la taille à l'écran en plus du nombre de triangles.

## Méthode et limites

[Banc Rust](../../../../crates/forge_engine/examples/banc_coffres.rs) · [Lancement](run.ps1) · [404 paliers mesurés](mesures.csv) · [Synthèse](resultats.py)

- Branche Rust, checkout partagé en évolution. Bevy 0.19.1, wgpu, Vulkan, Radeon RX 7800 XT confirmée par le filtre du projet et le périphérique créé, pilote AMD 26.12.1. Rendu hors écran à résolution native, sans MSAA, plan de sol, lumière directionnelle avec ombres. Aucun changement de projet, de Vault ou de données de jeu.
- Le banc charge les GLB par le plugin SourceFragmentPlugin de Forge, instancie les scènes Bevy et contrôle le nombre de Mesh3d. Le journal signale un double préenregistrement GLB. Les fichiers ont été chargés et les images inspectées. Les séries sans suffixe et repeat utilisent la bibliothèque Forge compilée dans le cache partagé. Les séries forge à hauteur du joueur utilisent une nouvelle compilation de Forge après renouvellement des dépendances du cache. Les séries confirm et joueur constituent un contrôle distinct avec le chargeur Bevy standard. Les comparaisons de plafonds excluent ce contrôle.
- Chaque palier comprend 30 images de chauffe et 100 images mesurées. Mesure du temps d'App::update jusqu'à la fin des commandes GPU, mode de rendu sans pipeline parallèle. Le seuil proposé est p95 ≤ 1 000/60 ms et moyenne du centième le plus lent ≥ 50 i/s. Avec 100 images, ce dernier indicateur correspond à l'image la plus lente. Captures hors mesure. Les temps ne sont ni des temps GPU purs ni une mesure de présentation sur écran.
- L'étude porte sur le chemin de chargement et de rendu 3D. Le [banc Tidewater](../zone-coffres/README.md) mesure la charge dans le jeu. Les résultats isolés servent à choisir les paliers, sans fixer de plafond pour une zone jouable.

## Rejouer

Depuis la racine du checkout, avec les outils MSVC et le cache Cargo du projet, compiler avec `cargo build --offline --locked -p forge_engine --features qualification --example banc_coffres`. Lancer `pwsh -NoProfile -File docs/evidence/gate10/coffres/run.ps1 -Width 3840 -Joueur` pour la vue basse, ou omettre `-Joueur` pour la vue haute. Le script réutilise les trois GLB de E:/Test3D/coffre et écrit les captures dans .build/tmp/banc-coffres. Le contrôle Bevy seul se lance avec `-BevySeul`. Les timings dépendent du profil de compilation et de la charge du poste.
