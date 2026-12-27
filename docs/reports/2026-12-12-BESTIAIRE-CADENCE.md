# Bestiaire OpenRPG Forge : correction de cadence v11

Prévisualisation locale. Les dessins, coordonnées d’animation, palettes, textes et illustrations des 51 créatures sont conservés. Une revue technique a été lancée avec GPT‑6.3‑Astra / Ultra ; le service confirme les paramètres de lancement, pas la télémétrie du modèle servi.

## Reproduction et mesures

Edge automatisé sur le PC de recette. Cadence d’émission Canvas (et rappels du navigateur), pas une mesure de la fréquence réellement présentée à l’écran. Plein écran : 1740×1010 CSS, DPR 2, bouton du site. Charge : limitation CPU simulée ×3. Les nombres sont propres à ces tests et non une garantie de 60 images/s sur tous les appareils.

| Cas | V10 | V11 | Note |
|---|---:|---:|---|
| brumaille plein écran | 6.7 | 60.1 | Raster 2400×1393 → 1245×723 ; 13 → 0 intervalles >50 ms. |
| saule-des-voix plein écran | 6.9 | 58.6 | Raster 2400×1393 → 1245×723 ; 13 → 0 intervalles >50 ms. |
| Saule CPU ralenti | 17.7 | 48.8 | 0 intervalles >50 ms en v11. |

Écran ordinaire 1440×900 : **51 fiches mesurées**, 51/51 à 57 dessins/s ou plus pendant les brefs relevés, médiane 60.0, min 57.6, max 60.2.

## Correctifs strictement techniques

- Limite en pixels de la surface dessinée, ajustée en cas de charge soutenue. La taille affichée et les positions des traits ne changent pas. Les halos diffus ne sont recalculés qu’au besoin ; le filaire net continue à être recalculé à la cadence de rendu.
- Échéance de dessin régulière pour viser 60 appels/s, sans re-rendu dans le même rappel en cas d’ajustement du budget.
- Saule : les gabarits exacts des feuilles ne sont plus reconstruits à chaque trame. Leur tracé et le placement de leurs particules sont réutilisés ; le palier le plus bas précompose la même tuile de taille réduite.
- L’accueil, le journal et les fichiers d’illustration restent hors lot. La v10 publique est conservée jusqu’à validation de publication.

SHA-256 du script testé : `6b28309f71d2acc0df12af0c262db31ba04466d1024ac8cc7940c99ea809df7a`.
