# Revue anatomique du bestiaire filaire — Brumaille (v8)

12 décembre 2026. **Analyse seulement, rien n'est modifié sur OVH.** Référence : illustration d'origine `codex/assets/bestiary/brumaille-plate.webp`, conservée intégralement dans la fiche. Rendu évalué : script Canvas v8 approuvé et publié, empreinte SHA-256 `07d08e062ada81b309dc228d995938975c6f3ba7a12f162c004305726de9a30a`. Trois poses comparées : 0,00 s, 0,91 s et 2,74 s, de part et d'autre du mouvement d'aile. Le calque indique des repères 2D observés (pas de mesures 3D ni de modèle déduit).

## Diagnostic

| Priorité | Défaut constaté | Cause dans `assets/bestiaire.js` | Correction à valider avant réanimation |
|---|---|---|---|
| Bloquant | Aile au côté droit de l'image trop reculée ; elle semble surgir du dos au lieu de l'épaule. L'aile opposée a une liaison trop étroite. | Dans `dragon::wing` (657–684), racines définies à part, visuellement loin de la ligne des épaules. Les deux ailes sont peintes avant le tronc, puis leur zone de raccord disparaît en partie derrière lui. La bande de membrane près du flanc se termine sur des coordonnées indépendantes du corps. | Poser deux épaules distinctes dans un repère de trois quarts. Aile lointaine derrière le thorax ; aile proche et racine sur le flanc, avec leur véritable occultation. Racine, coude, poignet et attache basse de membrane dérivent de la même chaîne. |
| Bloquant | Pattes et griffes « à l'envers ». Les quatre pieds suivent tous le côté droit de la tête, alors que le corps et ses appuis sont orientés vers le premier plan. La paire lointaine se lit à peine. | `dragon::leg` (686–703) ajoute systématiquement `+9+7*i` à l'abscisse de chaque griffe. L'avant-plan est différencié principalement par couleur/épaisseur ; les contacts ont des profondeurs et des angles trop peu lisibles. | Dessiner une direction cheville → doigts **par patte**. Les antérieures et l'arrière éloignée avancent vers le premier plan/bas gauche ; l'arrière proche s'ouvre surtout vers l'avant du plan. Séparer visuellement les quatre contacts et empêcher les griffes de traverser le sol. |
| Important | La silhouette se lit de profil alors que tête, poitrine et hanches n'ont pas la même orientation dans l'illustration. | Le tronc est un volume symétrique allongé ; le cou et la tête se placent séparément (699–725). | Construire poitrine large et tournée vers le spectateur, bassin en retrait, tête tournée à droite indépendamment. Marquer profondeur par volumes, chevauchements et lignes fines, pas seulement intensité lumineuse. |
| Important | Queue très fine et courte à la lecture, sans l'extrémité en éventail qui se déploie au premier plan. | Une courbe avec extrémité oscillante et profil rapidement aminci (646–655), sans éventail terminal. | Partir du bassin, suivre une grande courbe au sol et conserver une pointe fournie en filaments de faible luminosité. |
| À revoir après la pose fixe | Les membranes s'étirent, mais le mouvement ne donne pas l'impression d'être propagé par l'épaule puis le poignet. | `root` et `elbow` fixes ; la position du `wrist` et les cibles bougent indépendamment. | Animer d'abord une respiration courte et des nervures à faible débattement. Si ouverture : faire partir l'arc de l'épaule, réorienter coude et poignet, puis déphaser les pointes. Les appuis ne bougent pas durant ce cycle. |

## Contrôle connexe (ciblé, pas nouvelle validation exhaustive)

- **Vouivre des salines** : le poignet lointain est projeté au niveau de la tête (environ [126,−83]) et la membrane recouvre la ligne du museau dans plusieurs poses. Rétablir l'épaule du tronc et laisser une ouverture lisible devant le cou en S. Le contrôle doit exiger deux pattes terrestres, pas copier le quadrupède.
- **Dragon des sources closes** : l'aile proche est rendue comme une boucle presque au milieu du dos ; préciser le repli le long du flanc et faire lire la queue au passage dans l'eau. Le helper `fauneLeg` donne un patron de pied commun : vérifier orientation par individu plutôt que corriger toutes les griffes dans un helper global.
- Les précédents tests confirmaient la lecture, le mouvement et les 51 routes ; **ils ne qualifiaient pas l'anatomie**. Une variation de pixels ne vaut pas une animation juste.

## Critères de la prochaine retouche

1. **Pose immobile à valider en premier**, sans lumière excessive : deux racines d'aile, quatre contacts au sol, sens des doigts, trois quarts du poitrail, queue à l'extérieur des pattes. Tracer les attaches au-dessus de la référence et du filaire.
2. **Même squelette pour les poses** repos / ouverture / retour : pas de racine flottante, torsion arbitraire, patte miroir ou glissement de pied. Mesurer les points fixes, contrôler l'intersection des membres et revoir la lecture sur petit écran.
3. **Remettre le filaire lumineux, puis les particules**, en conservant la charte ; aucune photo animée et aucun remplacement de l'illustration. Faire approuver un court aperçu de Brumaille avant déploiement, puis appliquer le même protocole aux autres créatures qui le nécessitent.

## Reprise v9 (prévisualisation)

La correction reprend uniquement le dessin de Brumaille. Les deux ailes et les pattes antérieures référencent la même paire d'épaules projetées ; la matrice de la silhouette reste fixe pendant le cycle. Les quatre contacts de patte sont indépendants du temps, les griffes suivent quatre vecteurs propres, et la queue repart de la hanche vers un éventail bas. Contrôle visuel à cinq instants, lecture/pause sur ordinateur et mobile. Le script de la version v8 a été comparé en excluant uniquement la fonction dragon : tout le reste est identique. Aucun changement sur OVH à ce stade.
