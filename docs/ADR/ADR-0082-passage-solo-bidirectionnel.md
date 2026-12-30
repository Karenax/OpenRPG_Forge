# ADR-0082 — Passage solo bidirectionnel et reprise

Statut : proposition en cours, 27 décembre 2026.

## Besoin

Un lien d’entrée et son retour doivent conserver la partie, l’inventaire et les
emplacements équipés. L’arrivée choisit explicitement son niveau et son cap ;
son dégagement est contrôlé avant toute mutation. Une arrivée bloquée laisse
la sauvegarde et le résident inchangés.

## Frontière de compatibilité

Le format solo lié V1 reste lisible et ses vérifications inchangées. Il garde sa
route unique ; aucune partie V1 n’est convertie implicitement. Une capacité
bidirectionnelle doit utiliser un contrat versionné distinct, avec deux portes
authorées, deux destinations épinglées au module installé et un résident
explicite. Les anciennes commandes et empreintes ne sont pas réinterprétées.

## Exigences de la version suivante

- Lier chaque passage à la révision précédant la transaction, à la porte, aux
  deux zones et à un numéro de passage ; refuser les commandes périmées et
  rendre un rejeu identique sans second transfert.
- Conserver les états des deux zones et un journal borné permettant de
  vérifier chaque transfert et de retrouver la partie après interruption ;
  reconstruire la zone inactive depuis l’état précédent au lieu de dupliquer
  son snapshot à chaque passage. Le prototype limite le journal à 64 passages
  et 4 Mio, puis refuse explicitement ; ces limites ne sont pas qualifiées
  pour la durée d’une partie complète.
- Transférer inventaire, expérience et emplacements équipés ensemble. Vérifier
  compatibilité des objets, capacités, emplacements et aptitude avant mutation ;
  tout refus conserve les deux sessions et le dernier checkpoint.
- Un passage peut exiger une quête source terminée, liée au manifeste et
  vérifiée à nouveau dans la transaction après l’ouverture physique de la porte.
- Soumettre le départ et l’arrivée à la même géométrie physique que le jeu,
  y compris la surface d’appui du niveau et le volume du personnage. Le décor
  qui ne peut être vérifié reste refusé ; ne pas assimiler le terrain à un étage.
- L’éditeur utilise les commandes, l’aperçu, l’annulation et la sauvegarde
  habituels ; le jeu installé consomme les mêmes liens et arrivées vérifiés.

## État et preuves attendues

Le prototype ajoute au passage une arrivée optionnelle versionnée, encodée en
millimètres et milli-degrés ; son usage relève de l’API de module 21. Les
anciens liens omettent ce champ. L’aperçu V2 place le résident de destination
sur une copie avant l’admission ; le rejeu de la transaction reproduit la même
position. La direction de l’arrivée est appliquée au démarrage de la scène.
La sauvegarde V2 et la transition capturent également le cap courant du
contrôleur ; l’absence de cette donnée refuse l’opération. Ce raccord attend
encore ses essais de reprise. L’admission vérifie les cuboïdes de bâtiment issus de la projection commune ;
les décors manuels non vérifiés restent refusés. Le parcours réciproque V2
accepte les arrivées versionnées après admission initiale, puis les recontrôle
avant et pendant la transaction ; un trajet V1 avec arrivée explicite est
refusé. Les marqueurs de kit sont distincts des arguments et les binaires
locaux doivent être sondés. Cette ouverture attend encore le rejeu de livraison
sur les sources finales et ne qualifie pas le jeu installé. Un rejeu doit couvrir aller, sauvegarde intérieure, reprise, retour, cap et niveau,
arrivée bloquée, répétition, interruption, incompatibilité d’équipement et
lecture V1, puis le parcours Studio et le jeu exporté depuis son launcher.

Les exécutables proposent un probe explicite `--verify-solo-roundtrip` pour
les binaires locaux construits et épinglés par le pilote. Le lanceur vérifie
également son frontend embarqué. Les chaînes de probe sont distinctes des
chaînes d’arguments ; le builder vérifie leur présence sans exécuter de
binaire d’un paquet. Un probe vérifie l’exposition du contrat, pas la
collision, le niveau, la transaction, la reprise ou le jeu installé. Les
[contrôles du 27 décembre 2026](../../Preuves-et-analyses/suite/MON-23/20261227-passages/RAPPORT.md#export-et-installation-privés-des-deux-jeux-du-gué)
ont confirmé les deux sondes sur le kit privé A1, les installations
isolées, la distinction des deux arrivées par Rapier et la relecture en
mémoire des positions et caps sur quatre traversées. La marche en fenêtre,
la reprise par le lanceur et les contrôles de l’interface restent ouverts.

## Rejeu de qualification du passage

Le format optionnel `forge.native-gameplay.solo-route` V1 contient une suite de
plans `legs`. Il ne change ni les modules ni les parties. Chaque entrée reprend
les empreintes de l’archive et de la source de sa propre zone. Le processus qui
héberge la partie choisit l’indice de la scène après le transfert effectif. Un
plan ne peut imposer ni destination ni position. Les plans mono-scène sans
passage restent lisibles. Le lanceur ordinaire n’active pas ce pilote local.

Un fichier explicitement épinglé par SHA-256 est limité à 128 Kio, 16 scènes,
256 étapes et 1 800 secondes cumulées. Chaque scène conserve ses limites
propres. Les noms de capture sont uniques, y compris si seule la casse change.
Le menu doit être ouvert au moment de sélectionner la porte. L’attente
`cross` conclut chaque scène intermédiaire et réutilise la commande du bouton
« Franchir ». Le système vérifie l’admission après le pas physique, puis le
témoin enregistre la révision effectivement engagée. Les attentes `refused`
et `quest_required` exigent une porte présente et un motif précis.
Une offre invisible, l’absence de focus et une commande déjà en attente ne
valent pas refus. Le dernier plan se termine par une sortie explicite.

### Reprise avant la première image

Le point d’arrivée de la porte suivante est contrôlé au démarrage avant de consommer la demande de reprise. Seule l’ouverture ayant reconnu cette demande peut faire cette lecture. Toute modification de son contenu, du point de sauvegarde ou toute écriture en attente interdit le contrôle. L’inspection ne débloque ni sauvegarde ni passage. Un échec de préparation laisse la demande disponible pour un nouvel essai. Sur une dalle horizontale déclarée porteuse, l’admission tient compte de l’empreinte entière du personnage et du contact de ses pieds avec le dessus. Elle ne modifie pas la pose enregistrée et n’accorde aucune tolérance aux obstacles voisins.

## Vérification de l’arrivée et de la reprise du 27 décembre 2026

Le [rapport du gué et du moulin](../../Preuves-et-analyses/suite/MON-23/20261227-passages/RAPPORT.md#étage-du-moulin-et-reprise-intérieure) documente deux passages successifs sur une même partie, un enregistrement sur une dalle à l’étage, la reprise intérieure puis la sortie au camp. L’essai inclut le changement de 2560 × 1440 à 3840 × 2160 entre enregistrement et reprise. L’arrivée encombrée conserve le dernier point de sauvegarde. Ces observations utilisent le gabarit historique et le moteur du jeu privé installé. La sélection depuis le lanceur joueur reste distincte.
