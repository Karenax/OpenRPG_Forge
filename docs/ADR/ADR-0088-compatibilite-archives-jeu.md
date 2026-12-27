# ADR-0088 · Compatibilité des archives de jeu enrichies

27 décembre 2026 · Décision locale de la campagne des 154, sous réserve
des contrôles de lecture, d’export et de jeu. Aucun changement de gate.

## Problème

Une zone sans réglage supplémentaire doit garder sa compatibilité. Un ancien
lecteur ne connaît pas les champs de l’équipement, des prix, des impacts,
de la fuite, de la poursuite, de la navigation des habitants, du village,
des commandes de fin de scène et des liaisons audio. La lecture de la zone
rejoue son journal. Se limiter à l’état visible après une annulation pourrait
donc envoyer à un ancien lecteur un document qu’il ne comprend pas.

## Décision

L’API de module 19 est le minimum pour ces extensions. Les formats du manifeste
et des anciennes zones restent inchangés. Le [contrat partagé](../../crates/forge_project/src/module_package.rs)
examine la tête et les corrections aller et retour de chaque reçu. Le constructeur
prend le maximum des besoins de la zone principale, des autres zones et des
ressources. L’admission vérifie ce minimum même si le manifeste déclare une
version prise en charge. La présence d’une ancienne commande de vent conserve
son minimum antérieur de 11.

Les minima s’appliquent par capacité. La version la plus haute requise par
l’ensemble du paquet l’emporte, indépendamment de l’ordre des commandes.

| API | Première capacité concernée |
| --- | --- |
| 19 | Règles de jeu, voix et sons décrits ci-dessus |
| 20 | Palette, ambiance de zone ou animation liée à un modèle |
| 21 | Position et cap d’arrivée d’un passage |
| 22 | Geste de porte avec marqueur de contact |
| 23 | Condition d’absence d’un objet, même imbriquée |
| 24 | Quête à terminer dans la zone de départ d’un passage |
| 25 | Liaison visuelle à l’acteur joueur, avec ou sans profil d’animation |

Le niveau 22 décrit la règle de contact seule. La validation impose aussi un
clip d’interaction lié au joueur. Le paquet jouable demande donc au minimum
le lecteur 25, y compris si le lien et le geste figurent dans les commandes
annulées. La présence du clip et sa compatibilité avec le squelette restent à
contrôler sur le modèle épinglé.

L’export de toutes les zones et la lecture du manifeste appliquent la même
règle aux passages. Une position, une liaison d’animation ou une exigence de
quête explicitement indiquée par `null` reste un champ inconnu des versions
antérieures. Un export sans cette option omet le champ.

Une ancienne zone n’acquiert aucune extension par défaut. Le format de la
partie, l’identité fonctionnelle et les capacités de trajet du lecteur gardent
leurs propres contrôles. Les fichiers d’une partie existante ne sont jamais
convertis à la simple ouverture. Une liaison audio ne peut rendre publics
les octets d’une piste à usage privé.

## Vérification et retour

Les [cas de jeu](../../tools/forge_delivery/tests/module_builder/game_rules.rs)
contrôlent le chargement indépendant et le refus lorsque seule la version
annoncée est abaissée. Le [cas audio](../../tools/forge_delivery/tests/module_builder/audio_packages.rs)
exerce l’ancienne zone, la modification et l’annulation. Les tests de module
conservent le refus d’une version supérieure au maximum du lecteur.

Pour utiliser un ancien lecteur, repartir d’une révision antérieure à ces
commandes en conservant séparément la version enrichie. Changer le numéro
du manifeste ou supprimer le journal à la main ne constitue pas un retour
compatible.
