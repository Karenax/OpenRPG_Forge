# ADR-0096 — Repères de main et de poignée pour l’observation des portes

Le 28 décembre 2026, sur la branche Rust, les extensions nécessaires à la campagne des 154 sont autorisées avec conservation des données. Cette décision porte sur le contrat et son usage en qualification. Les mesures de pose et l’appréciation visuelle restent à établir.

## Besoin

Un geste peut autoriser l’ouverture d’une porte au bon instant sans que la main atteigne sa poignée à l’écran. Pour mesurer cet écart sur le joueur et les répliques des autres sièges, le jeu a besoin de deux points de repère dont la provenance soit vérifiable.

## Contrat et reprise

Une liaison visuelle peut porter un `contact_anchor` version 1. Pour la main, l’auteur donne le chemin d’une articulation du squelette et un décalage local en mètres. Pour la poignée, il donne la position dans le repère du corps de porte. Chaque coordonnée doit être finie et comprise entre −10 et 10 m. Un chemin comprend de un à seize noms non vides, chacun limité à 128 octets. Un personnage doit déjà avoir une animation d’interaction. Seule une porte accepte une poignée.

Le Studio utilise la commande de modification des liaisons et son aperçu. L’auteur peut retirer le repère, annuler, rétablir, sauvegarder et rouvrir. Une substitution de modèle exige une vérification des attaches. L’identité de la ressource et son empreinte restent nécessaires.

Le champ est omis s’il est absent. Les documents historiques conservent leur représentation. Un module qui l’utilise requiert l’API 29. Le calcul du minimum couvre le modèle courant et les modifications réversibles conservées. Les lecteurs refusent les déclarations incohérentes, y compris un champ nul explicite présenté sous une version antérieure. Le format réseau ne change pas.

## Observation

La qualification peut activer `FORGE_GAME_VISUAL_CONTACTS=1` avec des observations de trames. La mesure intervient après animation et propagation des transformations. Seule une articulation unique appartenant au squelette concerné convient. L’observation indique la phase, les points et la distance ou la raison de l’indisponibilité. Un dépassement de la capacité du tampon est signalé. Aucun identifiant ECS n’entre dans les documents. Le serveur reste responsable des effets et de l’état confirmé de la porte.

## Vérification attendue

Comparer les anciennes archives, le parcours d’édition, les refus d’admission, la conservation de la pose après une période hors champ et les observations solo et coopératives. Contrôler les cas d’ambiguïté, de squelette différent et de clip absent. Le jugement visuel exige des modèles autorisés, les trois résolutions du projet et une revue humaine. Une distance instantanée à la poignée ne suffit pas à établir la qualité du geste.
