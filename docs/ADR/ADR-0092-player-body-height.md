# ADR-0092 — Hauteur du joueur dans le jeu

Statut : proposée, mise en œuvre et qualification à terminer.

## Décision

Le document gameplay porte facultativement un profil de gabarit joueur versionné, limité à une hauteur debout comprise entre 1,2 et 2,2 m. Son absence conserve la capsule historique du jeu (1,75 m, rayon 0,30 m), le comportement et les octets existants. L’API module 26 déclare ce contrat, y compris lorsqu’il ne subsiste que dans l’historique.

Le moteur résout une hauteur unique pour la scène, le contrôleur, la position des pieds, les admissions et la caméra ; la capsule de nage historique reste distincte. La modification du profil constitue un changement fonctionnel de sauvegarde. Les cartes liées doivent partager la même hauteur effective ; une différence refuse le passage avant transaction. Les sessions coopératives suivent la même règle à la reprise et pendant les passages.

## Validation attendue

Réouverture et historique Studio, compatibilité des anciens documents et parties, hauteur 1,80/1,90 m sous linteaux voisins, sol et obstacles, retour d’eau et nage, caméra et options de confort, admission et reprise atomiques, transitions solo et coop, export privé depuis le Studio et lancement de son jeu. Les résultats restent à établir ; aucun verdict visuel n’est déduit de cette décision.
