# ADR-0100 · Vue Vulkan intégrée au Studio Windows

30 décembre 2026 · Expérimentation locale en préparation de la Gate 10.

## Contexte

Le Studio doit ouvrir la carte en cours avec le rendu Bevy sur Vulkan, préserver les retouches, l’annulation et l’accès à WebGPU. L’hôte Tauri et la présentation Leptos restent en place.

## Décision

Le [composant Windows](../../apps/forge_studio/src/native_vulkan/README.md) héberge une surface enfant pendant la session. Le moteur commun utilise wgpu avec Vulkan. Le processus enfant travaille sur une archive temporaire liée à l’empreinte de la carte. Il peut proposer une correction de zone à l’hôte qui conserve l’autorité sur l’aperçu, l’application et la sauvegarde. Aucun format de projet supplémentaire n’est introduit.

## Conséquences

La séparation permet de rouvrir le Studio WebGPU après la fin de la session et de réutiliser le composant compilé. Elle impose de gérer le rattachement de la fenêtre, la fermeture, les conflits de révision et la disponibilité du composant. Le [contrôle local](../planning/GATE10_PREPARATION.md) couvre séparément la surface enfant et les commandes de l’hôte. Le parcours Tauri réel, le conditionnement et la qualification des performances restent ouverts. Cette décision ne change aucun verdict de gate.
