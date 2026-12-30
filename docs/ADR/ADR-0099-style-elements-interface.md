# ADR-0099 · Propriétés des éléments d’interface

30 décembre 2026 · Extension de [l’interface de zone](ADR-0098-interfaces-jeu-et-projections.md).

Le Studio, le moteur et le lanceur partagent les mêmes retouches d’auteur, rattachées au numéro d’écran et à la clé stable d’un élément. Les commandes de modification du projet restent le seul chemin de sauvegarde. Les sauvegardes du joueur ne changent pas.

La version 1 de `ScreenPart` reste inchangée à la sérialisation pour les anciennes retouches. La version 2 ajoute rotation en degrés, opacité et corps en pourcentage, ombre de texte, libellé et indice d’icône. Un retour aux six valeurs par défaut rétablit la version 1. Les documents de zone sans ces propriétés gardent leur représentation. Les anciennes applications qui ne connaissent pas cette extension ne peuvent pas lire les retouches de version 2.

Le [domaine](../../crates/forge_gameplay/src/creator/game_interface.rs) limite les libellés fixes à 80 caractères et les images aux indices 0 à 15 sur les emplacements admis. Une surcharge textuelle est littérale et commune aux langues. Une valeur vide dans le Studio enlève la surcharge. Prix, résultats de quête, statistiques et état de reprise restent alimentés par le jeu. Les commandes et les droits du joueur sont indépendants du dessin affiché.

Le moteur calcule la présentation depuis le style de départ afin d’éviter la multiplication des tailles et des opacités au fil des images. Le plan du Studio illustre la composition. Le rendu du moteur détermine les dimensions observées. Les cibles conditionnelles présentes dans un rendu peuvent être sélectionnées sans enregistrer une seconde définition de l’écran.

## Extension du 30 décembre 2026 · élément v3

La version est locale à chaque élément. Les valeurs par défaut gardent les documents v1 et v2 lisibles. Un élément v3 porte les réglages de police, de cadre, de mouvement, de survol, de groupe et de portrait. Le groupe déplace les membres par différence de coordonnées dans le brouillon. Le moteur relit leurs positions finales sans recalculer la transformation.

Les clés `custom-1` à `custom-64` désignent du texte ou une image libre sans commande associée. Le Studio décode puis réencode l’image en PNG et conserve le nom simple du fichier. Les octets font partie du document validé et suivent la sauvegarde et l’export. Le lecteur ne résout ni chemin local ni URL externe. Le contrôle de format ne prouve pas les droits de diffusion de l’image.
