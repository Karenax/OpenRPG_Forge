# Cibles géométriques proposées pour OpenRPG Forge

Grille de fabrication à vérifier en scène. Le [banc Tidewater](zone-coffres/README.md) montre que la zone de référence dépasse le seuil de cadence sans accessoires ajoutés. Les fourchettes concernent les triangles du modèle de jeu, toutes pièces comprises, hors collision. Elles servent à déclencher une revue de l'objet et de son usage.

## Objets rigides

Mesurer les dimensions en mètres dans les axes locaux du modèle, à l'échelle de jeu et en position fermée pour un objet articulé. Utiliser la surface de sa boîte englobante S = 2 × (largeur × hauteur + largeur × profondeur + hauteur × profondeur). Cette référence reste stable quand on ajoute des détails au maillage. Pour les objets très ajourés, les câbles, les ensembles espacés et les objets très plats, privilégier la silhouette, la longueur ou la surface utile.

| Famille | LOD 0, triangles par m² d'enveloppe | Exemple |
|---|---:|---|
| Volume simple, caisse, bloc, étagère | 400 à 1 600 | Caisse de 1 × 1 × 1 m, 2 400 à 9 600 triangles |
| Mobilier et accessoires ouvragés | 6 000 à 8 000 | Coffre de 1,03 × 0,65 × 0,65 m, environ 21 100 à 28 200 triangles |
| Petit objet ajouré examiné en main | 16 000 à 40 000 | Lanterne de 24 × 44 × 21 cm, environ 8 000 à 20 000 triangles |

Pour les objets ouvragés, commencer à 25–35 % du LOD 0 en LOD 1 et 5–10 % en LOD 2. Conserver les pivots, la silhouette et les pièces mobiles. Pour le coffre, tester 24 000, 8 000 puis 1 600 triangles. Adapter les seuils au nombre de pixels occupés à l'écran. Vérifier la transition en mouvement et sous les ombres.

## Surfaces étendues

| Surface de référence | Cible de départ | Exemple |
|---|---:|---|
| Terrain, m² au sol | 4 à 16 triangles/m² | Grille de 0,707 à 0,354 m de pas, deux triangles par cellule |
| Relief proche, m² au sol | 16 à 64 triangles/m² | Pas de 0,354 à 0,177 m sur les zones accidentées |
| Façade modulaire, m² de face | 100 à 400 triangles/m² | Façade de 10 × 4 m, 4 000 à 16 000 triangles, ouvertures et encadrements compris |
| Mur plan sans relief | 2 triangles par rectangle | Une face plane de 10 × 4 m peut tenir en deux triangles |

Pour une grille régulière, densité = 2 / pas². Pour une façade, compter la surface projetée de la face extérieure, sans multiplier par l'épaisseur. Compter séparément les accessoires rapportés. Les personnages, la végétation et les structures ajourées demandent une évaluation par silhouette, animation et couverture à l'écran.

## Mesures des GLB locaux

Les surfaces de maillage ci-dessous additionnent les faces internes et externes, y compris les faces cachées. Le volume est celui de la boîte englobante, en position fermée. Lecture avec trimesh 4.10.1, transformations de scène appliquées.

| Fichier | Triangles | Surface maillée | Volume d'enveloppe | Triangles/m² maillé | Triangles/m³ d'enveloppe |
|---|---:|---:|---:|---:|---:|
| three.glb | 13 312 | 7,439 m² | 0,439 m³ | 1 790 | 30 302 |
| blender.glb | 46 156 | 7,458 m² | 0,414 m³ | 6 189 | 111 394 |
| relief.glb | 160 868 | 8,594 m² | 0,414 m³ | 18 720 | 388 241 |
| lanterne-threejs.glb | 15 268 | 0,569 m² | 0,022 m³ | 26 851 | 683 338 |

## Validation dans Forge

Mesurer une scène de référence, puis la même scène avec 50 objets répartis entre les trois LOD. Relever les triangles visibles par passe, les instances, les primitives, les temps CPU et GPU, la mémoire, le p95 et le 1 % low. Comparer les mêmes caméras en 1080p, 1440p et 4K sur la RX 7800 XT, ombres actives. Une scène de 50 objets avec 5 modèles à 24 000 triangles, 15 à 8 000 et 30 à 1 600 représente 288 000 triangles géométriques avant les passes supplémentaires.

Références locales : [terrain Tidewater](../tidewater/2026-09-24-raster-document.md) et [protocole Gate 10](../../../Preuves-et-analyses/gate10/ANALYSE_3D_20261229.md).
