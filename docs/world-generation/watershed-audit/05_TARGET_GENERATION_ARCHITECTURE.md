# 05 · Architecture cible du générateur

**Statut : proposition avant validation.** Étendre le générateur et les propriétaires existants plutôt que créer un deuxième chemin. Ni Python, ni OpenGL, ni code/données de Watershed dans Forge. Voir [état actuel](02_OPENRPG_CURRENT_CAPABILITIES.md) et [lotissement](10_IMPLEMENTATION_ROADMAP.md).

## Décision proposée

1. **Commencer par WorldSketch/régénération existante**, avec une recette enrichie et des préréglages natifs. Au premier lot, rester sur une zone qualifiée et sur ses contrats actuels. Augmenter la surface ensuite au moyen de zones bornées et du streaming existant, non en relevant une borne globale.
2. **Séparer trois géographies** : relief de composition basse résolution, terrain de jeu échantillonné et collision déterministe, décor lointain rendu. Un décor n’agrandit pas l’espace navigable. Éviter la grille monolithique : 100 km² à 1 m ≈ 100 M échantillons, environ 381 Mio pour un unique champ f32, sans masques, sommets ni GPU.
3. **Séparer recette, base matérialisée et retouches**. La recette explique et régénère ; un module distribué doit ouvrir ses données figées sans recalcul automatique. Conserver stabilité des IDs, variantes et overrides sur la portion non affectée. Aucun changement de format dans cet audit.

## Répartition

| Couche | Propriétaire proposé | Entrée → sortie | Règle importante |
|---|---|---|---|
| Intention | `forge_project` / WorldSketch et auteur existant | unités SI, bornes, seed, préréglage, zones et exclusions → job borné | RecipeVersion + hash des références ; paramètres et provenance visibles |
| Macrorelief | `forge_world` | zones, altitude min/max, style, courbes crête/vallée, contraintes → relief basse fréquence et limites communes | géologie stylisée par familles de roche/résistance, pas simulation géologique lourde |
| Drainage | `forge_world` | relief macro, exutoires/sinks autorisés, précipitations (pondération) → directions, accumulation, bassins, graphe | remplir ou ouvrir les dépressions selon règle ; identifier cuvettes fermées explicitement |
| Hydrologie | `forge_world` → `forge_project` | graphe + lacs/niveau marin + contraintes → profils/splines natifs éditables, largeur, cote et pente | le graphe est candidat ; réemployer carving du WorldSketch et protéger ponts, routes et verrous |
| Microrelief | `forge_world` / outil auteur | lit figé, résistance, roche/talus, niveaux → érosion bornée locale, sédiments et masque d’exposition | calcul avant jeu ; si une retouche change le réseau, proposer nouveau tracé, ne pas l’appliquer implicitement |
| Biomes/matériaux | projet + terrain existant | humidité, température, précipitations, altitude, pente/exposition, sol/eau → champs et transition | règles continues avec priorité explicite ; peinture manuelle prioritaire ; limiter couches GPU |
| Répartition | recette/placements de végétation et assets existants | biome, densité, familles, masque pente/route/marais → instances stables, rochers, landmarks | une graine dérivée par couche / cellule / espèce avec version stable, puis candidates filtrés |
| Jeu | moteur commun / runtime | hauteurs/collision + transports/objets natifs → chunks, LOD existants, collisions et données de navigation séparées par cellule | ne jamais inférer autorité/collision depuis un shader ; vérifier apparitions, traversée et navigation réelle |
| Distribution | `forge_assets` + paquet module | données de zone + pins/blobs/ressources admises → paquet fermé | pas de dépendance à Watershed, au poste auteur, à Blender ou au préfixe d’une carte |

Chemins à suivre : `docs/world-generation/README.md`, ADR-0008, ADR-0053, ADR-0054 ; `crates/forge_world/src/terrain_generation/mod.rs` (contrat v1), `crates/forge_project/src/zone_authoring/regeneration.rs`, `crates/forge_engine/src/source_terrain/` et `streamed_terrain.rs`.

## Déterminisme et raccords

- Ordre stable des entrées/graphes, coordonnées mondiales entières pour l’identifiant de cellule, pas de hash standard susceptible de changer ; vecteurs tests sur seeds, orientations et bords. Pas de promesse de bit à bit inter-GPU sur flottants : exécuter le noyau autoritaire en Rust CPU ou publier ses blobs figés ; un accélérateur GPU ne remplace la référence qu’après qualification.
- Réseau global basse résolution puis résolution locale par zone avec **halo** (marge de calcul) et conditions de bord partagées. Le drainage dépend de l’amont : ne pas lancer du D8 indépendamment dans chaque tuile. En cas d’égalité, règle de départage déterministe. Réutiliser la bordure pour collisions/terrain et n’afficher qu’un propriétaire d’instance sur la limite.
- Goulets possibles : halo imposé trop petit, cuvette artificielle, chemin humain coupé, végétation répétitive, quantification excessive visible. Tests : conservation de l’écoulement aux frontières, différence de hauteurs, raccord de niveaux, accès aux objectifs et contrôle des budgets.
- Les couches préservent les retouches : nouveau plan à côté de la version active, diff, conflits ciblés, promotion atomique. Un cache perdu ne doit jamais recréer à la place du monde distribué ou réattribuer ses IDs.

## Compromis

Pour Winter en premier, un profil de lit et des masques cohérents valent mieux qu’un solveur hydraulique complet. Pour Alps, tester deux signatures de relief et une coupe jusqu’au lac avant d’acheter le coût de l’érosion hydraulique. Pour Cove/Dusk, réutiliser l’optique native ; un graphe régional et un niveau marin suffisent avant une simulation littorale. Climat détaillé, HLOD à très grande distance et calcul distribué restent conditionnés par les preuves.
