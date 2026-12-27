# ADR-0077 — Gabarit de navigation des personnages par zone

Statut : en cours de validation, 27 décembre 2026.

La simulation d'une zone peut définir un gabarit commun optionnel, versionné,
pour les personnages non joueurs. Sans ce champ, les valeurs historiques
restent inchangées. Le document est indépendant du moteur ; la navigation et
la capsule physique utilisent les mêmes dimensions, la même marche et la
même pente. La vitesse et l'ancrage au sol sont également communs.

Le cache de navigation est construit pour le profil de la zone au lancement
de la simulation. Les changements de zone exigent une nouvelle projection et
un nouveau cache. Un profil n'est pas un réglage individuel par personnage ;
le mélange de plusieurs tailles simultanées n'est pas couvert. L'hôte réseau
ne reçoit pas de nouveau comportement de déplacement dans cette décision.

Le Studio prépare les modifications par le chemin habituel d'aperçu et de
commande. La validation, la réouverture, les franchissements physiques et le
jeu exporté restent à qualifier sur les sources finales avant toute clôture de
SIM-21. Cette décision n'atteste aucune mesure de performance ni aucun rendu.
