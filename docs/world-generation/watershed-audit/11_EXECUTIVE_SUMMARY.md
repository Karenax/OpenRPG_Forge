# 11 · Synthèse exécutive

**Réponse : oui, OpenRPG a déjà un générateur de cartes.** Sa bonne évolution est de compléter son amont (relief, drainage et distribution cohérente), pas de remplacer son moteur ou de porter le pipeline de film de [Watershed](https://github.com/Leonxlnx/watershed/tree/f1afc12a1aacd85200a0aad4ea0c6aa70ed668bb).

## Les décisions qui changent le projet

1. **Distinguer 512 m du reste de Forge.** Le plan historique est fixé à 512×512 m avec pas 2 m. Le terrain échantillonné, WorldSketch, la résidence terrain et les modules natifs ont leurs propres contrats, preuves et bornes. Aucun seuil de taille théorique n’équivaut à une carte jouable qualifiée.
2. **Watershed est excellent pour donner à chaque lieu une identité.** Relief, vallées, végétation, eaux et lumière ont été composés ensemble. Alps dispose d’un précalcul de relief plus avancé que les autres scènes ; Winter précalcule un courant autour de ses roches ; Cove et Reef montrent la même géographie ; Dusk est une composition d’îles et forêt. Il n’existe pas de générateur assemblant quatre biomes à partir d’une seed générale.
3. **Forge a déjà les bons socles pour le jeu.** WorldSketch, lit et masques, édition, profils d’eau, terrain échantillonné, végétation, moteur commun, données de module et collisions. Les capacités et leurs niveaux de maturité sont recensés dans [02](02_OPENRPG_CURRENT_CAPABILITIES.md). Il manque surtout la cohérence automatique entre couches et sa qualification avec des retouches.
4. **Démarrer sur Winter, sans copier.** Une petite vallée originale peut réemployer le lit et les règles existants ; le premier prototype doit démontrer berges, végétation, traversée, sauvegarde et export. Ajouter ensuite en Rust un drainage explicable produisant des splines natives et des règles humidité/pente/altitude. Faire Alps quand l’amélioration du relief peut être testée depuis le sol. Puis Cove et Dusk sur le rendu d’eau commun existant.
5. **Pas de réutilisation directe ni de promesse de FPS.** Aucune licence générale de réutilisation trouvée pour le dépôt audité. Les mesures du film hors ligne et les essais historiques Forge ne qualifient pas un monde libre sur RTX 4080. Proposer 1440p/60 comme cible à mesurer et définir clairement chargements, VRAM, flux et 1% bas.

## Où lire selon la décision

- Prises, sources, algorithmes et inventaire : [01](01_WATERSHED_TECHNICAL_AUDIT.md).
- Architecture en service et écarts : [02](02_OPENRPG_CURRENT_CAPABILITIES.md), [03](03_FEATURE_COMPARISON_MATRIX.md), [05](05_TARGET_GENERATION_ARCHITECTURE.md).
- Recettes et reproduction : [04](04_MAP_REPRODUCTION_ANALYSIS.md), [06](06_STUDIO_INTEGRATION.md).
- Conditions de performance et droits : [07](07_PERFORMANCE_ANALYSIS.md), [08](08_LICENSE_AND_PROVENANCE.md), [09](09_ALTERNATIVE_TECHNIQUES.md).
- Priorités, tests et retour arrière : [10](10_IMPLEMENTATION_ROADMAP.md).

**Périmètre réalisé :** audit statique avec comparaison des versions de production ; aucun film rendu, aucun benchmark du moteur ou prototype d’intégration, aucune copie de code/asset, aucun changement de format, de moteur, de Studio ou de carte. L’autorisation demandée ensuite concerne les lots, pas la validation d’un résultat que l’on n’a pas encore mesuré.

## Résultat des deux revues indépendantes

- **Technique :** identification distincte du plan fixe, du raster importé et du profil source ; correction de la convention des centres texels (pas de décalage systématique) ; vérification du diff Cove/Reef et des shaders par suffixe ; cadence serveur 60 Hz conservée comme baseline existante, pas comme nouveau résultat.
- **Architecturale et contradictoire :** Winter d’abord pour la validation du produit, Cove éventuellement pour l’image ; le drainage est optionnel après preuve d’un manque ; les raccords et collisions de deux zones sont un préalable à la grande échelle ; pas de rebasage automatique des retouches ni de qualification par une belle image seule.
