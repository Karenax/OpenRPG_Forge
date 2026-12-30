# Gate 10 · Références de charge géométrique

Essais du 30 décembre 2026 sur la Radeon RX 7800 XT, en prévision des optimisations de la Gate 10. Les résultats décrivent deux parcours distincts et ne valent pas qualification.

- [Banc de rendu isolé](coffres/README.md) et [404 paliers](coffres/mesures.csv). Comparer les coûts de trois modèles de coffre à plusieurs distances.
- [Zone jouable de Tidewater](zone-coffres/README.md) et [37 paliers](zone-coffres/mesures.csv). Vérifier d’abord la cadence à vide, puis l’effet de la même charge avec terrain, végétation, eau, bâtiments, personnages, interface et collisions.
- [Grille de fabrication](budgets.md). Les densités proposées servent à préparer des variantes. Aucune variante réduite n’a servi aux mesures.

## Point de comparaison pour les optimisations

En 4K High, la référence Tidewater sans coffre atteint 52,97 ms au p95 pour 1 143 201 triangles retenus par la caméra. Le passage à 64 coffres atteint 54,11 ms pour 5 783 569 triangles. Le retour à vide atteint 53,43 ms. Rejouer ces trois états avec les mêmes paramètres et sans captures intermédiaires. Comparer les intervalles du jeu et les mesures GPU séparément. La cible de 60 images/s reste hors d’atteinte dès le premier palier.

## Entrées locales

Les captures originales restent dans `Preuves-et-analyses/gate10/coffres` et `Preuves-et-analyses/gate10/zone-coffres`. Les fichiers éditables, les GLB et le protocole de fabrication sont sous `E:/Test3D/coffre`. Le paquet de zone est conservé dans le cache de travail MOT-11. Vérifier les empreintes des fichiers avant une comparaison.

| Fichier | SHA-256 |
|---|---|
| three.glb | `0ef89455588c8cdb5a0f8bf7cb7284b52e49d2727e52803a4e1cf9232ebddefd` |
| blender.glb | `95cd171721abb3d0ec1bc096c70dd204da25f48b5c22c76094ab3805357868d8` |
| relief.glb | `51413ad6a2f14acbd75abeb4ddca8f3aebb8deb291ea9d0967ccca8fc5742489` |
| .build/tmp/mot11-tidewater-fixed-clock.orpmod | `9a51c5770f79e0c111fc5d02e27be2783eaaccc37b3460bae01eb797fcd63911` |

L’empreinte du paquet entier diffère de celle de l’archive de zone attendue par le runtime. Les deux identifiants sont conservés dans le [pilote du jeu](zone-coffres/run.ps1).
