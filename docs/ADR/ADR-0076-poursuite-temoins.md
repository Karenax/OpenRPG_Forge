# ADR-0076 — Poursuite après une agression observée

27 décembre 2026 · Extension des comportements de PNJ autorisée par le propriétaire.
[RPG-22](../planning/travaux/RPG-22.md) et [SIM-22](../planning/travaux/SIM-22.md).

## Décision

Le profil de factions de [l’ADR-0031](ADR-0031-local-faction-witnesses.md)
garde sa version 1 tant que la table `pursuit` est vide. En version 2,
l’auteur associe à une faction un seuil d’opinion entre −100 et −1 et un
temps de recherche de 0 à 60 000 ms après perte de vue. La portée de perception
existante doit être positive. L’inspecteur utilise l’aperçu et l’historique
du document de jeu. Retirer la dernière règle rétablit le profil initial.

Une hostilité de départ ne suffit pas. La dernière agression constatée par ce
témoin et ayant laissé une réaction dans son journal désigne le sujet vivant
à rechercher si son opinion atteint le seuil. Deux membres du même groupe
peuvent réagir différemment. La cause et l’opinion sont durables et soumises
au rejeu du journal. La géométrie actuelle reste une observation du moteur.

Le contrôle de portée et le rayon Rapier précèdent la commande de déplacement.
Hors de vue, seule la dernière position observée reste disponible pendant la
durée choisie, mesurée en pas simulés. Une autre cible ou une nouvelle entrée
en zone demande une nouvelle observation. La fuite est prioritaire. La fin de
recherche rend la main au trajet de patrouille sans valider une étape fictive.

## Portée

Les essais de domaine couvrent la confidentialité entre témoins, le seuil,
l’expiration et la reprise. Le témoin physique utilise la navigation et un mur.
Les parcours auteur et jeu installé conservent leurs vérifications distinctes.
Le partage de rumeurs et les droits des habitants relèvent des fiches REC.
