# Gate 8 — Suivi du multijoueur autoritaire

**Gate 8 close sur dérogation de Fred le 29 décembre 2026.** Sur 48 actions, 44 sont vérifiées et quatre sont reportées. Fred testera la coopération avec ses amis quand le jeu sera prêt. La qualification Internet reste à établir.

- LIV-13 et RES-32 attendent une installation du même jeu sur deux machines et une partie sur deux accès Internet indépendants. L’essai LAN du lot 80 ne couvre pas ce périmètre.
- QUA-12 et QUA-13 conservent le rejeu indépendant des onze scénarios et des parcours humains puis la revue des réserves. Une partie amicale ne suffit pas à valider ces deux contrôles.
- À la reprise, identifier la version installée, les postes et le type de liaison. Vérifier invitation, action partagée, déconnexion, retour et reprise de campagne. Consigner séparément les incidents et les scénarios non joués. La dérogation ne vaut ni diffusion publique ni validation du multijoueur public.

## Historique des essais

Ouverte le 18 novembre 2026 par le propriétaire. L’objectif est la
clôture sur un jeu coopératif exporté et joué à faible latence, avec
serveur Rust et administration graphique. [Plan et critères](../../planning/GATE8_IMPLEMENTATION_PLAN.md).

Campagne centrale `Preuves-et-analyses/actives/gate8-multijoueur/` dans le
workspace. Les reçus Gate 7 restent rattachés à leurs propres candidats.

## Lot 0 — Référence solo, Windows

L’export Studio 063 du Grand Plateau sert de référence initiale, car son jeu,
son module CC0 et leurs empreintes sont disponibles. Le service natif de
livraison a installé les deux paquets dans un profil isolé. Le runtime de
l’export a joué un scénario natif borné en 3D, à travers le contrôleur et
les commandes normales du jeu. Le poste de développement tourne sous
Windows 11 Pro 26300 et dispose d’un Ryzen 5 7600 et d’une Radeon RX 7800 XT.

- Nouvelle partie. Déplacement, dialogue d’acceptation, deux attaques
  acceptées au contact avec la sentinelle, ramassage de la pierre,
  retour à la vigie, quête terminée, sauvegarde et sortie.
- Reprise par un second processus. Révision demandée et lue par SHA-256,
  quête terminée, un objet en inventaire, endurance 90. La sauvegarde présente
  la même empreinte avant et après la reprise.
- Cadence du parcours instrumenté. Sur 2 525 intervalles de boucle principale
  avec projection et simulation prêtes, p50 7,11 ms, p95 8,68 ms, p99 13,15 ms.
  Un build tournait sur le même hôte. La reprise donne seulement un intervalle
  en état prêt. La campagne réseau devra mesurer entrée, confirmation et
  affichage chez l’autre joueur sur une charge contrôlée.
- Tous les 127 tests de `forge_gameplay` passent dans le checkout commun.

Reçus `lot0-grand-plateau-063.json`, `lot0-fresh-*`, `lot0-resume-*`,
`lot0-inventaire-avant.json` et `lot0-gameplay-baseline.log.receipt.json`.
Le Grand Plateau 063 contient une seule zone. Le contrôle de transfert
doit porter sur un export de référence comportant au moins deux zones.
Le dossier temporaire sur E: occupe environ 150 Mo. Il contient l’installation
isolée et la sauvegarde épinglée à réutiliser pour le raccord du serveur.
Les essais remplacés ont été retirés après vérification des reçus retenus.

## Lot 1 — Charger le jeu et préparer les corps des joueurs

- La cible de qualification `forge-module --check-server-module` réutilise
  la vérification du paquet installé et les empreintes de l’archive et de la
  zone. Elle initialise le domaine de jeu sans démarrer le rendu. Sur le
  module 063, elle obtient le même hash fonctionnel que le solo et retrouve
  trois acteurs, un objet et une quête. Un manifeste erroné et l’absence des
  empreintes de zone sont refusés. Reçu `lot1-server-module-admission.json`.
- Le contrôleur Bevy/Rapier sépare désormais le mouvement d’un corps de la
  lecture de la caméra locale. Le test fait avancer deux corps dans la même
  simulation sans caméra. Le premier est bloqué par un obstacle, le second
  avance. Les 27 tests ciblés du contrôleur passent, dont ceux de saut,
  de pente et d’accrochage aux marches. Reçus `lot1-inventaire.json` et
  `lot1-player-controller.log.receipt.json`.
- Clippy strict s’arrête sur trois diagnostics présents dans des fichiers
  inchangés du moteur, dans la télémétrie du rendu, les ombres et la géométrie
  de navigation. Clippy avec avertissements atteint le runtime et termine.
  Ses six diagnostics concernent des fichiers inchangés. Reçus
  `lot1-clippy.log.receipt.json` et `lot1-clippy-diagnostics.log.receipt.json`.

Les contraintes relevées pour le prochain jalon sont les suivantes.

- Le format et la validation actuels imposent un acteur joueur unique.
  Le contrat coopératif doit définir les acteurs jouables et leur identité
  persistante. Vérifier la lecture des exports et sauvegardes solo existants.
  [Validation des documents](../../../crates/forge_gameplay/src/validation.rs)
- L’adaptateur natif résout les actions depuis le contrôleur et les observations
  du joueur local. Sur le serveur, les actions devront être liées à l’acteur
  de la connexion admise, puis observées depuis ce corps Rapier après
  l’écriture des positions physiques. Exercer deux acteurs face au même objet
  avant de généraliser la réplication.
  [Adaptateur de simulation](../../../crates/forge_engine/src/gameplay/simulation.rs)
- Le jeu actuel garde un journal borné et copie l’état de session pour
  préparer les conséquences d’une action. Mesurer son coût et l’épuisement
  du quota en partie prolongée. La reprise devra conserver les résultats
  déjà confirmés aux clients lorsque le journal de la campagne avance.
  [Application des actions](../../../crates/forge_gameplay/src/actions.rs)

L’étape jouable consiste à brancher le transport sur ces composants et
à mesurer deux clients graphiques de l’export. Le scénario solo peut être
rejoué à partir des plans épinglés et du kit 063. L’ancienne preuve R7-03
illustre des états de sauvegarde distincts sur deux zones, dans des processus
successifs. Le transfert au sein d’une même campagne coopérative exige sa
propre preuve.

Les critères multijoueurs du plan restent ouverts. La qualification complète
doit couvrir le serveur graphique, le jeu exporté à plusieurs, les essais
à quatre et huit joueurs, les transferts de zone, la reprise de campagne et
les mesures sur deux accès Internet.

## Lot 2 — Deux clients graphiques du jeu installé, Windows, 19 novembre 2026

Le Grand Plateau 063 a fourni le module immuable. Le runtime coopératif a
été assemblé dans un nouveau paquet privé dérivé de l’export et installé
par le service de livraison dans un profil isolé. Le plan de lancement
livré fixe le même module, la même zone et le binaire vérifié pour les
trois processus. Le mode de qualification local passe par
`forge-module --coop-server` et `forge-module --coop-client`.
[Recette à deux clients](../../../scripts/gate8/Invoke-CooperativeReplay.ps1)

Le serveur reçoit des intentions de déplacement, applique les corps Rapier
avec le contrôleur commun et réplique leur état aux deux clients. Le
ramassage appelle les règles du module depuis la position et la ligne de
vue du corps serveur associé à la place. Un seul joueur obtient la pierre.
La reconnexion à la même partie restaure la place, le personnage et
l’inventaire à partir de l’état que le serveur tient en mémoire.

Sur la première version au profil Ultra, deux parcours complets ont
réussi. Pour chaque passage et chaque délai, huit départs ont donné des
p95 de 62 à 65 ms côté local, 46 à 52 ms pour l’accusé serveur et 76 à
78 ms pour le mouvement projeté chez l’autre joueur. Le troisième passage
s’est interrompu après une perte du périphérique graphique observée sur
les deux processus. Reçus `lot2-private-export.json` et `lot2-run-01`,
`lot2-run-02` dans la campagne centrale.

La deuxième version reconnecte les modèles du module à leurs corps
répliqués et réutilise les observations physiques du moteur à chaque pas
serveur. Cinq passages successifs au profil Moyen ont réussi. Dans
chacun, les deux avatars se déplacent. L’hôte ramasse l’objet et le
serveur refuse la deuxième demande. L’invité observe le départ puis le
retour de l’hôte. Celui-ci retrouve sa position à 10 cm près, le même
inventaire et peut repartir. Les deux clients terminent avec l’objet
consommé une fois. Les captures montrent les deux points de vue du même
jeu installé.

| Délai constaté en jeu | Échantillons | Médiane | p95 | Maximum |
| --- | ---: | ---: | ---: | ---: |
| Entrée vers déplacement projeté local | 40 | 29,81 ms | 62,55 ms | 64,41 ms |
| Entrée vers accusé serveur du mouvement | 40 | 30,99 ms | 48,96 ms | 76,86 ms |
| Entrée vers déplacement projeté chez l’autre joueur | 40 | 65,21 ms | 81,80 ms | 82,75 ms |
| Ramassage vers résultat serveur | 10 | 33,29 ms | 49,08 ms | 49,08 ms |

Les mesures de projection observent le premier déplacement de 1,5 cm
du corps local ou du corps distant interpolé. Elles incluent donc le pas
de simulation et l’accélération et mesurent le rendu côté logiciel.
L’accusé de déplacement est horodaté par l’horloge monotone du client.
La projection distante utilise l’horloge partagée des processus du même
poste. Le verdict porte sur TCP en boucle locale, une zone terrestre et
deux places. Le p95 du premier seuil de déplacement observé est supérieur
à 33 ms. La mesure à la première image physique et la qualification
réseau demeurent à faire.

Reçus de la version retenue dans la campagne centrale
`lot2-private-export-v2.json`, `lot2-medium-summary.json`
et `lot2-run-04` à `lot2-run-08`. Le diagnostic du troisième essai
Ultra se trouve dans `lot2-ultra-device-loss.json`. Le runtime et le
paquet privé installable restent disponibles sous
`.build/tmp/gate8-multijoueur/lot2/candidate-02/`. Le retrait du dossier
d’assemblage, de l’installation remplacée et des temporaires a libéré
environ 554 Mo. Reçu `lot2-scratch-retirement.json`.

L’intégration des commandes d’hébergement et d’entrée dans le launcher,
l’administration du serveur, le combat et les quêtes coopératives,
le transfert et la reprise après redémarrage, la comparaison des
transports, la charge et le WAN restent dans le plan de la Gate 8.

## Lot 3 — Reprise de campagne après arrêt du serveur, Windows, 19 novembre 2026

La campagne coopérative utilise le stockage atomique du projet et son verrou
exclusif. Elle relit le module, la zone, les deux acteurs et les empreintes
des clés de place. Le point de reprise comprend l’état de jeu, la position
des deux joueurs et le dernier résultat d’action par place. Les clés en clair
restent dans les configurations temporaires de la recette.

Le serveur prépare chaque résultat de ramassage au pas fixe. Un travailleur
écrit le point de reprise et le serveur publie le résultat et l’inventaire
après confirmation de l’écriture. Les mises à jour de déplacement continuent
pendant l’écriture. Un arrêt normal enregistre aussi la position courante.

Deux relectures du candidat privé installé, profil Moyen et boucle locale,
ont chacune parcouru deux clients graphiques, un seul ramassage réussi,
un arrêt forcé du serveur après confirmation, puis deux nouveaux processus
clients. Ils ont retrouvé les positions enregistrées à 10 cm près et les
inventaires `[1, 0]`. Le serveur a refusé leurs deux nouvelles demandes de
ramassage. Le journal comporte une seule action réussie avant et après.
Le contrôle a également refusé une deuxième instance sur la campagne ouverte
et un fichier de staging incomplet simulé, en conservant les empreintes du
fichier validé et du staging.

Le contrôle d’arrêt normal reprend son compteur de 59 à 118 pas. L’inversion
des deux clés d’accès est refusée et conserve le fichier validé octet pour
octet. Les 144 tests de `forge_core` et de `forge_gameplay` passent.

Les échantillons de ramassage de ces deux parcours atteignent 48,89 ms en
médiane et 50,10 ms au maximum sur quatre confirmations. Les p95 mesurés
sur seize entrées sont de 82,70 ms pour la projection locale de 1,5 cm,
66,47 ms pour l’accusé serveur et 83,52 ms pour la projection chez l’autre
joueur. Les répétitions sont courtes et ne qualifient pas le budget réseau.

Preuves dans la campagne centrale. `lot3-restart-summary.json` rapproche les
reçus `lot3-run-02` et `lot3-run-03`, les fichiers de campagne avant et après,
les captures et les rapports des quatre processus clients par essai.
`lot3-private-export.json` et `lot3-sources-final.json` épinglent le candidat.
L’empreinte de la recette effectivement exécutée figure dans chaque résultat.
`lot3-graceful-resume.json` contient le contrôle de fermeture et de places.

Le paquet et l’installation du lot 3 restent sous
`.build/tmp/gate8-multijoueur/lot3/candidate/` pour les essais suivants.
Le paquet du lot 2 permet de réinstaller l’ancien binaire pour comparer
les mesures. Les doublons d’installation et les temporaires de rejeu ont
libéré 371 Mo. Reçu `lot3-scratch-retirement.json`.

La reprise testée couvre une zone et un arrêt du processus sur le même poste.
La reprise en cours de transfert, la reprise d’un staging par l’hôte,
l’administration graphique et les parcours réseau de clôture restent ouverts.

## Lot 4 — Héberger et rejoindre depuis le jeu installé, Windows, 19 novembre 2026

Le launcher propose **Multijoueur** si le manifeste vérifié déclare la
capacité de coopération. **Héberger** démarre l’autorité Rust et fournit le
code d’invitation local. **Jouer dans ma partie** et **Rejoindre** démarrent
les clients du paquet installé avec les contrôles natifs de sélection et
d’intégrité. **Fermer la partie** demande un arrêt avec enregistrement.
Les trois configurations de démarrage à usage unique ont été consommées.

Sur deux profils isolés du même poste, les commandes des deux launchers
ont ouvert deux fenêtres 3D avec la même session à **2/2**. Le client
invité a reçu le refus d’un ramassage hors de portée. Après l’arrêt
demandé dans le launcher, les deux clients sont passés à **0/2** et le
point de reprise a été enregistré. Le premier candidat affichait la
confirmation une fois le client hôte fermé. Ce défaut de présentation
et la sérialisation de la vue des paquets solo ont été corrigés. La
version retenue a de nouveau affiché **2/2** dans les deux clients et
confirmé l’enregistrement alors que les deux fenêtres de jeu étaient
encore ouvertes. Les 33 tests Rust du launcher et le test du parcours
WebView simulé passent.

Le rejeu instrumenté du runtime installé a vérifié les déplacements des
deux joueurs, un seul ramassage sur deux tentatives, la reconnexion à la
même place et la conservation de l’inventaire et des positions après
redémarrage du serveur. Le transport était TCP en boucle locale, avec
simulation à 60 Hz et qualité graphique Moyen.

| Mesure en jeu | Échantillons | p50 | p95 |
| --- | ---: | ---: | ---: |
| Entrée vers projection du mouvement local | 8 | 32,32 ms | 64,08 ms |
| Entrée vers confirmation du serveur | 8 | 32,65 ms | 46,26 ms |
| Entrée vers projection chez l’autre joueur | 8 | 66,73 ms | 77,01 ms |
| Demande de ramassage vers résultat | 2 | 47,00 ms | 48,79 ms |

La projection relève un déplacement de 1,5 cm côté logiciel. Sur cet
échantillon, le budget p95 de 33 ms pour le mouvement local reste à
atteindre. Les reçus `lot4-private-install.json`,
`lot4-launcher-flow.json` et `lot4-replay/result.json` identifient les
binaires, les deux parcours et les mesures dans la campagne centrale.
`lot4r-private-install.json` et `lot4r-launcher-flow.json` attestent que
la version retenue emploie le même runtime que le rejeu. Le paquet
`coop-launcher.forgepack` et les deux installations de recette sont
conservés sous `.build/tmp/gate8-multijoueur/lot4r/` pour rejouer le
parcours. Le retrait de l’ancien candidat et des intermédiaires a retiré
974 Mo de fichiers sur E:. Reçu `lot4-scratch-retirement.json`.

Le paquet est la variante privée du Grand Plateau 063, avec une zone
et deux places. L’export coopératif standard depuis Studio, la gestion
graphique des ressources serveur, les combats, quêtes et transferts
coopératifs et la qualification en réseau restent à livrer.

## Lot 5 — Déclarer la coopération depuis Studio, Windows, 19 novembre 2026

L’option **Coopération locale à deux** dans **Créer les paquets du jeu**
est disponible si le kit Windows vérifié fournit le launcher et le runtime
compatibles. Elle s’applique à l’export courant. Le service natif vérifie
le choix et la zone de départ dans l’espace sauvegardé. Il contrôle le
terrain importé, les règles, les deux positions de départ et la limite
de 128 objets selon les mêmes règles que le serveur. Le chemin solo
reste accessible dans le même paquet.

Le marqueur de coopération est écrit par la livraison dans le paquet
sortant uniquement sur demande. Les kits et requêtes antérieurs restent
lisibles. Le runtime de distribution `module-game` accepte le lancement
local par le launcher. Le point d’entrée de rejeu instrumenté reste
réservé à la compilation de qualification.

- Les trois tests du formulaire et du service Studio passent. Ils
  couvrent le refus d’un ancien kit, le refus d’une zone procédurale
  et la production d’un paquet marqué pour une zone compatible.
- Les sept tests Rust du constructeur de paquets passent. La suite
  Python du kit compte 44 réussites et un essai ignoré. La compilation
  de contrôle WASM de Studio passe.
- Le runtime Windows compilé sans fonctionnalité de qualification a
  démarré le serveur sur le module installé du Grand Plateau, consommé
  la configuration temporaire et enregistré le point de reprise à
  l’arrêt normal. Le reçu `lot5-normal-authority.json` identifie les
  octets du runtime et du module. Le contrôle a confirmé le refus du
  point d’entrée de rejeu.

Les reçus de compilation et de test sont sous
`Preuves-et-analyses/actives/gate8-multijoueur/`. La recette d’export
graphique réutilise une copie isolée du projet Grand Plateau 063,
dont les 8,5 Mo de données d’auteur ont été vérifiés par SHA-256.
`lot5-studio-authoring-input.json` identifie la copie de recette.
La suppression du dossier temporaire `lot5-runtime-smoke` a été
refusée par le contrôle automatique de la commande. Il contient
2 567 octets de données issues du test d’arrêt.

Le lanceur Windows Release passe sa vérification de distribution et
la sonde de coopération. Les cinq graphes de dépendances ont été relus
sur les sources courantes et rapprochés des notices conservées. Les
reçus sont dans `lot5-windows-kit-build/`. Le kit privé Windows Release
a été assemblé et relu, avec 423 fichiers pour 145,5 Mo de contenu.
Il déclare la compatibilité avec la coopération locale. Le runtime
exact du kit a ouvert la campagne sur le module installé et l’a
enregistrée au pas 135 après un arrêt normal. Reçus
`lot5-windows-kit-build/game-kit-assembly-receipt.json` et
`lot5-release-authority.json`.

### Export du Grand Plateau et partie à deux

Le Studio Windows Release a ouvert la copie du projet dans une WebView
de qualification isolée. Le formulaire présentait la coopération
désactivée par défaut. Après sélection du projet et activation de
l’option, **Créer les paquets privés** a exporté l’installateur, le
paquet d’application et le module. La relecture a confirmé le
marqueur de coopération et les empreintes du kit. Les deux
installations séparées ont été vérifiées par le service de livraison.

**Héberger** a lancé le serveur du paquet, **Jouer dans ma partie**
le client de l’hôte et **Rejoindre** le client invité. Les deux
fenêtres 3D ont affiché **2/2**. Sur la touche **R**, l’invité a
affiché la reconnexion, puis retrouvé **2/2** dans le même processus.
Le client de l’hôte a signalé le ramassage hors de portée. Le
point de reprise a enregistré un déplacement avant de 6,7 mm de
l’invité après une frappe au clavier. Le serveur s’est arrêté à
la demande du launcher et celui-ci a confirmé l’enregistrement
alors que les deux clients étaient ouverts. Les trois
configurations de lancement ont été consommées.

Reçus `lot5-studio-export-install.json` et
`lot5-studio-export-two-clients.json`. Le test porte sur une zone,
deux places et le TCP en boucle locale sur un même PC. Les
mesures de latence sous mouvement et de ramassage réussi restent
celles des lots instrumentés. Le serveur Release au repos avec
deux clients connectés a utilisé 4,04 % d’un cœur logique en
cinq secondes et 39,2 Mo de mémoire résidente. Reçu
`lot5-authority-idle-resources.json`. L’export et les deux
installations restent disponibles pour la recette de la Gate 8.

### Relecture de la latence locale

Sur les cinq répétitions du lot 2, 11 des 40 départs dépassent 33 ms
jusqu’au premier déplacement logiciel de 1,5 cm. Sur le rejeu du lot 4,
3 départs sur 8 dépassent ce seuil. La confirmation du serveur dépasse
également 33 ms pour ces 14 départs. Elle arrive plus d’une milliseconde
avant le déplacement relevé dans quatre cas, avec 21,13 ms d’écart au
maximum. Le rapprochement par ordre de départ et par joueur est
conservé dans `loopback-projection-tail-analysis.json`. La prochaine
mesure doit distinguer l’attente du premier pas fixe, la première
position simulée, le franchissement de 1,5 cm et la présentation de
l’image. Les relevés actuels ne permettent pas d’attribuer l’écart
au réseau, à la physique ou au rendu.

## Lot 6 — Tableau de bord de l’hôte, Windows, 19 novembre 2026

Le launcher du Grand Plateau affiche les places occupées, la durée de la
partie, le CPU du serveur rapporté à un cœur logique, la mémoire résidente
et l’espace libre sur le volume de campagne. Il affiche également la cadence,
les p95 et p99 de durée du pas, les échéances dépassées et le dernier
enregistrement durable signalé. L’état de la simulation devient indisponible
si aucun échantillon récent de ce processus serveur ne parvient au launcher.

Le serveur émet une observation par seconde sur une prise UDP IPv4 en boucle
locale réservée à la télémétrie. Une file d’une place relie le pas fixe à un
thread d’émission. Le launcher vérifie la version, le PID, le jeton de session
et l’âge du message. Le jeu conserve son transport TCP. Les suites du
launcher passent sous Windows (34 tests Rust), ainsi que les tests du
frontend et le contrôle UX statique.

La recette utilise le module exact du lot 5 et une installation privée de
l’hôte qui remplace les deux binaires du paquet par les builds Windows de
développement. Les 423 autres fichiers gardent leurs empreintes. L’invité
utilise son installation Release du lot 5. Les deux fenêtres 3D affichent
**2/2** et le tableau de bord passe de **0/2** à **1/2**, puis à **2/2**.
À deux joueurs, un échantillon affiche 60 pas/s, 0,7 ms au p95 et 0,8 ms au
p99, zéro échéance dépassée, 7,7 % d’un cœur logique, 48,2 Mo de mémoire et
145,3 Go libres. Un relevé Windows distinct, sur 5,05 s, donne 6,21 % d’un
cœur logique et 48,26 Mo de mémoire résidente sur le même PID.

Le tableau affiche brièvement **Indisponible** au retour depuis **Accueil**,
puis retrouve **2/2** avec une durée de partie accrue. La fermeture demandée
depuis le launcher laisse un point de reprise vérifié par empreinte, alors
que les deux clients sont encore ouverts. Reçus `lot6-private-install.json`,
`lot6-dashboard-native-ui.json` et `lot6-sources.json`. La campagne active
conserve le paquet de diagnostic de 205 Mo, l’installation et le profil
hôte pour reproduire ce test. Le répertoire de préparation a été retiré.

Le tableau de bord appartient au launcher de jeu. Le débit, le RTT, les
pertes et les courbes d’historique restent à ajouter. Les durées de pas
mesurent le serveur. La mesure de l’entrée jusqu’à la présentation de
l’image et la qualification réseau restent ouvertes.

## Lot 7 — Délai du mouvement jusqu’à la mise en file de l’image, Windows

Le rejeu instrumenté utilise le module exact du Grand Plateau exporté au
lot 5, avec deux clients 3D, un serveur Rust à 60 pas/s et le TCP en boucle
locale. Le binaire Windows de qualification est exécuté depuis le cache
Cargo commun. Le rendu demande le mode FIFO, avec le profil graphique moyen.
Les cinq répétitions confirment les déplacements des deux joueurs, un
ramassage accepté, un second refusé et la reconnexion de l’hôte avec
l’inventaire intact. Au premier passage, l’état persiste après l’arrêt
forcé du serveur, puis les deux nouvelles tentatives sont refusées.

Le chronomètre monotone démarre à l’injection du mouvement pendant
`Update`. Pour chaque départ, le client associe la fin du premier pas
fixe à la première variation horizontale d’au moins 0,5 mm. Le moteur
de rendu relève la première image extraite après cette variation puis
mise en file pour présentation sur la fenêtre principale. L’écran
physique et le délai entre le clavier et le moteur restent à mesurer.

| Mesure | Échantillons | p50 | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| Fin du premier pas fixe | 40 | 15,79 ms | 20,62 ms | 33,05 ms |
| Premier déplacement horizontal de 0,5 mm | 40 | 15,79 ms | 20,62 ms | 33,05 ms |
| Première image de mouvement mise en file | 40 | 24,71 ms | 33,18 ms | 41,58 ms |
| Déplacement local de 1,5 cm | 40 | 33,15 ms | 69,65 ms | 83,82 ms |
| Confirmation serveur du déplacement | 40 | 33,38 ms | 65,86 ms | 66,38 ms |
| Déplacement projeté sur le second client | 40 | 67,12 ms | 82,03 ms | 90,55 ms |
| Confirmation d’une tentative de ramassage | 10 | 49,47 ms | 66,72 ms | 66,72 ms |

Le budget de 33 ms est dépassé sur trois départs, dont un avant la fin du
premier pas. Les deux autres dépassent 33 ms entre la fin de ce pas et
la mise en file de l’image. Le délai entre ces deux étapes va de 7,27 à
12,94 ms. Le p95 par répétition va de 24,83 à 41,58 ms, avec huit
départs par répétition. Reçus `lot7-replay-input.json`,
`lot7-replay/result.json`, `lot7-repeat-{2,3,4,5}/result.json` et
`lot7-motion-stage-series.json`. La qualification de la réactivité en
Release, sous profils réseau et sur deux machines reste ouverte.

Le contrôle automatique a refusé le retrait des cinq dossiers de
travail du rejeu sur E:. Ils contiennent 20 522 octets de données
temporaires. Les reçus et les captures vérifiés sont dans la campagne
centrale.

## Lot 8 — Réception par image et délais de transport, Windows

Le client lit l’état du serveur avant les pas fixes de chaque image.
Il continue d’émettre ses commandes de déplacement à partir du contrôleur
au pas fixe. La correction de position consulte la position courante du
corps client. Le format des messages et la cadence serveur restent les mêmes.
Le rejeu relève également l’intervalle entre la prise en charge de
l’entrée par la file TCP du client et la confirmation applicative.
Cet intervalle inclut le passage dans la simulation serveur.

Les cinq rejeux directs et les quatre rejeux derrière le relais de test
utilisent le même module exact, le même binaire Windows de développement
optimisé, le profil graphique moyen et la même séquence
d’actions. Les neuf parties ont confirmé le mouvement des deux clients,
un ramassage accordé et un refusé, puis la reconnexion de l’hôte avec
l’inventaire conservé. Le premier passage direct a aussi vérifié la
reprise après arrêt forcé et la protection contre un deuxième écrivain.

| Aller-retour ajouté par le relais TCP | Départs | Première image mise en file p95 | Confirmation depuis l’entrée p95 | Confirmation depuis la file TCP p95 | Projection distante p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0 ms, connexion directe | 40 | 31,16 ms | 35,10 ms | 20,09 ms | 78,89 ms |
| 5 ms | 8 | 33,31 ms | 55,12 ms | 36,12 ms | 100,25 ms |
| 60 ms | 16 | 32,81 ms | 132,52 ms | 115,46 ms | 156,64 ms |
| 120 ms | 8 | 24,14 ms | 165,43 ms | 148,90 ms | 200,59 ms |

Sur deux séries directes de 40 départs, le p95 de la confirmation
depuis l’entrée passe de 65,86 à 35,10 ms. Le p95 de mise en file de la
première image passe de 33,18 à 31,16 ms. Il reste deux dépassements
de 33 ms dans la nouvelle série et le p99 est de 41,09 ms. Les profils
avec délai comptent huit départs par exécution. Ils vérifient la
continuité des actions et séparent la réponse locale des confirmations
du serveur. Leur effectif reste trop faible pour qualifier un profil.

Le relais écoute uniquement en boucle locale. Il retarde les octets dans
chaque sens et conserve leur ordre. Un test d’écho
avec 60 ms demandées a mesuré quatre échanges de 62 à 76 ms.
La campagne couvre un délai ajouté au flux, sur le même PC. La perte, la
gigue, le réordonnancement IP et les trajets entre deux accès Internet
restent à tester. Un premier lancement du relais a échoué avant
l’ouverture des clients parce que PowerShell trouvait deux chemins vers
Python. Après correction de la sélection, les quatre rejeux ont passé.

Reçus `lot8-input.json`, `lot8-delay-input.json`,
`lot8-network-profile-series.json` et les neuf résultats dont les
empreintes figurent dans ce dernier reçu. Le code de réception, le
binaire, le scénario PowerShell et le relais sont identifiés par SHA-256.

Une recette fonctionnelle distincte a connecté des clients de test au
serveur du même module. Le serveur a refusé une version différente, un
autre manifeste, la clé d’une autre place et une place déjà occupée. Une
entrée périmée et un axe hors limites n’ont changé ni la séquence
acquittée ni l’orientation. Après départ, un nouveau client a repris
la même place et reçu la dernière séquence autoritaire. Le point de
reprise la conserve après arrêt normal. Reçu
`lot8-admission-and-sequence.json`. Cette recette couvre les contrôles
fonctionnels en boucle locale.

Le premier build Release instrumenté, avec cible implicite, échoue sur
les traits de sérialisation de types issus de `forge_navigation`.
Le graphe Cargo verrouillé ne recense qu’une version de `serde_core`.
La reprise utilise la cible explicite `x86_64-pc-windows-msvc` du kit
Windows dans le cache partagé. Les deux compilations sont tracées par
`lot8-release-timing-runtime.log` et `lot8-release-native-target.log`.
Les mesures du tableau proviennent du profil de développement.

### Requalification avec le binaire Release instrumenté

Le build Release verrouillé avec la cible Windows explicite se termine
avec le code 0. L’inventaire des 2 979 entrées de source a été revérifié
pendant la compilation, sans changement. Les clients ont utilisé le
module exact du Grand Plateau installé et le profil graphique moyen.
Les sept rejeux confirment le déplacement, le ramassage exclusif et la
reconnexion avec inventaire intact. Le premier rejeu direct couvre aussi
la reprise du serveur après arrêt forcé.

| Aller-retour ajouté | Départs | Première image mise en file p95 | Confirmation serveur depuis l’entrée p95 | Projection distante p95 |
| --- | ---: | ---: | ---: | ---: |
| 0 ms, connexion directe | 40 | 33,42 ms | 34,49 ms | 72,07 ms |
| 60 ms | 16 | 39,62 ms | 148,39 ms | 153,62 ms |

En direct, la première image mise en file atteint 23,64 ms au p50 et
33,78 ms au p99. Quatre départs dépassent 33 ms. Sur ces quatre cas,
le premier pas fixe se termine entre 19,80 et 21,67 ms et la mise en
file ajoute de 12,05 à 13,62 ms. Un autre départ reçoit sa confirmation
serveur après 81,98 ms, dont 65,30 ms après prise en charge de l’entrée
par la file TCP. Au profil de 60 ms, le plus lent des deux dépassements
pour l’image attend déjà 32,72 ms au premier pas fixe. Ces durées
ne localisent pas encore l’attente entre réception, simulation serveur
et lecture du client.

Le budget logiciel de 33 ms reste dépassé en Release. Le chronomètre
démarre à l’injection de la commande et s’arrête à la mise en file de
l’image, avant présentation physique. Les deux profils sont exécutés
sur le même PC. Le binaire Release utilise l’option de qualification
du runtime. Le candidat de distribution et le WAN restent à qualifier.
Reçus `lot8-release-native-target.log.receipt.json`,
`lot8-release-replay-input.json` et `lot8-release-network-series.json`.

### Deux ramassages traités ensemble

Deux clients de protocole ont amené leurs personnages à portée de la
pierre du module avant d’envoyer leurs demandes à 0,08 ms d’intervalle.
Les deux clients ont observé le même premier instantané de confirmation,
au pas 99, avec les deux résultats. Un seul inventaire contient la pierre.
La campagne relue après arrêt normal contient un seul reçu de ramassage.
Reçu `lot8-pickup-race.json`.

### Couverture de la matrice P11

| Critère | Preuve disponible | Travail de qualification restant |
| --- | --- | --- |
| N01 | Jeu exporté et installé, deux fenêtres 3D et autorité distincte sur Windows. | Rejouer sur le candidat final et avec plus de deux places. |
| N02 | TCP en boucle locale, avec délai artificiel sur plusieurs rejeux. | Admettre et reconnecter depuis deux réseaux distincts avec transport authentifié. |
| N03 | Délais de transport constants jusqu’à 120 ms et séquence périmée ignorée. | Mesurer gigue, pertes, doublons, réordre et convergence après coupure. |
| N04 | Deux demandes de la même pierre confirmées dans le même instantané. Un propriétaire et un seul reçu durable. | Intégrer ce cas à la recette du candidat final. |
| N05 | Le serveur ignore un axe hors limites et applique son propre contrôleur. | Vérifier l’autorité sur les dégâts, ressources, quantités et autres actions du RPG. |
| N06 | Ramassage confirmé et conservé après arrêt forcé, relecture et nouvelle demande. | Couvrir transfert d’objets, récompense et quête interrompue. |
| N07 | Reconnexion graphique pendant une partie et reprise de l’état de place par un nouveau client de protocole. | Rejouer avec état périmé après une coupure réseau et pendant une action durable. |
| N08 | Module de référence jouable dans sa zone de départ. | Reprise après transfert interrompu entre deux zones d’une même campagne. |
| N09 | Version et empreinte incompatibles refusées sur le serveur local. | Vérifier cadres malformés et retour des refus dans le launcher. |
| N10 | Reprise après arrêt normal et forcé, copie concurrente refusée, écriture interrompue conservée. | Qualifier les états persistants supplémentaires du parcours de référence. |
| N11 | Clés distinctes, réutilisation de place occupée refusée, limites de lecture et d’admission dans le code. | Mesurer les quotas sous saturation et tester expiration, révocation et droits d’action. |

## Lot 9 — Premier combat coopératif, Windows

La touche **F** demande une attaque de mêlée sur l’adversaire à portée.
Le client transmet l’identité de la cible. Le serveur détermine
l’attaquant à partir de la place admise. Il observe la ligne de vue
et le contact avec le même adaptateur Rapier que le jeu solo, puis
applique la portée, les dégâts, la protection et le coût d’endurance
du module. L’adversaire vaincu cesse de bloquer et d’être visible.
Les dégâts, l’endurance et les résultats sont publiés après écriture
durable. L’état de combat complet est envoyé à l’admission et lorsque
cet état change.

Le protocole de la partie passe en version 2. Le serveur refuse la
connexion d’un client version 1. Le runtime version 2 reprend la
campagne au format existant. La recette a créé une campagne avec le
binaire Release du lot 8, ramassé la pierre et repris cette même
campagne avec le nouveau runtime. Le reçu de ramassage et l’inventaire
ont été conservés. Reçus `lot9-authority-combat.json` et
`lot9-combat-migration.json`.

### Combat et reprise observés

- Le serveur refuse une attaque hors contact, puis accepte un coup de
  chaque joueur au contact de la sentinelle. Les deux fenêtres 3D
  observent la même vitalité, de 40 à 20 puis à 0, et la même endurance
  finale de 95 sur chaque place. L’hôte se reconnecte dans le même
  processus et retrouve cet état. La capture de l’hôte affiche
  **Sentinelle · Vitalité 20/40** et **Coup porté**.
- Une autre exécution traite les deux coups dans le même instantané.
  Le renvoi des deux séquences ne modifie pas l’état. Après un arrêt
  forcé, les deux coups et l’ancien ramassage sont conservés. Une
  nouvelle attaque de la sentinelle vaincue est refusée.
- Le rejeu du déplacement et du ramassage exclusif passe avec le même
  binaire que la recette graphique. Le serveur garde un seul reçu de
  ramassage après redémarrage et refuse un deuxième écrivain.

Les deux confirmations de combat observées dans les fenêtres 3D
arrivent à 48,72 et 39,71 ms après la demande. Le rejeu de mouvement
relève 26,07 ms au maximum pour la première image mise en file sur
huit départs et 82,11 ms pour la confirmation serveur la plus lente.
Ces relevés portent sur un build de développement Windows et le TCP
en boucle locale. Le lot 8 fournit la référence Release avant l’ajout
du combat.

Sources `lot9-graphics-sources.json`. Reçus
`lot9-combat-graphics/result.json`, `lot9-simultaneous-combat.json` et
`lot9-pickup-regression/result.json`. Le combat vérifié concerne une
sentinelle stationnaire. Déplacements et riposte des PNJ, sorts,
interruptions, mort du joueur et reprise, quêtes partagées et
qualification du paquet Release restent ouverts.

## Lot 10 — Quête et journal partagés, Windows

**T Parler** ouvre le dialogue proposé par le serveur au personnage
à portée. **J Journal** affiche le nom et l’état des quêtes communes.
Le panneau utilise les textes du module installé. Les flèches et
**Entrée** permettent de choisir une réponse. **Échap** ferme le
panneau. Le joueur reste immobile pendant la lecture.

Le serveur calcule les réponses proposées avec le dialogue et les
conditions écrites dans le module. Il vérifie la portée et la ligne
de vue au moment de parler et de choisir. Les choix déclenchent les
actions du domaine RPG, qui vérifie à nouveau les conditions et conserve
la récompense dans l’inventaire individuel prévu par la quête.
Le serveur écrit la campagne avant de publier le nouvel état du journal
et la confirmation au joueur. Le protocole version 3 publie ce nouvel
état dans le même instantané que les inventaires. L’identité de sauvegarde
reste en version 1. Le test du plus grand instantané prévu par les
limites documentaires passe dans le cadre TCP de 16 Kio.

Avec deux clients graphiques, l’hôte accepte **Rallumer le signal**.
Les deux joueurs vainquent la sentinelle, puis l’invité ramasse et
rapporte la pierre. Les deux journaux passent à **Terminée**. Une
récompense unique remplace la pierre dans l’inventaire de l’invité.
L’hôte retrouve cet état après reconnexion dans le même processus.
Le parcours passe en connexion directe et avec 60 ms d’aller-retour
ajoutés en boucle locale. Le premier essai avec délai laisse l’invité
hors contact au moment du coup. Le second parcours fait reculer l’hôte
après son coup pour dégager l’approche de l’invité.

Les confirmations de l’acceptation et de la remise de quête prennent
48,62 et 47,95 ms en direct, puis 115,14 et 110,37 ms avec délai ajouté.
Ce sont quatre observations d’action sur le build Windows de
développement. Le périmètre reste celui d’un seul PC.

Un essai distinct envoie deux acceptations puis deux remises au serveur.
Une seule acceptation réussit. À la remise, le serveur refuse l’hôte
sans pierre et accorde une seule récompense à l’invité. Un arrêt forcé
après confirmation, suivi d’un nouvel accès des deux joueurs, conserve
le journal terminé et la récompense. Un renvoi de la même séquence et
une nouvelle tentative de remise laissent les mêmes reçus métier.

La capture du dialogue confirme un défaut du module exporté. Le texte
source de trois répliques contient des accents mal encodés. Le module
affiche également la réponse de remise dès que la sentinelle est vaincue.
Il faut ajouter la condition de possession de la pierre pour masquer
cette réponse au joueur qui ne la porte pas. La transaction refuse
déjà la remise quand la pierre manque.

Reçus `lot10-quest-graphics/result.json`,
`lot10-quest-delay60/result.json` et `lot10-quest-authority.json`.
Compilation et contrôles dans `lot10-quest-runtime.log`,
`lot10-quest-wire-tests.log` et `lot10-module-game-tests.log`.
La suite du module compte 97 réussites et deux essais ignorés qui
demandent un module océanique installé.
`lot10-sources.json` inclut le test unitaire ajouté après compilation
du binaire utilisé par les trois recettes. Les modes de progression par
quête, les échanges et la consommation d’objets, le transfert de zone
et la qualification Release et WAN restent ouverts.

## Lot 11 — Transport QUIC natif et authentification de la session

Le runtime du module accepte la liaison QUIC sur demande explicite.
Le profil TCP de référence reste limité à la boucle locale. Le serveur
QUIC crée un certificat au lancement et publie sa partie publique en DER
hexadécimal avec l’adresse UDP. Le client reçoit cette valeur dans
`quic_certificate` et l’utilise comme seule ancre de confiance TLS.
Il n’envoie sa clé de place qu’après authentification du serveur.
La clé privée du certificat reste en mémoire. Chaque redémarrage
produit un nouveau certificat à transmettre aux clients par un canal
de confiance.

Quinn tourne sur des threads d’E/S distincts de la simulation Bevy et
du rendu. Le serveur valide l’adresse source avant d’admettre les
connexions et borne les négociations simultanées. Le protocole RPG v3
utilise un seul flux bidirectionnel ordonné avec trames inférieures à
16 Kio et files bornées. Le même code d’admission vérifie le module,
la zone, la place et sa clé. Les instantanés et commandes passent
encore par le flux fiable. La comparaison avec Lightyear et les
datagrammes de mouvement restent à faire.

Le contrôle des avis RustSec et des licences passe après mise à jour
de Tokio vers 1.53.3 et d’async-executor vers 1.14.1. La première mise
à jour applique le correctif RustSec. La seconde remplace une version
retirée du graphe Bevy. Reçu
`lot11-dependency-audit-final.log.receipt.json`.
[Avis RustSec](https://rustsec.org/advisories/RUSTSEC-2026-0386.html).

### Partie graphique et reprise

Deux processus graphiques ont joué **Rallumer le signal** sur le module
installé du Grand Plateau. L’hôte a accepté la quête. Les deux joueurs
se sont déplacés, puis ont vaincu la sentinelle. L’invité a ramassé
la pierre, l’a remise au PNJ et a reçu une récompense unique.
Le journal de l’hôte est resté **Terminé** après reconnexion. Les deux
confirmations de choix ont pris 44,84 et 48,61 ms. Le reçu
`lot11-quest-quic/result.json` contient les étapes de rejeu, les PID
et les empreintes des captures. Les personnages à l’écran utilisent
les capsules du module de qualification.

Les huit rejeux de déplacement et de ramassage, quatre par transport,
ont vérifié un seul ramassage réussi, un refus pour l’autre client
et une reconnexion au même état. Le rejeu direct QUIC a également
vérifié l’exclusion d’un second écrivain, le refus de reprendre une
écriture interrompue et la conservation du ramassage après arrêt
forcé. Les clients de la nouvelle session ont utilisé son nouveau
certificat. Les deux nouvelles tentatives de ramassage ont été refusées.
L’essai du transport vérifie le rejet d’un certificat d’une autre
session et la remise d’un message de refus en fin de flux.
La suite du module compte 98 réussites et deux essais ignorés qui
demandent un module océanique installé. Reçu `lot11-module-tests.log`.

### Mesures en jeu

Même binaire Windows de développement instrumenté, même module
installé, deux clients graphiques en qualité moyenne sur un PC.
Le serveur simule à 60 Hz. Le rejeu avec délai ajoute 30 ms par sens
via un relais local, avec l’ordonnancement de Windows et sans pertes
injectées. Le p95 est calculé sur les départs de mouvement. La mesure
d’image s’arrête à la mise en file pour présentation.

| Transport | Départs | Première image, p95 | Confirmation serveur, p95 | Projection distante, p95 |
|---|---:|---:|---:|---:|
| QUIC direct | 24 | 27,99 ms | 34,35 ms | 75,36 ms |
| TCP direct | 24 | 27,24 ms | 48,84 ms | 84,35 ms |
| QUIC, +60 ms RTT | 8 | 26,59 ms | 104,05 ms | 135,12 ms |
| TCP, +60 ms RTT | 8 | 33,24 ms | 102,88 ms | 146,71 ms |

Les 24 images directes en QUIC ont été mises en file en moins de
33 ms. La confirmation directe la plus lente est de 55,51 ms en
QUIC et 49,66 ms en TCP. Les huit départs avec délai par transport
donnent des confirmations proches. Ces séries ne suffisent pas à
généraliser le gain QUIC en conditions réelles.

Reçus `lot11-latency-comparison.json` et `lot11-replay-*/result.json`.
Le build `lot11-runtime-final.log` produit le runtime SHA-256
`9ec52feaa5b5b7080d0a67e88c668fb4d5da45a7d6054126a9eaba924f4b03af`.
Le manifeste `lot11-sources.json` a été revérifié sans changement.
Le module installé est celui du lot 10. Le rejeu a lancé le runtime
instrumenté séparément du launcher livré. L’invitation QUIC depuis
le launcher, un nouvel export Release et une partie entre deux
machines restent à qualifier.

Le contrôle automatique a refusé la suppression récursive des
essais temporaires. Le reliquat identifié est de 38,41 Mio sur E:
et de 2,08 Mio sur F:. Les reçus de qualification sont conservés
dans la campagne centrale.

## Lot 12 — Invitation réseau dans le launcher Windows

L’écran **Multijoueur** propose **Sur ce PC** et **Sur le réseau local**.
Pour le réseau local, l’hôte indique l’IPv4 privée de l’interface à utiliser.
Le launcher demande au serveur Rust d’écouter en QUIC sur cette adresse,
puis vérifie le port publié et la présence du certificat de la session.
L’invitation contient l’adresse, la clé de la place invitée et ce
certificat. **Jouer dans ma partie** et **Rejoindre** transmettent le
certificat au runtime pour authentifier le serveur. Les codes locaux
existants restent interprétés par le mode TCP en boucle locale.

Le tableau de bord conserve le nombre de places occupées, le CPU, la
mémoire, l’espace disque, les mesures de simulation et l’enregistrement.
Les contrôles Rust du launcher passent (35 tests). Le test du frontend
vérifie aussi le choix réseau, le message pour une adresse manquante,
la validation au clavier et la transmission du code complet. Le contrôle
UX statique des deux fichiers d’interface signale zéro avertissement.

La recette part de deux installations distinctes créées et vérifiées par
le service de livraison. Le paquet privé de qualification conserve les
423 fichiers du précédent export. Les deux exécutables sont remplacés
par les builds de développement de ce lot et du lot 11.
L’archive du module du Grand Plateau garde son empreinte.
Reçu `lot12-lan-windows/installations.json`.

La recette a été rejouée avec les deux exécutables Windows Release,
dans deux nouvelles installations privées vérifiées. Le launcher a
été ouvert par le service de livraison, puis piloté par l’accessibilité
Windows. **Héberger** a ouvert le port UDP sur l’adresse privée saisie.
**Jouer dans ma partie** et **Rejoindre** ont lancé deux fenêtres 3D.
Le tableau de bord a observé 0, 1, 2, 1 puis 2 places occupées. Le retour
à deux correspond à la fermeture de la fenêtre invitée et à une
nouvelle connexion depuis le launcher avec le code de la même partie.

L’hôte s’est déplacé de 3,60 m et a ramassé un objet. La capture affiche
**Objet ramassé** et un inventaire de 1. **Fermer la partie** a arrêté
l’autorité et le launcher a confirmé l’enregistrement. Le point de
reprise contient la position et un seul reçu de ramassage. À deux
joueurs, le tableau de bord a affiché 60 pas/s, 6,2 % d’un cœur logique
et 41,6 Mo de mémoire résidente dans un relevé.

Reçus `lot12-lan-release/installations.json` et
`lot12-lan-release/ui.json`. Le launcher Release a son reçu canonique
dans `lot12-windows-kit-build/`. Le runtime Release vérifié porte le
SHA-256 `3e6ac2a0237b5d0ebbc019bb598e1bfd014165866d2e2fa860883d4efdd56762`.
Le paquet d’essai remplace les exécutables dans une copie privée de
l’export précédent. L’assemblage du nouveau kit Studio, l’export
officiel, les mesures de latence de la version Release et la partie
entre deux machines restent à qualifier.

## Lot 13 — Notices du kit Release et rejeu QUIC avec pertes

Les cinq graphes Cargo ont été recalculés hors ligne à partir des
entrées épinglées du kit. L’inventaire contient 752 identités,
dont 505 dans le périmètre du moteur joueur et 298 dans celui du
launcher. Il contient 66 compléments de notices tierces et
17 rattachements aux licences du code original Forge.

Le crate `asn1-rs-impl` 0.2.0 déclare MIT/Apache-2.0 sans fournir les
textes dans son archive Cargo. Son manifeste original et ses fichiers
Rust correspondent au commit amont épinglé par le crate. Les textes
MIT et Apache de ce commit ont été ajoutés et relus par SHA-256.
La vérification d’assemblage a relu les 401 fichiers du candidat,
les sources d’application et les périmètres actuels du moteur et du
launcher. La portée reste celle d’un kit privé.
[MIT amont](https://raw.githubusercontent.com/rusticata/asn1-rs/a20e5f7319c896737ad0f2557037817b91ad854f/LICENSE-MIT) ·
[Apache amont](https://raw.githubusercontent.com/rusticata/asn1-rs/a20e5f7319c896737ad0f2557037817b91ad854f/LICENSE-APACHE).

Reçus `lot12-windows-kit-build/notice-graph.json` et
`lot12-windows-kit-build/notice-candidate.json`. Les premières
compilations du moteur et du frontend ont été interrompues avant la
production de leurs reçus. Les traces sont dans `interruption-session/`.
La reprise utilise le cache commun et le même manifeste source, revérifié.
Le processus de reprise est identifié dans `resumed-builds-process.json`.
La vérification d’interface sur le Studio du lot 5 a sélectionné le Grand
Plateau et activé l’option de coopération dans le formulaire d’export privé.

### Rejeu avec gigue et pertes

Les deux clients graphiques utilisent le runtime de développement du
lot 11 et le même module installé. Le relais ajoute indépendamment
gigue et pertes dans chaque sens, sur un PC Windows. Aucun build Forge
n’était en cours pendant ces mesures. Chaque profil a un seul rejeu.

| Profil | Aller-retour ajouté et gigue par sens | Pertes injectées client → serveur / serveur → client | Résultat |
|---|---|---|---|
| Nominal | 60 ms et ±5 ms | 4/1 153 et 6/1 168 | Déplacements, ramassage exclusif et reconnexion vérifiés. Huit départs mesurés |
| Dégradé | 120 ms et ±15 ms | 26/1 097 et 15/991 | Ramassage exclusif et reconnexion observés. Sept départs sur huit mesurés |

Au profil nominal, la confirmation serveur va de 87,63 à 211,68 ms,
avec une médiane par rang de 93,12 ms. Le premier mouvement jusqu’à
la mise en file de l’image atteint 33,85 ms au p95 et la projection du
joueur distant atteint 205,65 ms au p95. Ces deux mesures dépassent
les budgets proposés de 33 et 150 ms. Le départ le plus lent prend
195,40 ms entre la mise en file de l’entrée et la confirmation,
après un premier pas local à 16,27 ms. Le RTT applicatif au moment
de chaque départ reste à instrumenter.

Au profil dégradé, le serveur voit l’hôte revenir 129 pas après le
début de la déconnexion, soit environ 2,15 s à 60 Hz. Le premier des
deux déplacements programmés après la déconnexion tombe dans cette
fenêtre. L’hôte garde un objet et l’invité zéro. Le contrôle des huit
départs reste en échec pour ce profil.

Reçus `lot13-reprise-quic-impairment-summary.json` et
`lot13-reprise-quic-{nominal,degraded}/`. Les résultats fournissent
un témoin avant la séparation du mouvement et des commandes fiables.

## Lot 14 — Continuité de la partie et reprise depuis le launcher Release

La recette réutilise les deux installations privées Release du lot 12,
sur un PC Windows et son interface Ethernet privée. Le point de reprise
initial correspond à l’empreinte du lot 12. La copie de preuve préserve
ses octets avant de poursuivre la campagne de qualification.

Depuis **Héberger**, le serveur accepte d’abord l’invité avec zéro
client de jeu lancé sur le poste hôte. L’hôte lance ensuite son client
puis ferme sa fenêtre 3D. Le tableau de bord revient à **1/2**.
Le PID du serveur et celui du client invité restent actifs. L’invité
se déplace de **3,65 m**, et **Fermer la partie** confirme l’écriture
de la campagne alors que le client invité est encore ouvert.

Le launcher redémarre le serveur sous un nouveau PID et génère un
nouveau certificat QUIC. L’invité rejoint avec le nouveau code.
Après le second arrêt propre, ses coordonnées horizontales correspondent
exactement au point de reprise précédent. La campagne conserve aussi
l’inventaire de l’hôte et le reçu unique du ramassage.

Reçus `lot14-lan-dedicated-resume/result.json` et
`lot14-lan-dedicated-resume/integrity.json`. La recette qualifie
la continuité après fermeture du client hôte et la reprise de campagne
via le launcher. Le tableau de bord reste ouvert pour administrer le
serveur. La recette entre deux machines, l’entrée graphique serveur
autonome et le paquet issu du nouvel export Studio restent ouverts.

## Lot 15 — Comparaison des deux transports pour le mouvement

Le test utilise Quinn avec TLS et des messages synthétiques à cadence
cible de 60 Hz. Il compare le flux ordonné pour tous les messages aux
datagrammes séquencés pour le mouvement et au flux fiable pour les
commandes. Les deux variantes utilisent les mêmes tailles de messages
et les mêmes profils du relais local. Chaque cellule réunit trois
rejeux de 480 départs et 16 commandes. L’ordre des essais alterne.
La compilation du kit tournait en parallèle. [Datagrammes QUIC, RFC 9221](https://www.rfc-editor.org/rfc/rfc9221.html).

La confirmation de mouvement est mesurée sur l’horloge monotone du
client. Elle arrive à la réception du premier état qui couvre la
séquence de départ. Une mise à jour plus récente peut donc couvrir une
position perdue ou écartée. Le tableau donne la médiane des trois p95
pour chaque variante et l’étendue des confirmations exactes.

| Profil | Flux ordonné, p95 médian | Datagrammes, p95 médian | Confirmations exactes avec datagrammes |
|---|---:|---:|---:|
| 60 ms, gigue ±5 ms, pertes 0,5 % par sens | 138,44 ms | 94,55 ms | 472 à 475 sur 480 |
| 120 ms, gigue ±15 ms, pertes 2 % par sens | 343,60 ms | 202,30 ms | 396 à 415 sur 480 |

Chaque rejeu couvre les 480 séquences de mouvement et les 16 commandes
reçoivent un acquittement unique. Au profil dégradé, le p95 des commandes
avec mouvement sur datagrammes varie de 159,67 à 404,53 ms. Les délais
de ces commandes restent sensibles au réseau et justifient une
instrumentation distincte en jeu.

Le relevé `lot15-transport-probe.json` conserve les douze essais,
les compteurs du relais et les empreintes du pilote. Le résultat
oriente le prochain candidat vers des positions périssables séparées
des effets durables. Le rejeu des déplacements, collisions, actions et
reconnexions dans le runtime du jeu doit qualifier cette séparation.

## Lot 16 — Latence visuelle sur le jeu privé Release installé

Le paquet privé du lot 12 et son module Grand Plateau ont été vérifiés
puis installés dans deux racines avec des profils neufs. Les deux clients
graphiques de distribution ont rejoint l’autorité Rust en QUIC sur la même
interface IPv4 privée Windows. Le tableau de bord a suivi la suite
`0, 1, 2, 1, 2`. Le profil invité contient les démarrages de deux sessions
graphiques à 28,56 s d’écart. Le jeu s’est arrêté après la confirmation
de sauvegarde du launcher. Le point de reprise vérifié montre 3,65 m de
déplacement depuis l’apparition, un reçu de ramassage et une unité dans
l’inventaire du seul hôte.

Le pilote Windows envoie un code clavier puis éprouve la stabilité du
marqueur du joueur dans chaque fenêtre. Il mesure, avec une seule
horloge locale, le délai jusqu’à la première capture composée du bureau
où ce marqueur s’est déplacé d’au moins un pixel sur la vue réduite à
256 × 192. Deux fenêtres de 1 200 × 800 étaient visibles avec une Radeon
RX 7800 XT. La compilation du frontend Studio tournait en parallèle.

| Vue | Départs | p50 | p95 et maximum |
| --- | ---: | ---: | ---: |
| Hôte qui envoie le mouvement | 12 | 108,33 ms | 191,41 ms |
| Invité qui observe le mouvement | 12 | 121,89 ms | 139,02 ms |

Ce délai inclut le suivi de caméra ou l’interpolation et la capture du
bureau. Le plus grand intervalle de capture atteint 41,27 ms. Les deux
vues ont des références visuelles différentes. Le p95 sur 12 départs
correspond au maximum. Le lot ne qualifie ni le budget d’entrée vers
première image du runtime, ni le délai physique de l’écran, ni le WAN.

Le pilote d’interface a échoué sur `Get-FileHash` après la fermeture
confirmée et avant son reçu final. La vérification indépendante relie
les mesures, les deux installations, les démarrages graphiques de
l’invité et le point de reprise à `lot16-release-visual-verified/result.json`.
Le pilote préparé pour le prochain export calcule désormais le SHA-256
directement et conserve l’état de la mesure visuelle dans le reçu Studio.
Le nouveau runtime Release du kit canonique a compilé, avec le SHA-256
`18aa002c73019937441d3e07e6b18c2613b8ce231178674eea5fe759808c3922`.
Le frontend Studio, l’assemblage et l’export restent en cours.

## Lot 17 — Kit Windows privé et parcours par l’installateur graphique

Le kit canonique Windows a été assemblé à partir des reçus de compilation
du runtime et du launcher Release. La relecture a vérifié ses 445 fichiers
(148 539 151 octets), le manifeste, les notices et les marqueurs de
compatibilité coopérative des deux exécutables. Le reçu conserve le statut
`PRIVATE_STAGED_ONLY`. Son SHA-256 est
`972fa73da54ee397c18544dda29e2b89182eddd99df5ce28e1a45625099e784f`.
Le SHA-256 du manifeste du kit est
`6af3969e945ef5e16fe07e90d4f61d4099fb981c617f9b6ebd88efd157c4533d`.
La compilation de Studio réutilise ce kit après relecture du reçu.

Le parcours d’installation a été éprouvé avec le paquet privé du lot 5
dans une destination neuve. Le vrai `Installer.exe` a accepté le dossier,
affiché sa confirmation et produit `Jouer.exe`. La vérification native
du manifeste installé a réussi. `Jouer.exe` a lancé l’exécutable de
l’installation et une fenêtre est apparue. Le reçu
`lot17-installer-pilot.json` identifie le paquet, les exécutables et les
processus. La recette du prochain export Studio utilise désormais ce
parcours graphique pour les deux installations, puis ouvre les deux
lanceurs par leur fichier `Jouer.exe` avant le jeu coopératif.

## Lot 18 — Connexion de l’invité dégradée sur deux clients Release

Deux installations du paquet privé du lot 12 ont joué une partie avec
le runtime `3e6ac2a0237b5d0ebbc019bb598e1bfd014165866d2e2fa860883d4efdd56762`.
Le serveur, le client hôte et le client invité tournaient sur le même
PC. Le client hôte utilisait son lien QUIC direct. Un relais local
introduisait sur la seule connexion invitée un aller-retour nominal
de 60 ms, une gigue de ±5 ms et une probabilité de perte de 0,5 % par
sens. Le relais a effectivement écarté 6 paquets sur 2 070 à l’aller et
8 sur 2 086 au retour. Le p95 du délai de chaque traversée mesuré par
le relais était de 38,22 ms à l’aller et 40,49 ms au retour.

L’invité s’est déplacé de 3,71 m selon la position de campagne, a reçu
la confirmation « Objet ramassé » dans sa fenêtre, puis a quitté et
rejoint la partie par le même relais. Le tableau de bord a suivi
`0, 1, 2, 1, 2`. Une seule interaction est enregistrée, avec une unité
dans l’inventaire de l’invité et aucune dans celui de l’hôte.

| Vue du mouvement initié par l’invité | Départs | p50 | p95 et maximum |
| --- | ---: | ---: | ---: |
| Fenêtre de l’invité qui agit | 12 | 96,98 ms | 110,95 ms |
| Fenêtre de l’hôte qui observe | 12 | 165,35 ms | 186,97 ms |

Le pilote mesure le déplacement du marqueur dans la première capture
du bureau qui montre le changement. L’intervalle maximal entre deux
captures atteint 41,70 ms. L’optimisation du frontend Studio tournait
en parallèle. Ces mesures caractérisent une visibilité sur ce PC sous
charge, avec un seul lien dégradé. La recette WAN et les budgets de
simulation, confirmation et projection du plan restent à qualifier.

Le premier essai a été interrompu parce que le relais écrasait sa
propre adresse de filtrage et ignorait les nouveaux datagrammes. La
reprise a revérifié les deux installations et l’absence de point de
reprise de jeu, puis a rejoué la séquence avec le relais corrigé.
Le reçu `lot18-release-guest-nominal-retry/result.json` relie les sept
preuves relues et les empreintes du runtime, des pilotes et du module.

Le frontend Studio a produit son reçu `prepare-frontend-result.json`
au statut `BUILD_ONLY`. La compilation native de Studio a démarré
après revalidation du kit privé. Le nouvel export reste à exécuter.

## Lot 19 — Reprise automatique du client après une coupure

Deux installations privées Release du Grand Plateau et l’autorité
Rust ont tourné sur le même PC Windows. L’hôte avait une connexion
QUIC directe. L’invité utilisait le relais nominal du lot précédent,
avec une coupure des deux sens de 8 062 ms. Le relais a écarté 31
paquets à l’aller et 24 au retour pendant la coupure. Le tableau de
bord est passé de deux à un joueur, puis est revenu à deux joueurs
3,21 s après la réouverture observée du relais. Ce délai est issu des
observations du pilote d’interface et comprend leur rafraîchissement.

Le client invité a conservé le même processus graphique. Sa fenêtre
affichait « Partie rejointe » et son inventaire contenait une unité.
Le checkpoint final montre un déplacement supplémentaire de 1,95 m
après la reprise. Les points de reprise avant et après la coupure
contiennent le même identifiant de commande et le même reçu de
ramassage. Le rapport `lot19-release-outage/result.json` identifie
l’ensemble des neuf preuves et les quatre pilotes utilisés. Cet essai
couvre la coupure du lien invité après confirmation d’un ramassage.

Un codec Rust isolé pour le mouvement a été vérifié sur quatre tests.
Il encode une entrée en 30 octets et une mise à jour de deux positions
en 81 octets, hors en-têtes QUIC et UDP. Les tests vérifient la taille,
les valeurs analogiques, les paquets incomplets, les doublons et le
désordre. La mise à jour conserve la révision de présence pour éviter
de mélanger positions et changements d’admission. Le candidat
`lot19-motion-codec.rs` reste sous le temporaire partagé avec le
SHA-256 `f1259757891a8f168f5a1fecb4f6485bd1055ae414f49783c1e8f355d68a8511`.
Son intégration au runtime attend le reçu natif de Studio afin de
préserver les entrées de la compilation en cours.

## Lot 20 — Nouvel export Studio et partie Release installée

Studio natif Release a compilé sur les entrées épinglées avec le kit
privé validé au lot 17. Dans son interface, l’option coopérative était
disponible et décochée par défaut. La recette l’a cochée puis a utilisé
« Créer les paquets privés ». Studio a confirmé l’export de
`Installer.exe`, `game.forgepack` et du module Grand Plateau. Le kit
annoncé par l’export correspond au manifeste épinglé de la compilation.

Le premier contrôle a comparé à tort le manifeste de transport neuf au
manifeste historique et s’est arrêté après l’installation graphique
de l’hôte. La reprise a vérifié l’empreinte du module déclarée dans le
nouveau candidat, puis comparé les zones, les assets et les visuels
avec le module historique. Ces trois ensembles sont identiques. Le
nouveau manifeste de transport est
`4ef05926c477c40f98ce628df8f029cae79c989a89d0a447b677870c496e0a33`.
L’installateur graphique a reconnu l’installation hôte existante et
effectué l’installation invitée. Deux profils distincts ont ouvert
leur launcher installé par `Jouer.exe`.

Les deux fenêtres de jeu ont partagé en QUIC une instance Rust sur le
même PC Windows. Le déplacement de l’hôte atteint 3,59 m. Le retour de
l’invité a fait passer le tableau de bord de deux à un puis à deux
joueurs. L’arrêt a confirmé la sauvegarde. La relecture du point de
reprise montre un seul reçu de ramassage et les inventaires `1, 0`.
Le SHA-256 du runtime Release testé est
`18aa002c73019937441d3e07e6b18c2613b8ce231178674eea5fe759808c3922`.

| Vue du mouvement initié par l’hôte | Départs | p50 | p95 et maximum |
| --- | ---: | ---: | ---: |
| Fenêtre de l’hôte | 12 | 97,35 ms | 195,87 ms |
| Fenêtre de l’invité | 12 | 125,73 ms | 166,91 ms |

Les observations mesurent la première capture du bureau qui montre un
déplacement du marqueur. L’intervalle maximal de capture est de
45,31 ms. Cette recette établit le parcours Studio, installation et
partie locale. Les budgets techniques du mouvement et de la simulation,
la recette sur machines distinctes et la qualification finale du plan
restent ouverts. Reçus `lot13-studio-export/result.json` et
`lot13-studio-export/checkpoint-integrity.json`.

## Lot 21 — Séparer le mouvement et les actions dans le runtime QUIC

Le runtime négocie les datagrammes QUIC quand les deux extrémités les
prennent en charge. Les commandes de mouvement de 30 octets et les
positions de 81 octets sont séquencées. Le transport borne la file et
retient la mise à jour reçue la plus récente. Le flux fiable porte
l’admission, les changements de présence, les actions, les sauts et
les changements durables. Le serveur valide les entrées fiables et les
mouvements par leurs propres séquences. Une action retardée reste donc
applicable avec un mouvement plus récent déjà traité. La révision de
présence empêche un datagramme de réintroduire un ancien joueur.

Le TCP local et les pairs QUIC sans datagrammes utilisent le flux
historique. Le format de campagne est indépendant du transport.
Les tests du runtime ont donné 106 succès et deux tests d’eau ignorés
qui requièrent leurs données dédiées. Ils couvrent entre autres un
vrai aller-retour Quinn, le repli sur flux, le désordre, le rejet d’une
révision de présence périmée et l’action fiable arrivée après une
position plus récente. Reçus `lot21-datagram-module-tests-final.log`
et `lot21-datagram-runtime.log`.

Douze rejeux ont démarré deux clients graphiques à partir du module
exporté au lot 20. Le même binaire de qualification
`2462a0478b3a90a279fc689f51aaee52782e2e65c88f3d732c4046aee6357601`
a testé les deux modes. L’option de qualification force le flux
unique pour établir la référence. Chaque paire utilise le même profil,
la même graine et la même séquence d’actions. L’ordre des modes alterne.
Le relais s’applique aux deux clients, sur le même PC Windows. Tous
les rejeux vérifient les déplacements, le ramassage accepté une fois,
le refus du concurrent et la reprise de l’inventaire après reconnexion.

| Profil et mesure | Flux QUIC unique, p95 | Mouvement sur datagrammes, p95 |
| --- | ---: | ---: |
| Nominal, première image locale mise en file | 28,45 ms | 32,84 ms |
| Nominal, confirmation du mouvement | 131,42 ms | 131,83 ms |
| Nominal, projection chez le joueur distant | 151,38 ms | 147,82 ms |
| Dégradé, confirmation du mouvement | 415,35 ms | 184,47 ms |
| Dégradé, projection chez le joueur distant | 385,36 ms | 217,90 ms |

Chaque cellule regroupe 24 départs provenant de trois parties. La
première image est observée à la mise en file Bevy. Les essais ne
mesurent pas cette étape avec une sonde d’écran physique. Le profil
nominal correspond à 60 ms d’aller-retour ajouté, une gigue de ±5 ms
et 0,5 % de pertes par sens. Le profil dégradé ajoute 120 ms, ±15 ms
et 2 %. Le gain de confirmation apparaît surtout dans le profil
dégradé. La qualification Release, les corrections de position,
l’endurance et la recette sur deux machines restent à compléter.
Reçu `lot21-motion-comparison/result.json`.

Deux parties supplémentaires ont mélangé les binaires de qualification
ancien et nouveau, avec d’abord le serveur ancien puis le client invité
ancien. Les deux recettes valident déplacement, ramassage exclusif et
reconnexion. Reçus `lot21-mixed-server/result.json` et
`lot21-mixed-invite/result.json`. La compilation du runtime Windows
Release a démarré sur le checkout commun. Son suivi est conservé dans
`lot21-release-module-build`.

## Lot 22 — Débit par joueur et cadence de l’autorité

Deux parties de 83 s ont utilisé les mêmes deux clients graphiques,
le binaire de qualification du lot 21 et le module du nouvel export
Studio. Un relais par joueur a mesuré 45 secondes avec les deux places
occupées, hors admission et reconnexion, sous le profil nominal émulé
de 60 ms d’aller-retour, ±5 ms de gigue et 0,5 % de pertes par sens. Le
débit additionne les octets QUIC reçus par le relais, 20 octets IPv4 et
8 octets UDP par paquet. Les pertes imposées et les retransmissions
sont comptées. La compilation Windows Release tournait en parallèle.

| Mesure | Flux QUIC unique | Mouvement sur datagrammes |
| --- | ---: | ---: |
| Montée moyenne par joueur | 105,81 à 107,01 kbit/s | 46,11 à 46,76 kbit/s |
| Descente moyenne par joueur | 259,91 à 260,48 kbit/s | 71,39 à 72,39 kbit/s |
| Plus forte montée sur une seconde | 111,50 kbit/s | 48,37 kbit/s |
| Plus forte descente sur une seconde | 266,54 kbit/s | 74,38 kbit/s |
| Cadence médiane de l’autorité | 60,00 pas/s | 60,00 pas/s |
| Plus haut p99 du temps de travail parmi les fenêtres d’une seconde | 10,75 ms | 11,19 ms |
| Échéances dépassées pendant la mesure | 0 | 0 |

Les deux parties ont enregistré un seul ramassage, avec refus du
second joueur et retour de l’hôte après reconnexion. Les débits moyens
de la variante datagrammes restent sous les budgets proposés de
64 et 256 kbit/s dans cette scène et avec deux joueurs. La cadence et
le p99 décrivent la fenêtre locale de 45 secondes. L’endurance, la
comparaison du coût de la GUI et la montée en charge gardent leurs
propres critères. Reçu `lot22-bandwidth-r2/result.json`.

La vérification de réutilisation des notices a comparé les manifests
et verrous Cargo épinglés et recalculé hors ligne les deux graphes
Windows. Le bundle couvre le runtime (505 paquets) et le launcher
autonome (298 paquets). Les 401 fichiers de notices et les 25 éléments
du dossier de source applicative sont admis au prochain assemblage.
Reçu `lot21-release-module-build/notice-reuse-preflight.json`.

La chaîne `lot22-studio-chain.ps1` attend la fin du runtime Release
identifié par PID et heure de départ. Elle requiert un reçu stable
avant la compilation du launcher, l’assemblage privé, le build de
Studio, l’export graphique et la recette des deux installations. Le
suivi `lot21-release-module-build/export-chain-process.json` identifie
le processus actif et son journal.

## Lot 23 — Fermeture et réouverture du launcher hôte

L’installateur graphique du lot 20 a fourni deux installations et
profils isolés. Après ouverture par `Jouer.exe`, les deux clients ont
rejoint le même serveur Rust en QUIC. L’hôte a ramassé l’objet. Le
passage du launcher vers l’accueil a masqué le tableau de bord. Pendant
ce passage l’invité s’est déplacé de 3,68 m selon les points de reprise.
Au retour sur Multijoueur, le même serveur affichait deux joueurs.

La fermeture a été demandée par Échap puis « Quitter ». Le processus
du launcher avait quitté à la première observation à 223,5 ms. Le
serveur et l’invité étaient toujours actifs après 8,96 s, sans demande
d’arrêt observée. La capture de l’invité montre toujours « Partie
rejointe » et deux joueurs. Le launcher rouvert par `Jouer.exe` a
proposé « Héberger » et n’a pas rattaché cette instance. Le pilote a
ensuite arrêté proprement son serveur par le signal de la session.
Le point de reprise conserve le même reçu de ramassage et le
déplacement de l’invité. Reçu `lot23-authority-window-r2/result.json`.

Cette recette établit la continuité de la partie quand l’interface
disparaît. La reprise de l’administration sur le même serveur reste
ouverte. Le launcher garde actuellement l’instance `Authority` dans
sa mémoire. Une réouverture exige un attachement local à l’autorité
du bon jeu, de la bonne campagne et de la génération en cours. La
comparaison mémoire avec les compteurs système reste aussi à rejouer.
Le pilote a lu 40 726 528 octets de mémoire résidente du processus.
Les valeurs du tableau de bord n’étaient pas exposées par les
identifiants d’accessibilité utilisés par le pilote.

Le premier lancement du pilote s’est arrêté avant le ramassage sur
la lecture du journal serveur ouvert en écriture. La reprise utilise
une lecture partagée et revérifie les deux installations ainsi que
l’absence de point de reprise de jeu avant de recommencer.

## Lot 24 — Kit Release optimisé et prototype de rattachement

Le runtime Windows Release avec datagrammes a terminé sur les entrées
épinglées. Son SHA-256 est
`757a582a07579e3c5db76871007f7d27046dc03a011d7c2046298ab591ac6998`.
La première chaîne s’est arrêtée avant le build du launcher parce que
la commande de cette étape utilisait `--shared-jobs`. La reprise
utilise `--launcher-jobs`, les chemins explicites du cache et du
frontend, et le même runtime déjà vérifié. Elle a produit le launcher
Release puis assemblé le kit privé de 445 fichiers. Le manifeste du kit
est `98affac7870b726dbff6010cb6de966c856b022e9be2fbf436f71e81d42c7f14`.
Les empreintes des deux exécutables dans le kit correspondent à ses
reçus. La chaîne `export-chain-r2` a démarré le frontend Studio.

Un prototype Rust isolé fait porter le point de lecture de l’état par
l’autorité, sur la boucle IPv4 locale. Le serveur remplace le dernier
instantané sans attendre un lecteur. Chaque demande utilise le jeton de
génération et un défi de lecture distinct. Quatre tests valident la
lecture après fermeture du premier client, le rejet d’une réponse
ancienne, le refus d’une autre génération et la survie du service
après un paquet trop grand. Le reçu
`lot24-authority-status-prototype.json` épingle le code temporaire et
les résultats. L’intégration doit lier le point de lecture à la
campagne et au module installés, puis rétablir l’arrêt explicite depuis
le launcher rouvert. Le prototype ne constitue pas une recette du
jeu exporté.

## Lot 25 — Ressources du serveur et recette Release du nouvel export

Sur le jeu Release du lot 20 installé, sept relevés du tableau de
bord avec deux clients graphiques connectés ont montré 60 pas/s.
Le plus grand écart avec Windows vaut 0,033 Mo pour la mémoire
résidente et 0,045 Go pour l’espace libre du volume de campagne.
Le CPU moyen affiché est de 2,44 % d’un cœur logique, avec 2,48 %
calculés par Windows sur la durée globale de l’essai. Les deux
fenêtres d’échantillonnage du CPU diffèrent. Le bouton « Fermer
la partie » a arrêté le serveur et confirmé l’enregistrement.
Reçu `lot25-dashboard-resources/result.json`.

Studio Release a créé l’export privé du kit de datagrammes avec le
runtime `757a582a07579e3c5db76871007f7d27046dc03a011d7c2046298ab591ac6998`.
L’installateur graphique a créé deux installations neuves. Leurs
`Jouer.exe` ont ouvert les deux clients, en QUIC sur le même PC. La
recette directe montre 3,65 m de déplacement de l’hôte, un ramassage
durable, un départ et un retour de l’invité. Le point de reprise
vérifié contient les inventaires `1, 0`. Reçus
`lot22-studio-export/result.json` et `lot22-studio-export/checkpoint-integrity.json`.

Une seconde recette a installé le même export dans deux nouveaux
profils avec le profil nominal émulé sur le seul lien invité. L’hôte
est resté en QUIC direct. L’invité s’est déplacé de 3,68 m, a ramassé
l’objet et s’est reconnecté par le même relais. Le serveur a sauvegardé
un seul reçu, dans l’inventaire de l’invité. Le relais a écarté
12 paquets à l’aller et 13 au retour pendant la partie. Sur 26,09 s
de mesure, le débit IP/UDP/QUIC est de 47,20 kbit/s en montée et
71,55 kbit/s en descente sur la connexion de l’invité.

| Essai et vue | Départs | p50 du mouvement visible | p95 |
| --- | ---: | ---: | ---: |
| Direct, hôte qui agit | 12 | 102,75 ms | 166,68 ms |
| Direct, invité qui observe | 12 | 131,64 ms | 152,82 ms |
| Nominal, invité qui agit | 24 | 97,06 ms | 111,61 ms |
| Nominal, hôte qui observe | 24 | 156,63 ms | 167,39 ms |

Ces mesures portent sur le premier changement du marqueur dans la
capture du bureau. Le plus grand intervalle de capture est de 50,50 ms
en direct et 40,65 ms sur le second essai. L’émetteur du mouvement et
la route diffèrent entre les deux essais. Le p95 de la capture du
bureau ne valide pas le délai de mise en file Bevy ou celui de l’écran
physique. Le reçu `lot25-release-guest-nominal/result.json` relie les
mesures et le point de reprise au paquet Release exact. La recette
sur deux machines, le rattachement du launcher et les autres critères
de la matrice Gate 8 restent ouverts.

## Lot 26 — Reprendre l’administration d’une partie en cours

Le serveur Rust tient un verrou d’autorité pour la campagne et publie son
point de contrôle sur la boucle IPv4 locale. Le launcher vérifie le profil
du jeu installé, la génération du serveur et une réponse fraîche avant de
réafficher le tableau de bord. Il retrouve le code d’invitation existant et
peut demander la fermeture. Le serveur confirme la sauvegarde après l’écriture
du point de reprise de campagne. La télémétrie reste hors du pas de simulation.

Le module de jeu issu de Studio a été réutilisé octet pour octet dans un
paquet privé avec les deux exécutables Debug de qualification. Deux
installations et deux profils distincts ont ouvert des clients graphiques
en QUIC sur le même PC Windows. L’hôte a ramassé l’objet. L’invité a
parcouru 3,65 m avec le tableau de bord masqué. À 8,93 s après la fermeture
du launcher, le serveur et l’invité étaient encore actifs. Le nouveau
launcher a retrouvé le même PID serveur, le même code d’invitation et
les deux joueurs connectés. « Fermer la partie » a confirmé l’enregistrement
et le processus serveur a quitté avec le code 0. Le point de reprise final
contient les mêmes deux joueurs, la position de l’invité et un seul reçu
de ramassage, identique à celui de la première sauvegarde.

Le reçu `lot26-authority-window-r2/result.json` a pour SHA-256
`852d8502099ec18429b4357ddcd6688b136cfa0c5419f5eb1252e545b0964a9e`.
Les tests Rust ont donné 6 réussites pour le canal local et son registre,
106 pour le runtime de module et 27 pour le launcher. Deux tests d’eau
sont ignorés dans la suite runtime.

Le rattachement est qualifié dans ce paquet Debug. Son rejeu depuis un
nouvel export Studio Release, avec les mesures et la reconnexion dans la
même recette, reste à enregistrer. La campagne Gate 8 reste ouverte.

## Lot 28 — Reprise graphique après arrêt inopiné du serveur

Les deux installations privées Debug du lot 26 ont été revérifiées.
Le launcher a rouvert leur campagne sauvegardée. Les deux clients
graphiques ont rejoint la partie sur le même PC Windows. Après la
fermeture et la réouverture du launcher hôte, le pilote a interrompu
le seul processus serveur de cette campagne isolée. Le tableau de bord
rattaché a signalé l’arrêt inopiné. Le registre local de cette génération
indiquait une sauvegarde finale absente. Le point de reprise de campagne
avait la même empreinte SHA-256 avant et après l’arrêt.

L’hôte a rouvert la campagne depuis le même launcher. La nouvelle
instance serveur a admis de nouveau les deux clients graphiques. Le
point de reprise contient les mêmes identifiants de joueur et le même
reçu de ramassage. L’invité a parcouru 3,74 m après la reprise. L’arrêt
depuis l’interface a confirmé l’enregistrement et la nouvelle autorité
a quitté avec le code 0.

Reçu `lot28-crash-restart/result.json`, SHA-256
`6c6549748d9e7fb171fee0d4da0e1f1c43795471700ceb0b4355013be50c04ad`.
L’arrêt intervient sur une campagne déjà sauvegardée. L’interruption
pendant l’écriture d’un effet durable suit un scénario distinct.

## Lot 29 — Échec de sauvegarde et reprise de la campagne installée

Sur le même paquet Debug installé, le pilote a placé un fichier de
sauvegarde partiel dans le profil isolé pendant que le serveur était
actif. La fermeture demandée depuis le launcher a affiché un échec.
Le serveur a quitté avec le code 1. La sauvegarde validée et le fichier
partiel ont conservé leur empreinte. Une nouvelle demande « Héberger »
a affiché le motif d’écriture interrompue et a laissé les deux fichiers
intacts.

Le pilote a déplacé le fichier injecté hors du dossier de sauvegarde
et rouvert la campagne. « Fermer la partie » a alors confirmé
l’enregistrement. Les deux personnages, les inventaires et l’unique
reçu de ramassage sont conservés. Le plus grand écart de position
après reprise et nouvel arrêt vaut 0,00000066 m au repos.

Reçu `lot29-save-failure/result.json`, SHA-256
`fddc4e428d6d4c0e1e250242afffcd6f4b6f23711f6ed28ccd3439b640d2972c`.
Le pilote est intervenu sur le fichier injecté. La reprise de la dernière
sauvegarde validée depuis le launcher reste à implémenter et à qualifier.

## Lot 30 — Intervalle d’échantillonnage de la latence visible

Les traces brutes Release des lots 22 et 25 ont été relues et rapprochées
de leurs empreintes dans les reçus. Pour chaque départ, le pilote a gardé
l’heure de fin de la dernière capture en dessous du seuil de mouvement
et la première capture au-dessus de ce seuil.

| Essai et vue | Départs | p95 dernière capture sous le seuil | p95 première capture au seuil | p95 largeur de l’intervalle par départ |
| --- | ---: | ---: | ---: | ---: |
| Direct, hôte qui agit | 12 | 131,59 ms | 166,68 ms | 39,78 ms |
| Direct, invité qui observe | 12 | 130,12 ms | 152,82 ms | 39,66 ms |
| Nominal, invité qui agit | 24 | 83,31 ms | 111,61 ms | 35,95 ms |
| Nominal, hôte qui observe | 24 | 140,35 ms | 167,39 ms | 39,17 ms |

Les temps concernent la fin des captures du bureau. Le seuil spatial
du marqueur et la cadence de capture entrent dans la mesure.
Le reçu `lot30-visual-sampling-intervals.json` porte le SHA-256
`0835030a1e45e2523350bdad3533495aa299c285a15b95851b4a0a78480f914e`.

## Lot 27 — Partie Release exportée et administration reprise

Studio Release a créé un nouvel export privé. Le kit assemble le
runtime `8103a6bec03c570021068baaf3235c4cc613ec2a2e1a827989e2a20b3308bd5c`
et le launcher `0f547e4e403ff30aad55c769c1d696a48a5c05ec3f3385a8b7459bf310f88feb`.
Le manifeste de l’application exportée est
`be816a20e2fb5c62df270449a051208e923f980032b7dacf50b8609c862e5365`.
L’installateur graphique a créé les deux installations. Leurs
`Jouer.exe` ont ouvert les deux clients graphiques sur le même PC
Windows, en QUIC direct sur son interface privée.

Le serveur a enregistré 3,45 m de déplacement de l’hôte et un seul reçu
de ramassage. La présence suit `0,1,2,1,2` pendant le départ puis le
retour de l’invité. Le serveur est resté actif après la fermeture du
launcher. Le même code d’invitation et les deux joueurs sont réapparus
dans le launcher rouvert. L’arrêt depuis cette fenêtre a confirmé la
sauvegarde et le processus serveur a quitté avec le code 0.

Sur 12 départs de mouvement, le p50/p95 du premier changement visible
dans la capture du bureau est de 110,14/167,48 ms chez l’hôte qui agit
et de 139,09/174,48 ms chez l’invité qui observe. Le plus grand
intervalle de capture est de 42,48 ms. La résolution et le seuil de
détection du marqueur entrent dans la mesure.

Reçu `lot27-studio-export/result.json`, SHA-256
`81f274953694888f7bf07d07876967013368a7b5435f43641ef2d2a81ef7ec2b`.
Le résultat relie l’installation, les deux vues de la partie, le point
de reprise et la trace de latence aux exécutables Release exacts.

## Lot 31 — Reprendre une sauvegarde depuis le launcher

L’écran Multijoueur propose « Reprendre la sauvegarde » lorsque le
profil contient une sauvegarde validée et un fichier partiel. Le serveur
vérifie leur identité sous le verrou de campagne et valide le point de
reprise sur le module installé. Il archive les deux fichiers puis ouvre la
partie depuis le point de reprise validé.

La recette utilise le module du nouvel export Studio et deux installations
du paquet Debug de qualification sur le même PC Windows. L’arrêt ayant
rencontré le fichier partiel a laissé la sauvegarde intacte. Après
réouverture du launcher, l’action de reprise a été déclenchée au clavier,
avec le fichier partiel toujours en place. Les deux clients ont rejoint
la campagne. Le contenu des deux archives correspond aux originaux.
L’invité a parcouru 3,68 m, l’unique reçu de ramassage a été conservé
et l’arrêt via le launcher a confirmé l’enregistrement.

Reçu `lot31-recovery-ui-r2/result.json`, SHA-256 `79e7b0f05a2b1ea447369f411060fd548756728a4d26ecda17e0f21ef13f839c`.
Le runtime a passé 106 tests et le launcher 27. Le contrat du frontend
et le contrôle UX ont également été exécutés. La reprise après écriture
interrompue du lot 31 a été testée avec ses nouveaux exécutables Debug.

## Lot 32 — Effet du mode de présentation sur la première image

Six rejeux graphiques ont comparé FIFO et présentation immédiate. Chaque
paire utilise le même exécutable Debug, le module de l’export Studio, le
même profil réseau et la même graine sur un PC Windows. Le profilage CPU
est activé des deux côtés. Les six parties ont accompli le ramassage
exclusif, le départ de l’hôte et son retour avec son inventaire.

| Profil | Mode | Départs | p95 entrée de rejeu → premier pas | p95 entrée de rejeu → image mise en file | p95 déplacement → image mise en file |
| --- | --- | ---: | ---: | ---: | ---: |
| LAN émulé | FIFO | 8 | 20,95 ms | 33,22 ms | 13,49 ms |
| LAN émulé | Immédiat | 8 | 17,08 ms | 25,06 ms | 13,50 ms |
| Nominal émulé | FIFO | 16 | 33,11 ms | 40,66 ms | 14,14 ms |
| Nominal émulé | Immédiat | 16 | 22,73 ms | 34,96 ms | 15,57 ms |

L’écart apparaît avant le premier pas. La mise en file après le premier
déplacement varie peu entre les deux modes dans ces essais. Au profil
nominal, le p95 de l’entrée à la confirmation serveur est de 115,54 ms
en FIFO et de 115,52 ms en immédiat. La projection distante vaut
respectivement 149,93 et 151,07 ms. Les observations portent sur les
horloges du moteur et la mise en file de présentation.

Reçu `lot32-presentation-study/result.json`, SHA-256 `f0a7429a6f37912696873cd489c1c91eaa6860bb57ad68fa5c09b30806a440b9`.

## Lots 33 et 34 — File GPU FIFO et mouvement visible

Dix rejeux graphiques ont comparé la file demandée de deux images et
celle d’une seule image, en FIFO sur le même exécutable Debug. Les
paires utilisent les mêmes graines réseau et alternent leur ordre.
Les dix rejeux terminent le ramassage exclusif et la reconnexion.

| Profil | Mesure au p95 | Deux images demandées | Une image demandée |
| --- | --- | ---: | ---: |
| LAN émulé, 16 départs par mode | Entrée de rejeu → image mise en file | 34,53 ms | 46,77 ms |
| Nominal émulé, 24 départs par mode | Entrée de rejeu → image mise en file | 29,60 ms | 46,58 ms |
| Nominal émulé, 24 départs par mode | Déplacement → image mise en file | 14,58 ms | 27,02 ms |
| QUIC direct, 24 départs par mode | Entrée clavier → mouvement visible local, seuil 1 px | 140,45 ms | 166,94 ms |
| QUIC direct, 24 départs par mode | Entrée clavier → mouvement visible distant, seuil 1 px | 152,50 ms | 166,92 ms |
| QUIC direct, 24 départs par mode | Entrée clavier → mouvement visible local, seuil fin | 104,71 ms | 138,38 ms |

Les mesures visuelles utilisent deux clients natifs visibles et des
scancodes injectés dans le client hôte. Le seuil fin vaut 0,25 px au
minimum et dépasse de 0,15 px la dérive mesurée au repos. Les valeurs
décrivent la capture du bureau. La configuration FIFO habituelle a été
rétablie après cette comparaison.

Reçus `lot33-fifo-depth/result.json`, SHA-256
`dcc30685a8b312be83a6b0123937e984e9af926640c7e8c55cbd7b5eb320d63a`
et `lot34-visible-depth/result.json`, SHA-256
`34692fcc8dfadb8fdcda81baaa41c697237b292f5c3bebd6bdf74aa2a4157361`.

## Lot 35 — Collecter les interactions avant le pas de simulation

Le client lit les commandes d’interaction en `PreUpdate`, après les
entrées clavier et la réception réseau. Le prochain pas fixe peut les
envoyer dès la même image. Le changement conserve l’envoi des effets
par le canal fiable et la validation de l’autorité. Le rejeu utilise
la même phase pour collecter ses entrées.

Huit parties graphiques ont comparé l’ordre précédent et le nouvel
ordre sur le même binaire Debug, en FIFO et avec les mêmes graines
par paire. Tous les rejeux confirment un seul ramassage et le retour
de l’hôte avec son inventaire.

| Profil | Mesure au p95 | Lecture précédente | Lecture avant le pas fixe |
| --- | --- | ---: | ---: |
| LAN émulé | Intention → mise en file du ramassage, 2 actions par mode | 16,55 ms | 7,77 ms |
| Nominal émulé | Intention → mise en file du ramassage, 6 actions par mode | 17,14 ms | 7,26 ms |
| Nominal émulé | Entrée de rejeu → premier pas, 24 départs par mode | 20,73 ms | 9,01 ms |
| Nominal émulé | Entrée de rejeu → première image mise en file, 24 départs par mode | 32,16 ms | 22,18 ms |
| Nominal émulé | Projection distante, 24 départs par mode | 137,54 ms | 138,71 ms |
| Nominal émulé | Demande → confirmation du ramassage, 6 actions par mode | 115,51 ms | 122,15 ms |

L’optimisation avance la collecte de l’entrée. La confirmation nominale
reste tributaire du réseau et du travail serveur. La série sur le
ramassage compte six actions par mode. La mise en file du moteur est
mesurée par le rejeu. La validation clavier physique → écran du
nouvel ordre reste ouverte.

Reçu `lot35-input-phase/result.json`, SHA-256 `f569d35b4e472d86c97aff64926da1f800ff73776eb17c962e6e401d741cb000`.
La suite runtime compte 106 réussites et deux tests ignorés.
Le contrôle Cargo du binaire de production avec `module-game` a réussi.

## Lot 36 — Un serveur et quatre fenêtres de jeu

Le runtime dérive des places stables pour deux à huit personnages.
Les positions de mouvement utilisent une trame bornée et de taille
variable. À deux, le format reste à 81 octets et l’admission conserve
la version 3. Au-delà, la version 4 vérifie le nombre de places à
l’admission. Les reçus d’action restent sur le canal fiable.

Le module du nouvel export Studio a tourné avec quatre clients
graphiques et un serveur Rust en QUIC direct, sur un PC Windows.
Chaque personnage a parcouru entre 3,71 et 3,76 m. Les trois autres
clients ont observé le départ puis le retour du quatrième. Sa
position horizontale était identique à celle du départ. La campagne
enregistrée contient quatre personnages et un seul reçu de ramassage.
Le p95 du rejeu à la première image mise en file est de 27,30 ms
sur 12 départs. Le p95 du rejeu à la projection distante est de
75,05 ms sur 36 observations.

Huit clients de charge ont aussi rejoint un même serveur Rust par
TCP local. Ils ont reçu 728 confirmations de mouvement à 17,22 ms
au p95. Le huitième a retrouvé sa position et sa séquence d’entrée
après reconnexion. La campagne sauvegardée contient huit places.
Une autre recette a ouvert la sauvegarde à deux du lot 31 avec le
nouveau runtime. Les deux admissions version 3 ont retrouvé les
mêmes personnages, propriétaires et reçus.

Reçus `lot36-party-4/result.json` (`c74a12fa08741c8a21adb918c3448f442ab6dc8709ec176188ad9ec87682f138`),
`lot36-party-8-protocol/result.json` (`97038ab9bdcd46a53168ac999e8130eb0430c04e084e36edec742ccf9c8ff70c`) et
`lot36-party-legacy-two/result.json` (`0b40eceb628d99b17752e88e7af38983d2725c6e96122f9b1dae5a84f194dc00`).
Les tests de sauvegarde ont donné 11 réussites. La suite runtime
en compte 107 et deux tests ignorés. La recette à quatre utilise
les entrées de qualification du runtime Debug. Le réglage et les
invitations à quatre depuis le launcher font l’objet du lot suivant.

## Lot 37 — Quatre fenêtres sous le profil réseau nominal

Le même binaire Debug et les mêmes quatre fenêtres ont joué avec
quatre relais QUIC distincts en boucle locale. Chaque relais ajoute
60 ms d’aller-retour, une gigue configurée de ±5 ms par sens et une
probabilité de perte de 0,5 % par sens. Les graines sont 3701 à 3704.
Les quatre personnages ont parcouru de 3,71 à 3,76 m. Le quatrième a
retrouvé sa position à la reconnexion. Le serveur a enregistré
un seul ramassage et a quitté proprement.

| Mesure | Échantillons | p50 | p95 |
| --- | ---: | ---: | ---: |
| Entrée de rejeu → première image mise en file | 12 | 9,62 ms | 20,58 ms |
| Entrée de rejeu → projection distante | 36 | 120,17 ms | 157,85 ms |
| Entrée de rejeu → confirmation du mouvement | 12 | 88,42 ms | 133,33 ms |

Le ramassage observé a été confirmé en 98,76 ms. Les quatre fenêtres de
mesure du débit durent environ 13 s. Selon le client, la moyenne IP/UDP/
QUIC est de 45,02 à 53,71 kbit/s en montée et de 98,78 à 104,60 kbit/s
en descente. La projection distante est mesurée depuis le départ du
rejeu. Le budget d’âge des instantanés à quatre et le rendu écran
restent à qualifier selon le protocole de clôture.

Reçu `lot37-party-4/result.json`, SHA-256 `acfda2bf99a09107b9b97254a468e9370b37641d4b579b1e55bfaaf1ef4ab6ac`.
La suite du launcher autonome a donné 27 réussites.

## Lot 38 — Héberger à quatre depuis le jeu installé

La fenêtre Multijoueur propose deux ou quatre places. L’hôte choisit
le réseau, ouvre la partie et transmet un code distinct pour chacune
des trois places invitées. Le registre d’autorité mémorise le nombre
de places et retrouve les invitations du serveur déjà ouvert. Les
campagnes à deux et quatre ont leurs propres sauvegardes. Le même
verrou empêche deux serveurs d’ouvrir simultanément ces campagnes
pour le même module, la même zone et le même profil hôte.

Quatre installations privées du module du lot 27 ont utilisé le
launcher et le runtime Debug du lot 38. Les fenêtres de jeu natives
ont rejoint le serveur Rust sur l’interface privée du même PC en
QUIC direct. Le tableau de bord a observé 0, 1, 2, 3 puis 4 joueurs.
L’hôte s’est déplacé de 3,70 m et le serveur a conservé un ramassage
unique. Le départ du troisième invité a fait repasser l’effectif à
3. Le même code l’a ramené à sa place dans un nouveau processus. Il
a parcouru 3,73 m après sa reconnexion et sa fenêtre affiche 4/4.

Le geste Échap de la première recette n’a pas ouvert le dialogue de
fermeture. L’arrêt de secours a enregistré la campagne. Une recette
complémentaire a relancé cette campagne avec zéro client connecté.
La fermeture de la fenêtre par son bouton système a laissé tourner
la même autorité. À la réouverture, le launcher a retrouvé les
trois codes puis enregistré la campagne en fermant la partie. Il
a ensuite hébergé et enregistré une partie à deux. Le SHA-256 de la
campagne à quatre est resté identique pendant cet essai à deux.

Les suites ciblées donnent 7 réussites pour le registre, 107 et
2 ignorés pour le runtime, 28 pour le binaire du launcher et 8
pour sa bibliothèque. Le test du parcours JavaScript passe et
le contrôle UX rend zéro avertissement.

Reçu `lot38-party-launcher-r4/live-segment.json`, SHA-256
`c2e04857d186ab0c3265992a66f983f73670df52d62e9c4e5cedbd836a1b3686`.
Il relie la capture de l’invité reconnecté et les octets exacts de
la campagne enregistrée. Le reçu de réouverture
`lot38-party-launcher-r4/reopened-authority.json` a pour SHA-256
`38a4379322a8581a8b1b26dc18cdba9031c2958ca362ecc2688e9d83f76fc282`.
Les mesures de latence des lots 27 et
36–37 correspondent aux binaires de ces lots.

## Lot 39 — Nouvel export Studio Release, quatre clients graphiques

Studio natif a exporté une copie privée du Grand Plateau avec le
kit Release assemblé pour ce lot. Quatre installations distinctes
sont passées par `Installer.exe` puis `Jouer.exe`. Le launcher a réglé
quatre places et présenté trois invitations distinctes. Le serveur
Rust possédait le point d’écoute UDP annoncé. Les quatre clients
graphiques ont joué en QUIC direct sur le même PC Windows.

Le tableau de bord a suivi la séquence 0, 1, 2, 3, 4, 3, 4.
Le troisième invité est revenu avec le même code dans un nouveau
processus. À l’enregistrement, l’hôte et l’invité reconnecté se
trouvaient à 3,42 m et 3,61 m de leur point de départ respectif.
La campagne contient quatre personnages et un ramassage unique
dans l’inventaire de l’hôte. Les quatre clients sont restés actifs
pendant la fermeture de la fenêtre hôte. Le launcher rouvert a
retrouvé le même serveur, quatre joueurs et les trois mêmes codes.
Il a enregistré la campagne en fermant la partie. Le SHA-256 de
la campagne à quatre est resté identique pendant l’ouverture puis
l’arrêt d’une nouvelle campagne à deux.

À quatre joueurs, le tableau de bord a affiché 60 pas/s, 41,5 Mo
de mémoire et 119,6 Go disponibles pour la sauvegarde. Le relevé
Windows donne 41 484 288 octets de mémoire résidente et
119 623 745 536 octets libres. La cadence et la mémoire du même
processus restent observables après réouverture.

La mesure de latence a eu lieu avec l’hôte et le premier invité,
avant l’admission des deux autres. Le test injecte 12 commandes
clavier et relève le premier mouvement du repère dans les captures
du bureau. Il utilise deux fenêtres de 1 200 × 800 et
échantillonne chaque vue à 256 × 192.

| Seuil de déplacement du repère | Vue | p50 | p95 |
| --- | --- | ---: | ---: |
| 1 pixel | Hôte | 112,02 ms | 215,38 ms |
| 1 pixel | Invité | 132,59 ms | 166,06 ms |
| Seuil fin calculé à partir du bruit au repos | Hôte | 68,76 ms | 124,60 ms |
| Seuil fin calculé à partir du bruit au repos | Invité | 106,91 ms | 111,76 ms |

Le plus grand intervalle de capture observé dans les 12 essais est
de 40,43 ms. Le trajet mesuré comprend l’entrée, le déplacement puis
l’observation dans le bureau composé. Le budget proposé de 33 ms
au p95 local reste à qualifier. Le réseau entre deux machines et
deux accès Internet indépendants reste à mesurer.

Reçu `lot39-studio-export/result.json`, SHA-256
`cb2dc1813af6e4a2e5fed8e06ba3688fa9a4a20e2bdc8f5d3bf39cfd3ed5466e`.
Les neuf pièces référencées ont été relues et vérifiées. Le relevé
`visual-latency.json` a pour SHA-256
`9f47230e285b96d6651ba50bf9a6dbb499fc652e0ac026a04593869a0d4d645b`.
Le matériel de référence figure dans
`lot39-release-party-build/reference-hardware.json`.

## Lot 40 — Horodater le mouvement du jeu Release dans DXGI

Deux installations isolées du même export Release ont rejoué en
QUIC direct sur le même PC Windows. L’hôte et le premier invité
étaient connectés sur quatre places. Les deux fenêtres sont restées
dans la même partie pendant les quatre blocs de 12 commandes
clavier. L’ordre était GDI, DXGI, DXGI, GDI. Le serveur a ensuite
enregistré la campagne et quitté normalement.

Le relevé GDI date la fin de deux captures successives. Le relevé
DXGI examine les deux fenêtres dans la même image du bureau.
Il utilise `LastPresentTime` sur l’horloge QPC et ignore les mises
à jour du pointeur seul. Les deux relevés évaluent le mouvement
du même repère de joueur dans une grille de 256 × 192. Le seuil
fin suit le bruit observé au repos. [Documentation Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/ns-dxgi1_2-dxgi_outdupl_frame_info)

| Mesure au p95 | GDI, 24 départs | DXGI, 24 départs |
| --- | ---: | ---: |
| Vue hôte, seuil fin | 103,92 ms | 68,20 ms |
| Vue invitée, seuil fin | 111,06 ms | 81,72 ms |
| Vue hôte, seuil de 1 pixel | 132,27 ms | 106,44 ms |
| Vue invitée, seuil de 1 pixel | 146,32 ms | 116,24 ms |

L’intervalle maximal du relevé passe de 47,17 ms en GDI à 15,65 ms
en DXGI. DXGI a reçu 514 mises à jour horodatées. Quatre mises à
jour ont été cumulées. Quatre franchissements de seuil ont été
observés sur une image cumulée. Le p95 local mesuré au seuil fin
reste supérieur à 33 ms. Les temps décrivent le bureau composé.

Reçu `lot40-desktop-capture/abba/result.json`, SHA-256
`0ea6e8e9c0b624174086114df532c75cf114a274611be7dadea8393b8ae21c51`.
Les sources du relevé et des quatre blocs sont liées par leurs
empreintes.

## Lot 41 — Présentation FIFO et immédiate au pixel natif

Les mêmes deux installations Release ont rejoint le serveur depuis
le launcher. Chaque bloc a ensuite relancé les deux clients en mode
diagnostic avec les mêmes arguments de jeu et les mêmes places.
Le journal de chacun confirme le mode demandé. Le profilage CPU
était activé dans les deux modes. Les quatre serveurs ont enregistré
et quitté après leurs blocs.

L’ordre était FIFO, immédiat, immédiat, FIFO. Chaque bloc compte
16 entrées clavier et 8 témoins sans entrée, alternés dans la
même partie. DXGI a identifié l’écran utilisé à 2 560 × 1 440 et
144 Hz. Le test calcule le centre du repère sur les pixels natifs
de la vue, dont la zone cliente mesure 1 184 × 761 chez l’hôte.
Le seuil de 1 pixel n’a été franchi dans aucun des 16 témoins
par mode et par vue.

| Déplacement visible de 1 pixel | FIFO p50 | FIFO p95 | Immédiat p50 | Immédiat p95 |
| --- | ---: | ---: | ---: | ---: |
| Vue hôte, 32 commandes par mode | 59,48 ms | 74,90 ms | 59,74 ms | 74,61 ms |
| Vue invitée, 32 commandes par mode | 61,11 ms | 89,05 ms | 54,05 ms | 74,35 ms |

Le seuil exploratoire, fixé au maximum de 0,10 pixel ou de la
dérive préalable plus 0,10 pixel, franchit le seuil sans commande.
Les témoins FIFO donnent 1 déclenchement sur 16 côté hôte et 3
côté invité. Les témoins en présentation immédiate donnent 4 et 3.
Ces valeurs décrivent le bruit du repère. Le p95 de ce seuil exploratoire
atteint 40,23 ms en FIFO et 53,77 ms en immédiat dans la vue hôte.
Les chiffres retenus pour comparer les deux modes sont ceux du
seuil de 1 pixel. Le p95 local y est voisin dans les deux modes.
Le p95 de la vue invitée descend de 89,05 ms à 74,35 ms.
Le budget local de 33 ms reste à qualifier sur le parcours final.

Reçu `lot41-release-presentation/result.json`, SHA-256
`2534d64936c22cfbcf8b7c52a4c7d43566d4589de7ecfccc18e42f188943347f`.
Les quatorze pièces référencées ont été vérifiées.

## Lot 42 — Tester le rendu synchrone sur la scène coopérative

Deux clients graphiques Debug optimisés ont joué le module exact du
lot 39 en QUIC sur la même machine. Le même exécutable sélectionne
le rendu synchrone dans les blocs de qualification. Les deux modes
demandent FIFO. Le journal du démarrage vérifie la sélection dans
les deux fenêtres. Le protocole lance quatre blocs DXGI et quatre
rejeux instrumentés dans l’ordre parallèle, synchrone, synchrone,
parallèle pour chaque mesure.

| Mesure au p95 | Rendu parallèle | Rendu synchrone |
| --- | ---: | ---: |
| Commande → déplacement de 1 pixel, hôte, 32 entrées par mode | 59,97 ms | 53,38 ms |
| Commande → déplacement de 1 pixel, invité, 32 entrées par mode | 95,54 ms | 101,60 ms |
| Plus grand intervalle DXGI par entrée observée | 15,00 ms | 15,33 ms |
| Départ du rejeu → première image mise en file, 12 départs par mode | 24,02 ms | 17,08 ms |
| Envoi du mouvement → confirmation serveur dans le rejeu | 16,84 ms | 34,00 ms |

L’écran était à 2 560 × 1 440 et 144 Hz. Le seuil de 1 pixel n’a
réagi à aucun des 16 témoins sans entrée par mode et par vue.
Le test mesure l’image du bureau et l’intervalle entre ses mises
à jour. La mise en file du rejeu est une mesure interne distincte.
Les quatre rejeux ont enregistré un ramassage unique. Le client
invité a retrouvé sa position horizontale à la reconnexion.
Les huit serveurs ont enregistré la campagne avant l’arrêt.

Le gain local de 6,60 ms au p95 s’accompagne d’un retard de
6,06 ms dans la vue invitée. Le changement est accessible dans
la compilation de qualification coopérative. Le résultat ne
qualifie pas le budget local de 33 ms.

Reçu `lot42-render-scheduling/comparison/result.json`, SHA-256
`960b23f064c3d632f655a154e2b7b854b67115c78530044f520de16ede5958d9`.

## Lot 43 — RTT, débit et pertes QUIC dans la fenêtre hôte

Le tableau de bord affiche le plus grand aller-retour estimé parmi
les connexions QUIC admises, les débits totaux de données dans les
datagrammes UDP et le taux cumulé de paquets sortants déclarés
perdus par QUIC. Les compteurs de pertes excluent les sondes de
découverte de la taille des paquets. [Compteurs de Quinn](https://github.com/quinn-rs/quinn/blob/main/quinn-proto/src/connection/stats.rs)

Les lectures de compteurs se font dans le travailleur de télémétrie.
Le serveur lui transmet les connexions admises sur son canal de
statut borné. Le débit apparaît après un intervalle complet de
mesure pour chaque connexion active. L’admission d’une nouvelle
connexion ouvre un nouvel intervalle pour cette connexion. Le
serveur omet les mesures réseau quand aucun client QUIC n’est
présent. Le launcher lit les anciens relevés locaux dont ce champ
est absent.

Une recette native a installé deux profils à partir du jeu du lot
39 avec les nouveaux exécutables Debug. Elle a hébergé sur
l’interface privée du même PC Windows. Le jeu a affiché le tableau
de bord avec deux clients graphiques présents.

| État observé dans la fenêtre hôte | Aller-retour maximal | Entrant | Sortant | Pertes estimées |
| --- | ---: | ---: | ---: | ---: |
| Deux clients connectés | 0,1 ms | 67,0 kbit/s | 117,6 kbit/s | 0 % |
| Après reconnexion de l’invité | 0,2 ms | 66,2 kbit/s | 116,2 kbit/s | 0 % |

Les quatre valeurs sont affichées comme indisponibles avant
l’entrée du premier client et après la sortie du dernier.
Le ramassage unique a été sauvegardé. La reconnexion a ouvert un
nouveau processus graphique. Le launcher a fermé et enregistré
la partie. Les suites ont donné 108 réussites et 2 tests ignorés
pour le runtime, 36 réussites pour le launcher, et un test
JavaScript réussi. Le contrôle UX a rendu zéro avertissement.

Reçu `lot43-server-network/result.json`, SHA-256
`3a633e887e3a2daab9bc9edf24dcdbeb46661ac79567e3daf021cc5a7109f66c`.
Le contrôle de l’affichage porte sur le paquet Debug privé.

## Lot 44 — Passages définis entre deux zones du même module

Une commande révisable du workspace relie une porte déjà placée
à une autre zone du même module. La destination utilise le départ
du personnage défini dans sa propre carte. L’autorité native vérifie
les archives référencées lors de la revue puis à l’application.
Elle refuse une porte absente, un lien en double, une zone hors du
module ou une destination identique à la source. Réappliquer la
même commande retrouve le même reçu.

L’export de module conserve les liens dans le manifeste API 18.
Le lecteur vérifie de nouveau le type de l’objet source dans son
archive et la présence des règles du jeu à chaque extrémité.
Les modules sans passage conservent leur encodage historique.
L’assemblage d’un jeu autonome avec un kit actuel refuse les
modules à passages jusqu’à la prise en charge du transfert par
le runtime.

La recette native a sauvegardé et rouvert le workspace, puis
assemblé un `.orpmod` avec deux cartes à terrain importé. Les deux
archives portaient les empreintes du même paquet et ont chacune
préparé quatre places coopératives. Le test refuse également
un manifeste qui redirige le lien vers un objet qui n’est pas une
porte en conservant l’archive source intacte.

Le paquet de recette a pour SHA-256
`fbc4d20bd3ad5ae8d42cad57bf85bf29c945fe8d19129c3217b81b7b510a3cd3`.
Son manifeste de transport a pour SHA-256
`f939011cc8806beb207f4ee2b4479f0b08e0d04062d78b9b59380a829d2a46d9`.
Le journal `lot44-passage-complete-checks.log` donne aussi les deux
identifiants de zone. Les suites de livraison, du workspace et de
Studio conservent les parcours des modules historiques.

N08 reste ouvert. Il faut encore exécuter le passage avec le groupe
réparti sur deux zones et vérifier la présence, l’inventaire et les
quêtes après interruption et reprise.

Reçu `lot44-passages-validation.json`, SHA-256
`76cb4606b4543e2cf4326e79fec8639232d493774c24a06008689d17655eb200`.
Les suites de livraison, du projet, de Studio et du runtime ont
donné 278 réussites et 17 tests ignorés. Le cas de passage renforcé
a été rejoué séparément.

## Lot 45 — Reprise des déplacements après un arrêt forcé

Le serveur conserve un point de reprise quand un joueur s’est déplacé
d’au moins 5 cm et que 120 pas de simulation se sont écoulés depuis
la dernière écriture demandée. Le travailleur de stockage valide,
sérialise et écrit l’état au format existant de la campagne. Le serveur
continue de diffuser les positions pendant cette écriture. Les effets
d’une interaction restent publiés après confirmation du stockage.

Deux clients graphiques Windows ont joué en QUIC sur le même PC avec
le runtime optimisé Debug de qualification et le module installé
Le Grand Plateau. Après un ramassage unique et la reconnexion de
l’hôte, chacun s’est déplacé de 2,91 m. Le point de reprise a été
écrit au pas 536 alors que les deux clients jouaient encore. Après
l’arrêt forcé du serveur et son redémarrage, les nouveaux processus
clients ont retrouvé les positions horizontales sauvegardées avec
une erreur inférieure à 1 cm. Le ramassage est resté unique, y
compris après deux nouvelles tentatives près de l’objet. Le test
a aussi vérifié le refus d’un second serveur sur la même campagne
et la conservation du point de reprise en présence d’un fichier
d’écriture interrompue.

| Mesure en jeu | Échantillons | Médiane | p95 |
| --- | ---: | ---: | ---: |
| Déplacement dans la simulation locale | 8 | 7,10 ms | 17,60 ms |
| Mise en file de la première image de mouvement | 8 | 20,01 ms | 27,28 ms |
| Confirmation du mouvement par le serveur | 8 | 16,46 ms | 66,32 ms |
| Projection sur le client distant | 8 | 53,86 ms | 74,19 ms |
| Réponse au ramassage | 2 | 33,29 ms | 48,53 ms |

Le même scénario a réussi avec 40 ms d’aller-retour constant
ajouté par un relais UDP local. Les deux joueurs ont retrouvé
leur position et l’objet unique a été conservé. Dans cet essai,
la confirmation du mouvement atteint 99,56 ms au p95, la
projection distante 117,85 ms et la réponse au ramassage
82,99 ms, avec le même nombre d’échantillons.

La mise en file est horodatée dans le moteur. Le budget jusqu’au
pixel visible, le passage entre zones et le réseau entre deux
machines restent à qualifier. Les tests du runtime ont donné
108 réussites et 2 tests ignorés. La vérification du binaire sans
instrumentation de qualification a aussi réussi.

Reçu `lot45-movement-checkpoint-r2/result.json`, SHA-256
`4915a666f43b3fb5d974bd232bf620b9b437bbea1beb325b7b97961a0e21b7e7`.
Reçu avec délai `lot45-movement-checkpoint-40ms/result.json`, SHA-256
`0559c2969dd14422f8d9cb9165ee479e9a2984751b96989e468e2bf95614ebe9`.
Les points de reprise, captures graphiques et rapports clients sont
énumérés et vérifiés par SHA-256 dans les deux reçus.

## Lot 46 — Physique et interactions isolées par zone

L’autorité Rust pilote la simulation d’une zone depuis sa boucle
serveur. La zone possède son propre monde Bevy et Rapier, ses
collisions, ses acteurs et ses règles de jeu. L’autorité conserve
les connexions, la confirmation du stockage et la publication réseau.
La partie installée à une carte emprunte cette séparation.

Un essai natif a produit un `.orpmod` avec un passage entre deux
cartes, puis chargé leurs archives à partir du même manifeste.
Les deux mondes ont avancé côte à côte. Les personnages se sont
stabilisés à 0,885 m et 5,885 m sur les sols propres à leurs cartes.
Le premier joueur s’est déplacé de 0,837 m et a ramassé son jeton.
Dans la seconde carte, le personnage était au départ et son jeton
était disponible à la fin de l’essai.
Le journal `lot46-zones-native.log` identifie exactement les deux
cartes et le manifeste de transport
`47f10eb117760ce06e48713a59b23174f91ffea38a3e2c1488ad863aff59713e`.

Le Grand Plateau a été rejoué sur un seul PC Windows avec deux
clients graphiques, le module installé et le runtime Debug optimisé
de qualification. Le ramassage exclusif, la reconnexion et la reprise
des deux positions après l’arrêt forcé ont réussi. Le p95 sur huit
déplacements mesurés était de 16,48 ms pour la confirmation par le
serveur et de 55,62 ms pour la projection distante. Le test de
non-régression du runtime a donné 109 réussites et 2 tests ignorés.
Le binaire sans instrumentation a passé son contrôle de compilation.

Reçu `lot46-native-regression/result.json`, SHA-256
`a4a23d4718582907f0215c854eeaa24dbacd1608f13a470cebc99f047fedcf4d`.
Le test des deux mondes ouvre chaque zone directement. Le routage des
joueurs entre les zones, la vie du groupe réparti et la reprise
du transfert restent des critères ouverts de N08.

## Lot 47 — Reprise et routage d’un groupe réparti

Le serveur associe chaque place à une zone. Il crée le corps du
personnage dans cette seule zone, y applique les commandes et
publie aux clients la présence et les interactions locales.
L’admission compare le manifeste et la révision de la zone présentés
par le client avec ceux du paquet vérifié par le serveur.
Une campagne répartie enregistre les affectations et
les états de zone dans le même point de reprise atomique. Les
campagnes à une seule carte gardent le format v1.

Le test natif part d’un point de reprise préparé avec les deux places
dans des cartes différentes. Une seconde écriture complète, laissée
en attente, réaffecte l’invité à la carte de départ. Le serveur
refuse une ouverture sans décision de récupération et préserve les
deux fichiers. La reprise du point confirmé recrée un seul corps
par place. L’invité doit rejoindre la carte qui lui est attribuée.
Deux connexions QUIC reçoivent chacune les joueurs et le jeton de
leur carte. Le ramassage de l’hôte reste établi et celui de l’invité
est confirmé dans sa propre carte. Un datagramme de déplacement de
l’invité fait avancer son personnage dans la zone de destination.
Le joueur dans la carte de départ garde sa propre séquence d’entrée.

Sur Le Grand Plateau, le rejeu à deux clients graphiques en QUIC
sur le même PC a validé la reconnexion, l’unicité du ramassage
et la reprise des deux positions après arrêt forcé. La sauvegarde
relue et réécrite au cours du test est au format v1. Sur huit
déplacements instrumentés, le p95 était de 34,26 ms jusqu’à la
confirmation serveur et de 75,97 ms jusqu’à la projection distante.
La suite du runtime a donné 110 réussites et deux tests ignorés.
Le binaire sans instrumentation a passé son contrôle de compilation.

Reçu graphique `lot47-native-regression/result.json`, SHA-256
`f27f3fc32d379dc5d0d542a83615a9f079959fa28f440e641fe95de64842b498`.
Le journal `lot47-split-motion-final.log` donne les empreintes des
deux points de reprise et le résultat des 14 tests coopératifs.

Le passage à la porte et le chargement de la nouvelle carte depuis
le client graphique restent à mettre en service. N08 exige encore
la conservation de l’inventaire et des quêtes pendant ce transfert.

## Lot 48 — Traversée d’une porte et reprise du transfert côté serveur

Une place authentifiée peut présenter une demande de traversée
sur le canal fiable. Le serveur vérifie la porte déclarée dans le
module, l’état du personnage, la portée et la visibilité. Il charge
la carte et prépare son terrain en arrière-plan. Le personnage
reste dans sa zone de départ pendant la préparation et l’écriture.
Le serveur installe son corps dans la destination après confirmation
du point de reprise, puis communique cette destination au client.
La reconnexion depuis l’ancienne carte retrouve la nouvelle
affectation avec une invitation valide.

La recette QUIC démarre avec les deux joueurs dans le camp. L’invité
est d’abord refusé à distance. Il ramasse un jeton, accepte la quête
du guide, s’approche de la porte et franchit le passage. L’hôte reste
au camp. Le serveur vérifie une seule présence physique pour l’invité
et l’arrivée au départ prévu de la seconde carte. L’objet contribue
au compteur d’inventaire dans la destination et la quête reste active
dans le point de reprise du camp.

Le test est rejoué avec arrêt de l’autorité de test après confirmation
de l’écriture et avant l’application en mémoire et la réponse réseau.
Au redémarrage, le serveur route l’invité vers la destination
enregistrée. Le mouvement et les interactions restent liés à la
zone occupée. Les clients du scénario de traversée utilisent le
protocole QUIC natif. La suite du runtime a donné 111 réussites et
deux tests ignorés. Le binaire sans instrumentation a passé son
contrôle de compilation.

Sur Le Grand Plateau, un rejeu distinct avec deux fenêtres sur
le même PC a vérifié le ramassage unique, la reconnexion et la
reprise des positions après arrêt forcé. Le p95 sur huit mouvements
mesurés dans le moteur est de 26,95 ms jusqu’à la confirmation
serveur et 84,74 ms jusqu’à la projection sur l’autre client.
Reçu `lot48-native-regression/result.json`, SHA-256
`0a8732a832a7187249eaae789313edb827cf87bef56850667fc0cc7c6bec33ac`.
Le journal `lot48-crossing-duplicate-final.log` donne les empreintes
des points de reprise de la traversée rejouée avec un numéro de
commande répété.

N08 demande encore le chargement de la destination dans le client
graphique et le rejeu sur le jeu exporté. Le compteur d’inventaire
inclut les acquisitions des zones enregistrées. Les règles de
consommation d’objets et le journal graphique restent propres à la
zone en cours.

## Lot 49 — Passage graphique dans un jeu autonome installé

Près d’une porte liée, le joueur dispose de la commande
« P Franchir ». Le serveur confirme la destination au client.
Le processus suivi par le launcher conserve l’invitation et
ouvre le rendu de la carte suivante avec les empreintes du
module installé. Le processus de rendu s’arrête si le processus
qui le supervise est fermé de force.

Le test assemble un jeu autonome privé à deux cartes avec
son installateur. Le kit précédent refuse cet export, puis le
kit équipé du nouveau runtime le construit. Le service natif
installe le candidat, vérifie ses archives et fournit le plan
de lancement du runtime utilisé pour le rejeu.

Deux clients graphiques Windows ont joué en QUIC sur le même
PC. L’invité a ramassé un jeton, accepté une quête et franchi
la porte pendant que l’hôte restait au camp. L’invité est arrivé
dans la cour, à plus de cinq mètres d’altitude, avec le jeton
compté dans l’inventaire. Une lecture de la sauvegarde confirme
que la quête du camp reste active.

Après arrêt forcé du serveur, le même point d’entrée et la même
place ont redirigé l’invité vers la cour. Le test a interrompu
le client pendant le chargement de cette carte, avant son
admission. Le processus de rendu a disparu. Un nouveau
lancement a retrouvé le joueur dans la cour avec son jeton.
Les captures vérifient la commande à proximité de la porte
et la présence dans la destination après cette coupure.

Le candidat est un jeu de recette privé avec le runtime optimisé
Debug de qualification. Le test lance les processus du plan
natif installé pour automatiser la partie. La suite du runtime
compte 111 réussites et trois tests ignorés. Le test graphique
ignoré par défaut a été exécuté séparément avec succès. Les
sept tests du constructeur de jeu passent. La compilation de
production passe et le contrôle UX donne zéro avertissement.

Reçu `lot49-installed-interrupted/result.json`, SHA-256
`0cf7e5a496e6fdc24e83a31667501e820f9a16bc04d41bb496a730c3650f6482`.
Manifeste des 21 pièces `lot49-installed-interrupted/sha256-manifest.json`,
SHA-256 `6341f32733f53b423e5f7e59c6790d6c29bf246063115aae8695f9e7792b380d`.
Le journal `guest-interrupted.log` indique le démarrage du rendu
de la cour que le test a interrompu. Le journal du client relancé
atteste son admission dans la destination.

La quête est conservée dans le point de reprise du camp. La
consultation du journal depuis une autre carte et la consommation
des objets acquis dans une autre zone restent à traiter. La
qualification des budgets jusqu’au pixel visible et entre
machines physiques reste ouverte.

## Lot 50 — Journal de campagne entre cartes

Le journal affiche les quêtes des cartes enregistrées de la campagne.
Le serveur publie une révision après confirmation d’une évolution
de quête ou d’un changement de carte. Une fois le journal ouvert,
le client demande la fiche sélectionnée sur le canal fiable.
Les commandes de mouvement continuent d’utiliser leurs datagrammes.
La fiche contient le titre de la quête, la carte où elle se déroule
et son état confirmé. Le runtime reprend le nom de carte issu de
l’édition du module.

Le rejeu Windows reprend le jeu autonome privé à deux cartes
installé par le service natif. L’invité accepte « Le jeton du camp »,
franchit la porte pendant que l’hôte reste au camp et consulte la
quête dans la cour. Après l’arrêt forcé du serveur et l’interruption
du chargement client, le journal affiche la même quête en cours et
le nom édité « Camp des éclaireurs ». La construction et le rejeu
emploient le runtime Debug optimisé de qualification et QUIC sur
le même PC. La suite du runtime donne 111 réussites et trois tests
ignorés. Le test graphique passe lors de son exécution séparée.
La compilation de production passe et le contrôle UX donne zéro
avertissement.

Reçu `lot50-installed-journal-named-r2/result.json`, SHA-256
`455322fcb2e0352ed8891931e97a60ef63d783a45ac9ef095bb14e174e1d0b54`.
Manifeste des 21 pièces `lot50-installed-journal-named-r2/sha256-manifest.json`,
SHA-256 `5ad09d69cc145a52333f061ae3ffd03cadf5533c728d236fbacdae87b46694fd`.
Les rapports `guest-courtyard.json` et `reconnect-courtyard.json`
contiennent la même fiche. Les captures montrent l’état dans le
journal des deux sessions.

L’usage d’un objet acquis dans une autre carte, la mesure jusqu’au
pixel visible et les essais entre machines physiques restent à
qualifier.

## Lot 51 — Remettre dans une autre carte un objet ramassé au camp

Le jeu a été exporté en `.forgepack` privé, puis installé. Deux
clients graphiques Windows ont utilisé le serveur Rust en QUIC sur
le même PC. L’hôte est resté au camp pendant le changement de carte.
L’invité a ramassé un jeton au camp, accepté la quête locale, puis
rejoint la cour. Il a remis le jeton au personnage de la cour par le
dialogue normal. Le serveur a validé cette seconde quête, ramené le
solde de l’invité de 1 à 0 et confirmé qu’aucun objet n’avait été
ramassé dans la cour.

Après l’arrêt du serveur, le client de l’invité a été interrompu
pendant le chargement de la cour. La même invitation l’a ramené dans
la cour avec un solde nul. Le journal montrait toujours la quête
du camp en cours. La remise ne pouvait être validée une deuxième
fois. **N08 est validé localement sur ce jeu installé.**

L’autorité enregistre dans une même sauvegarde le changement de
zone et le débit/crédit de chaque transfert. Le passage reste dans
la zone d’origine jusqu’à la confirmation d’écriture. Le test QUIC
vérifie ces deux états, dont un arrêt après l’écriture et avant la
notification. Il refuse également une sauvegarde recalculée avec
un seul côté du transfert. Le test d’intégrité gameplay couvre la
capacité de la destination, le refus d’un transfert rejoué et le
rechargement des deux soldes. L’identifiant et la limite de pile
des objets doivent correspondre dans les deux cartes. Les unités
incompatibles ou en surplus restent dans leur carte d’origine.

La recette utilise le runtime de qualification Windows. La suite
runtime donne 111 tests réussis et 3 ignorés. Le test graphique
est exécuté séparément et réussi. La vérification Cargo de
`forge-module` avec la seule fonctionnalité `module-game` réussit.
Reçu
`lot51-installed-inventory/result.json`, SHA-256
`4f459f47769e6aad7db551102ff6d876641cbf692b9b469f73ca1a4a08a47714`.
Manifeste vérifié des 21 pièces
`lot51-installed-inventory/sha256-manifest.json`, SHA-256
`5f255abdbda1f0fade32dcc7ab1157766f2482cb373530f4c862f0aaeaf2101f`.
Le dossier totalise 4 139 461 octets. La capture
`reconnect-courtyard.png` montre la zone, le solde et le journal.
La mesure jusqu’au pixel visible et les essais entre machines
physiques restent à qualifier.

## Lot 52 — Effet du profil graphique sur le premier déplacement visible

Deux clients du jeu installé Le Grand Plateau ont joué en QUIC sur
le même PC Windows avec le runtime du lot 51. Les quatre blocs ont
alterné Ultra, Faible, Faible, Ultra. Chaque bloc a démarré avec ses
propres préférences et confirme le profil appliqué dans les deux
clients. Les blocs gardent Vulkan et le rendu parallèle en FIFO.
L’affichage Windows était à 2 560 × 1 440 et 144 Hz. La surface
client de l’hôte mesurait 1 184 × 761. Les quatre serveurs ont
enregistré la campagne à l’arrêt.

| Touche → déplacement de 1 pixel natif | Ultra p50 | Ultra p95 | Faible p50 | Faible p95 |
| --- | ---: | ---: | ---: | ---: |
| Vue de l’hôte | 53,11 ms | 67,11 ms | 46,53 ms | 88,64 ms |
| Vue de l’invité | 80,83 ms | 89,94 ms | 67,83 ms | 74,97 ms |

Les 32 entrées par profil ont franchi 1 pixel dans les deux vues.
Aucun des 16 témoins sans entrée par profil n’a franchi ce seuil.
Les plus longs délais locaux en profil Faible sont apparus en
marche avant dans les deux blocs. Le seuil fin donne 47,18 ms
au p95 local en Ultra et 39,94 ms en Faible, avec un déclenchement
sans entrée côté hôte en Ultra. La mesure porte sur l’image du
bureau composée. La cible de 33 ms reste ouverte. Ce résultat
justifie de mesurer séparément l’arrivée de l’entrée, le premier
pas de déplacement et la première image qui encode ce pas.

Reçu `lot52-render-quality-r2/result.json`, SHA-256
`2dc4eb9ab1e31b51d7945334993d6c661458c0d8b0559804147004d52d5e9f49`.
Manifeste vérifié des 25 pièces
`lot52-render-quality-r2/sha256-manifest.json`, SHA-256
`aa6e5860e0ed702108941f6d1b8fb51b83fe81c68d4e77aab84e28718e5030e3`.
Le dossier totalise 74 663 octets. L’analyse a été rejouée depuis
ces pièces après le retrait des 96 080 octets temporaires sur E:.

## Lot 53 — Mesurer chaque étape entre le clavier et le mouvement visible

Le mode de qualification du client instrumente le parcours clavier
ordinaire. Il mesure la lecture de la touche par Bevy, le premier
déplacement horizontal appliqué par Rapier et la mise en file de la
première image extraite après ce pas. La capture DXGI reste la mesure
du déplacement visible. Sur le même PC, l’horloge système permet
d’apparier l’injection et la lecture de chaque touche. Les durées
internes et la capture utilisent des horloges monotones.

Deux clients du jeu installé Le Grand Plateau ont joué en QUIC.
L’ordre était Ultra, Faible, Faible, Ultra avec rendu parallèle en
FIFO, Vulkan et un écran à 144 Hz. Chaque profil compte 32 touches,
16 en marche avant et 16 en marche arrière. Chacune possède les
mesures des trois étapes et un déplacement visible d’un pixel dans
les deux vues. Aucun des 16 témoins par profil n’a atteint un pixel.
Les quatre serveurs ont enregistré la campagne à l’arrêt.

| Mesure au p95 | Ultra | Faible |
| --- | ---: | ---: |
| Injection clavier → lecture par Bevy | 8,72 ms | 3,97 ms |
| Lecture → premier pas physique | 11,88 ms | 14,53 ms |
| Premier pas → première image mise en file | 18,21 ms | 13,37 ms |
| Injection → première image mise en file | 34,00 ms | 28,74 ms |
| Première image mise en file → déplacement de 1 pixel dans la vue hôte | 33,06 ms | 31,87 ms |
| Injection → déplacement de 1 pixel dans la vue hôte | 60,46 ms | 54,06 ms |
| Injection → déplacement de 1 pixel dans la vue invitée | 95,66 ms | 82,23 ms |

Le premier pas physique mesure 6,67 mm dans les deux profils.
Le p95 entre mise en file et déplacement d’un pixel est calculé
sur les écarts de chaque touche. Cet intervalle inclut la
présentation, la composition du bureau et le temps nécessaire
pour que le déplacement atteigne le seuil d’un pixel. Il reste
à contrôler la projection du premier pas et l’accélération de
départ en gardant les témoins et le même seuil. Le budget local
de 33 ms et la mesure entre machines restent ouverts.

Reçu `lot53-keyboard-to-pixel-r2/result.json`, SHA-256
`c25b58b35e3dc69803c23fdd629d348fa9d8b35c770497c3948936e72d12fd13`.
Manifeste vérifié des 30 pièces
`lot53-keyboard-to-pixel-r2/sha256-manifest.json`, SHA-256
`de6fe90337a98cc6a00054c1bdd090593e4730e34f2ae189af5b1748ac09b610`.
Le dossier totalise 110 431 octets. L’analyse a été rejouée
depuis ces pièces après le retrait des profils, journaux et copies
temporaires sur E:. Le programme de capture de 284 672 octets
reste disponible sur E: pour le prochain essai comparatif.

La suite runtime compte 111 réussites et 3 tests ignorés.
Le contrôle Cargo du binaire avec la seule fonctionnalité
`module-game` réussit. La recette graphique séparée confirme la
traversée, la remise du jeton et la reconnexion avec le nouveau
runtime. Reçu `lot53-installed-passage-regression/result.json`,
SHA-256 `9c1dc6b50741d06b2590b4976ce17cd75fb6c5ea3710959237126176cf2c8af3`.
Manifeste des 17 pièces, SHA-256
`08554d47f995f0f8e4a015d7508a8e5416ef4572aaa00d7ff533f9907f625ef4`.
Ce dossier conserve 25 680 octets. Le retrait de l’essai de mise au
point remplacé et des nouvelles captures qui reproduisent celles du
lot 51 a libéré 4 151 256 octets sur F:.

## Lot 54 — Réduire le délai du premier déplacement visible

Deux clients graphiques Windows du jeu installé Le Grand Plateau
ont joué en QUIC avec le serveur Rust sur le même PC. Le profil
graphique est Faible, l’écran à 144 Hz, le rendu en FIFO. Deux
blocs par réglage alternent 24, 96, 96 et 24 m/s². Les messages
de démarrage des trois processus confirment le réglage commun.
La vitesse de marche reste de 3 m/s et le freinage de 32 m/s².

| Mesure au p95 sur 32 entrées par réglage | 24 m/s² | 96 m/s² |
| --- | ---: | ---: |
| Premier pas physique | 6,67 mm | 26,67 mm |
| Injection → première image mise en file | 28,73 ms | 28,94 ms |
| Première image mise en file → déplacement visible d’un pixel chez l’hôte | 74,46 ms | 11,45 ms |
| Injection → déplacement visible d’un pixel chez l’hôte | 95,54 ms | 39,87 ms |
| Injection → déplacement visible d’un pixel chez l’invité | 88,71 ms | 61,64 ms |

Le p95 de la référence varie entre campagnes. Au lot 53, il
valait 54,06 ms en profil Faible. Dans cette comparaison,
les pointes de la référence se concentrent en marche avant.
Les 32 entrées par réglage ont franchi le seuil d’un pixel
dans les deux vues. Aucun des 16 témoins par réglage ne l’a
franchi. La mise en file ne change guère. L’amélioration
mesurée vient du déplacement visible après cette mise en file.

Les deux relectures graphiques ont enregistré un ramassage,
deux admissions de l’invité et la reprise à la même position
horizontale. L’inventaire persisté contient une seule unité.
Le plus long délai mesuré entre envoi du mouvement et
confirmation serveur vaut 20,06 ms avec la référence et 20,18 ms
avec le nouveau réglage, sur six départs par réglage en boucle
locale.

Une deuxième série garde 96 m/s² et alterne le rendu parallèle,
synchrone, synchrone et parallèle. Les deux fenêtres de chaque
bloc confirment le mode prévu. Le test conserve l’écran à 144 Hz,
le profil Faible et le seuil d’un pixel natif.

| Mesure au p95 sur 32 entrées par mode | Parallèle | Synchrone |
| --- | ---: | ---: |
| Premier pas → première image mise en file | 12,81 ms | 7,96 ms |
| Injection → déplacement visible d’un pixel chez l’hôte | 39,39 ms | 32,76 ms |
| Injection → déplacement visible d’un pixel chez l’invité | 68,14 ms | 81,10 ms |

Le p95 local en synchrone passe sous 33 ms dans cette série.
La médiane vaut 19,42 ms et le maximum 39,49 ms. Le mode
parallèle garde l’avantage dans la vue invitée. Aucun des 16
témoins par mode ne franchit un pixel. L’accélération et le
rendu synchrone restent des réglages de qualification. Il reste
à qualifier le profil à 60 images/s et la partie entre machines
sur deux accès Internet réels.

Les trois reçus sont rattachés à
`lot54-motion-start-r2/sha256-manifest.json`. Le manifeste des
75 pièces a été vérifié. SHA-256
`9942c09badefb01bf45c17001e2815ac99b4f1986ad9ad44408ebd5d000cdafd`.

- Accélération, `result.json`, SHA-256
  `09cbdc06b030c10c3ff0c52606af96c083bdbc8ad101a2332cbd62aba872936a`.
- Rendu, `schedule/result.json`, SHA-256
  `5913221e7d2e1bb47bdf5f44d1dace520960c357f49e0079133e9206d3a4dcba`.
- Reconnexion et ramassage, `replay-result.json`, SHA-256
  `71c900f1beb37645135a924a6cb40157311af8100105fe2c0fb20b83419fa0ea`.

La suite runtime donne 111 tests réussis et 3 ignorés. La
vérification Cargo du binaire sans les fonctions de qualification
réussit. La recette graphique installée, avec les deux réglages
expérimentaux demandés, repasse la traversée et la remise du jeton,
puis l’interruption du chargement et la reconnexion. Reçu
`lot54-passage-responsive/result.json`, SHA-256
`7f0365c99872cf6fb5a505d153dc19de333a75a008e22645243107a1fb72fd37`.
Manifeste de ses 17 pièces, SHA-256
`135701f189dd5a86928e31283701d6e53543e677ec24fcae93dddd5959d57826`.

Les comparaisons occupent 229 635 octets et la recette de passage
26 930 octets. Les deux analyses ont été rejouées depuis les
pièces conservées après le retrait de 229 036 octets temporaires
sur E:. L’essai remplacé et les captures qui répétaient les preuves
graphiques précédentes ont libéré 8 375 672 octets sur F:.

## Lot 55 — Mesurer le déplacement visible à 60 images/s

Le runtime de qualification cadence la boucle des deux clients
à 60 images/s par échéances périodiques. Il enregistre les mises
en file de chaque fenêtre pendant la capture du bureau. L’appui
est lu lors du prochain passage de cette boucle. L’écran reste
à 144 Hz. La capture DXGI mesure le premier déplacement visible
d’un pixel dans l’image du bureau. L’essai porte sur deux clients
Windows du jeu installé Le Grand Plateau, en QUIC sur le même PC,
en profil Faible et avec l’accélération de 96 m/s².

Les quatre blocs Vulkan alternent rendu parallèle, synchrone,
synchrone et parallèle en FIFO. Les deux clients ont soumis de
59,95 à 60,00 images/s pendant les mesures. Chaque mode compte
32 appuis, mêlant marche avant et arrière, et 16 témoins sans
entrée. Tous les appuis et aucun témoin atteignent le seuil
d’un pixel dans les deux vues.

| Mesure au p95, Vulkan à 60 images/s | Parallèle | Synchrone |
| --- | ---: | ---: |
| Injection → lecture de l’entrée par le jeu | 16,44 ms | 17,04 ms |
| Premier pas → première image mise en file | 7,29 ms | 7,58 ms |
| Injection → déplacement visible d’un pixel chez l’hôte | 33,05 ms | 33,25 ms |
| Injection → déplacement visible d’un pixel chez l’invité | 54,06 ms | 73,97 ms |

Le parallèle réduit le délai observé dans la vue invitée. Le
résultat local se trouve au voisinage de la cible de 33 ms.
L’attente jusqu’à la lecture d’entrée représente la plus longue
phase identifiable avant le premier pas dans cette série.

La comparaison des backends garde le rendu parallèle, la même
scène et les mêmes entrées. Au premier essai Direct3D 12, les
repères étaient absents de la capture de référence. Un rejeu
graphique a confirmé le rendu.
La série retenue attend sept secondes après la prise du focus
dans les quatre blocs en ordre Vulkan, Direct3D 12, Direct3D 12,
Vulkan. Les deux clients ont soumis de 59,88 à 60,00 images/s.

| Mesure au p95 sur 32 appuis par backend | Vulkan | Direct3D 12 |
| --- | ---: | ---: |
| Premier pas → première image mise en file | 7,24 ms | 14,68 ms |
| Injection → déplacement visible d’un pixel chez l’hôte | 32,09 ms | 38,20 ms |
| Injection → déplacement visible d’un pixel chez l’invité | 67,99 ms | 67,74 ms |

Le rapprochement des deux séries Vulkan parallèles donne
64 appuis et 32 témoins sur quatre blocs comparables, avec deux
durées d’échauffement. Le p95 local consolidé vaut 32,09 ms,
la médiane 19,52 ms et le maximum 33,10 ms. Le p95 dans la vue
invitée vaut 67,67 ms. Le p95 de la première série Vulkan
parallèle, 33,05 ms, indique une marge faible. La preuve
porte sur un runtime de qualification, deux clients graphiques
locaux avec leur cadence à 60 images/s et un bureau à 144 Hz.
La Gate 8 garde la qualification du profil de production et
les essais entre machines sur deux accès Internet réels.

Le manifeste des 76 pièces
`lot55-cap-60/sha256-manifest.json` a été vérifié. SHA-256
`9fce0a8b241aabb9f624684c22f2490d9652e64ef67f0ac3d074374c93c227c6`.

- Ordonnancement du rendu, `result.json`, SHA-256
  `549eb3d952cbb6f8d32fc84e4f1cb49b959df777fc9a3c5b132181a6ab39e17c`.
- Comparaison des backends, `backends-r2/result.json`, SHA-256
  `ae2d9bd1121bd121dbf3df85542bd5824418e894610a11e2ad7c1295b1521ae9`.
- Deux séries Vulkan parallèles, `vulkan-replicated.json`, SHA-256
  `4990a5aaa12b1a6813a9df0931cbfc141d17a07c8459cb0f3d126173c8414f1e`.

La suite runtime compte 111 réussites et 3 tests ignorés.
La vérification Cargo du binaire sans les fonctions de qualification
réussit. La recette installée a repassé le changement de zone,
la remise du jeton et la reconnexion après interruption avec les
réglages Vulkan, 60 images/s et accélération de départ à 96 m/s².
Reçu `lot55-passage-60/result.json`, SHA-256
`39cfa22fe3ff96fe4fd3a9fb3b4dfeaa3e6ce062fa796bdb2e2057df2a437d9f`.
Manifeste vérifié des 17 pièces, SHA-256
`1f3abe0a1e22ecde8975e2dc8252cd1a9bd57fb9661c24693e76f946d2280666`.

Les mesures occupent 646 209 octets et la recette de passage
26 939 octets. Les trois analyses ont été rejouées depuis ces
preuves après le retrait de 222 330 octets temporaires sur E:.
Le retrait de l’essai de mise au point remplacé et de captures
redondantes a libéré 6 387 085 octets sur F:.

## Lot 56 — Profil coopératif dans le jeu Release installé

Le client et le serveur coopératifs prennent leur accélération de
départ de la même configuration. Elle vaut 96 m/s². La marche
vaut 3 m/s et le freinage 32 m/s². Le client règle sa cadence à
60 images/s. Les versions de connexion 5 et 6 identifient cette
prédiction pour deux joueurs et pour un groupe plus grand.
La version de l’identité de sauvegarde reste 1. Un test QUIC
présente l’ancienne version avec la bonne clé et la bonne carte.
La demande est refusée, puis les deux clients compatibles
reprennent leurs places. La suite runtime donne 111 réussites
et 4 tests ignorés, dont la recette graphique exécutée ensuite.

Le binaire `forge-module` a été compilé en Release avec la seule
fonctionnalité `module-game`. Son SHA-256 vaut
`ef19b5bbcd38d2bc39c23a5a4b79be5c496407ea91d9b0b5f2ad371cc1d039e2`.
Le kit a réassemblé une application privée avec l’archive
Studio du Grand Plateau et le profil graphique Faible. Le
service d’installation a installé les paquets et vérifié le
plan de lancement. Deux fenêtres et une autorité séparée ont
utilisé cet exécutable installé. L’amorce du test reprend le
contrat normal du launcher avec la configuration de session
temporaire. Le rendu utilise Vulkan et FIFO.

| Entrée clavier → déplacement visible d’un pixel | p50 | p95 | Maximum |
| --- | ---: | ---: | ---: |
| Vue de l’hôte | 16,64 ms | 26,18 ms | 26,33 ms |
| Vue de l’invité | 53,51 ms | 67,67 ms | 67,71 ms |

Les deux blocs mesurent 32 appuis et 16 témoins sur le même PC
Windows en QUIC. Aucun témoin n’atteint un pixel. L’écran est
à 144 Hz. Un bloc distinct, avec le journal de présentation
activé, confirme 60,00 images/s soumises dans les deux vues.

L’hôte a ramassé une pierre par la touche E. Le serveur a
persisté une unité. L’invité a parcouru 1,78 m, fermé sa
fenêtre et relancé un nouveau processus avec la même invitation.
Le serveur a observé successivement deux joueurs, l’hôte seul
puis deux joueurs. La position horizontale de l’invité dans
la sauvegarde est identique avant et après son retour.
La recette graphique s’est terminée avec succès et le serveur a
enregistré la campagne à l’arrêt. Le résultat qualifie le profil
Release sur le poste de référence. Les essais entre machines et
sur deux accès Internet réels restent ouverts.

Le dossier `lot56-installed-release-r5` conserve 131 710 octets
et 24 pièces dans son manifeste vérifié. Le résultat a pour
SHA-256 `4e0331b5927a11030862520744810ccb780c9884e25a78f1b7c1f0766c8c0046`.
Le manifeste a pour SHA-256
`b6b7d9a7e28c3925b745d3389f32b08c0943dcbda068f504ff23bbc4aad3db73`.

Le candidat privé réutilisable occupe 174 397 957 octets sous
`E:/OpenRPG_Forge/.build/qualification-data/gate8-release-20261120`.
L’application, le module, l’installateur et le reçu de candidat
ont été copiés puis relus par SHA-256. Leurs empreintes correspondent
à celles de l’export installé pendant la partie mesurée. Le reçu
`lot56-installed-release-candidate-r2/retained.json` a pour SHA-256
`89da68929192d0188e1cf1e4edc2ecbb69789ff3f687a962ba2286a23e00bdd7`.
Les essais remplacés ont libéré 36 356 octets sur F: et les copies
temporaires des pilotes 34 125 octets sur E:.

## Lot 57 — Invitation IPv4 Internet dans le launcher

Le mode **Sur Internet** demande l’IPv4 locale du PC, l’IPv4
publique et le port UDP. L’autorité écoute sur le port choisi.
L’hôte joue par l’adresse locale. Les codes `fi1` et `fi2`
contiennent l’adresse d’invitation publique, la clé de place et
le certificat QUIC. Le launcher conserve cette destination
dans la session du serveur afin de la retrouver à la réouverture.
Le trajet sur Internet utilise la redirection du même port UDP
sur le routeur de l’hôte.

Le contrat frontend et les 38 tests Rust réussissent. Ils
couvrent les invitations Internet de deux et quatre places,
la cohérence du port, la présence du certificat et la lecture
du réglage de la session après réouverture. Le contrôle UX
ne signale aucune alerte. Le launcher a compilé en Release et
deux installations privées de l’export ont été vérifiées.
Le module et le runtime Release ont les empreintes du lot 56.

La capture `lot57-internet-launcher-r2/internet-settings.png`
montre les réglages dans le véritable WebView du jeu installé.
Cet essai a franchi le contrôle du port et la récupération du
même code après réouverture du launcher. Il a lancé le client
hôte, puis le pilote Windows n’a pas pu mettre le launcher de
l’invité au premier plan. La dernière répétition est restée
au sélecteur, avec un refus d’action de l’API d’accessibilité.
La recette graphique complète de ce nouveau launcher reste
à confirmer. L’adresse publique de test est restée une donnée
d’invitation sur ce poste. La traversée de deux accès Internet
reste à mesurer.

Le nouveau candidat privé est conservé sous
`E:/OpenRPG_Forge/.build/qualification-data/gate8-internet-20261120`.
Ses quatre fichiers vérifiés occupent 174 552 581 octets. Le
reçu `lot57-internet-launcher-r6/retained.json` a pour SHA-256
`678e7de994f517ebc79a0321a17ef55170cc947afe8cd0503828cdf6986f3d19`.
Le rapport `lot57-internet-launcher-r6/result.json` a pour SHA-256
`4ade4434b74988705d463c401269407f8621cdf5742c0538a59f3bfea1d7a495`.
Le manifeste des sept pièces a pour SHA-256
`280e7568a88eaafc43c893d015636618e4cfc23506532e0016cd734de17fc973`.
Le dossier principal conserve 33 915 octets. La capture et ses
reçus occupent 98 583 octets. Le lot a retiré 24 293 octets
d’essais remplacés sur F: et 28 579 octets de copies sur E:.

## Lot 58 — Reprise de la recette du lanceur invité Release

Deux installations privées distinctes ont été vérifiées depuis le
candidat Internet du lot 57. Leurs exécutables et le module correspondent
aux empreintes du paquet. Le serveur Release a annoncé un port QUIC sur
l’IPv4 privée. Le vrai lanceur de l’invité a ouvert la page Multijoueur.
La soumission du code par l’API d’accessibilité n’a créé aucun processus
de jeu. Le contrôle qui précède un clic physique a attribué la fenêtre
sous le pointeur à `PickerHost`, classe `Shell_SystemDim`. La boîte
« Sécurité Windows » était au premier plan et aucun clic ne lui a été
envoyé.

Le reçu `lot58-guest-release/precheck.json` est vérifié par manifeste.
Son SHA-256 est `861bcb5052aa01a342143d43b6167015cdc7be503ada2dc0439bdccf55ca1704`.
Le dossier de preuve conserve 1 372 octets. Trois états temporaires sans
interaction totalisant 7 707 octets ont été retirés des preuves.
Les deux installations restent disponibles pour reprendre l’essai.

Une seconde recette a ouvert les clients graphiques depuis leurs plans
Forge Delivery dans les deux installations privées. Le serveur a observé
deux joueurs, puis le seul hôte après interruption du processus invité,
puis deux joueurs avec un nouveau processus à la même place. Les trois
fenêtres ont initialisé le rendu Vulkan. Le serveur a quitté avec le code
0 et sa sauvegarde contient toujours deux places. Cet essai teste le
parcours direct en QUIC privé sur un PC. Il ne mesure aucun délai de
mouvement et ne soumet aucun code dans le lanceur.

Le reçu `lot58-release-presence/presence.json` a pour SHA-256
`13d8a83494638db9be2100dd0a7c74bd17e92eac6eacc916228b82cbb1b36d2c`.
Les trois pièces vérifiées occupent 16 664 octets, pilote compris.
Les sessions de travail terminées ont libéré 57 630 octets sur E:.

La prochaine recette doit vérifier les deux admissions par le même code,
la reprise de position et une nouvelle capture des deux fenêtres. Le
lot 56 reste la référence Release sur ce poste pour le déplacement,
le ramassage, la reconnexion et le délai jusqu’au premier mouvement
visible. L’essai sur deux accès Internet indépendants reste ouvert.

## Lot 59 — Héberger jusqu’à la commande d’arrêt

Le délai d’une heure que le lanceur appliquait à chaque partie empêchait
une recette d’endurance de deux heures. Le lanceur compatible demande
désormais au serveur Rust de poursuivre jusqu’à la commande d’arrêt. Le
runtime vérifie le contrôle de l’autorité et le chemin réservé de cette
commande avant d’ouvrir la partie. La configuration bornée reste lisible
par les runtimes précédents et sert toujours aux essais à durée fixe.

Le test accéléré du jeu installé utilise une durée configurée d’une seconde.
Le serveur borné s’arrête et sauvegarde après 0,93 s observée à partir de son
signal de disponibilité. Dans le mode hébergé, la télémétrie confirme que
l’autorité tourne toujours à trois secondes. La commande d’arrêt termine le
processus avec le code 0 et marque la campagne enregistrée. Le même mode
est refusé avant disponibilité en l’absence du contrôle d’autorité.

Le véritable lanceur Release a démarré le serveur et le client graphique
hôte. Le client graphique invité a rejoint par lancement direct. Sur ce PC,
le transport **Sur cet ordinateur** utilise TCP en boucle locale. Le tableau
de bord a affiché 2/2 joueurs, 60 pas/s, 38,6 Mo de mémoire résidente et
112,8 Go libres. Les relevés Windows correspondants étaient de 38,59 Mo et
112,83 Go. Les deux clients sont restés connectés pendant la fermeture du
lanceur. À sa réouverture, il a retrouvé la même autorité. La fermeture
explicite de la partie a enregistré les deux places.

Les cinq fenêtres d’une seconde avec administration ouverte ont donné un
p99 par fenêtre de 0,55 à 0,62 ms. Les cinq avec administration fermée ont
donné 0,61 à 3,70 ms, avec le maximum dans la première fenêtre après
fermeture. La cadence est restée proche de 60 pas/s et le compteur d’échéances
dépassées à zéro. Cette courte série mesure le pas du serveur. L’endurance
de deux heures sous charge et la latence du mouvement sur ce nouveau paquet
restent à mesurer. La boîte « Sécurité Windows » reste ouverte, ce qui
laisse aussi en attente la saisie d’une invitation dans le lanceur invité.

Les 16 tests coopératifs du runtime, les 38 tests du lanceur autonome et la
recette Release installée ont réussi. Le candidat privé
`.build/qualification-data/gate8-managed-host-20261120` conserve quatre
fichiers vérifiés pour 174 548 485 octets. Le reçu
`lot59-managed-host-b/retained.json` porte l’empreinte
`a22128887b1ed20b71506c7de85857f6d52abff57da13f9a455e344c200314fd`.

Les pièces `lifetime.json` et `dashboard.json` du même dossier consignent
les délais, les PID, les ressources et la reprise du tableau de bord. Leurs
SHA-256 sont respectivement
`93a2237679cf9b824c3d88f2b814ff500ea867c35c582df0ed6467eb9b17a49c` et
`b0ada174e4e1dd47c6875320270f60d8fa889b7f11167cb74e3eddcf7bfbd67c`.
Le dossier de preuve et son manifeste relu occupent 49 401 octets. Les
essais remplacés sur F: ont libéré 11 706 octets. Le retrait de la première
installation temporaire et des copies de travail sur E: a libéré au moins
498 394 249 octets.

## Lot 60 — Renouveler les invitations au redémarrage du serveur

Le lanceur génère deux ou quatre codes aléatoires pour la nouvelle autorité.
Le runtime distingue ces codes d’admission des clés qui attribuent les
places dans une sauvegarde existante. Le registre local version 2 conserve
les codes pendant l’hébergement pour permettre la réouverture du lanceur.
À l’arrêt propre, le registre d’enregistrement repasse au format 1 et retire
les codes de session. Lorsqu’une autorité en cours utilise le registre au
format 1, le nouveau lanceur conserve le mode d’admission historique.

Un premier démarrage du nouvel export Release a repris, dans un profil
isolé, une sauvegarde écrite par l’ancien export installé. L’hôte et
l’invité ont ouvert deux fenêtres graphiques. Le lanceur a réaffiché le
même code après réouverture pendant que le serveur tournait. Après
arrêt propre et nouveau démarrage, le serveur a explicitement refusé
l’ancien code et la clé d’attribution durable de la place. Le même
message d’admission avec le nouveau code a obtenu un instantané.
L’invité graphique a retrouvé son personnage. Les deux arrêts ont
enregistré les mêmes places et retiré les codes du registre.

Cette recette utilise le lanceur en mode **Sur cet ordinateur**, TCP en
boucle locale, et le lancement direct du client invité installé. Un
essai Release séparé a admis un invité graphique en QUIC authentifié
sur ce PC. Le test de régression QUIC a redémarré une campagne répartie
sur deux cartes. L’invité réadmis avec le nouveau code a conservé son
personnage et son objet, tandis que les anciens accès ont été refusés.
Les quatre tests du registre, les 17 tests coopératifs et les 38 tests
du lanceur autonome ont réussi. La révocation individuelle et
l’expiration à échéance pendant une session restent ouvertes pour N11.

Le dossier `lot60-session-invitations-a` conserve les reçus de la
recette Release, du contrôle QUIC et de l’assemblage. `result.json`
porte le SHA-256 `419c88a7d7b811989f5c895262bab9544d6904251222e5a99908b58c317c26e0`.
`quic-release.json` porte le SHA-256
`627959c9a4567e28a27f0452e5936cfc4202cae9795d927094296d41f6e396f5`.
Le candidat privé `.build/qualification-data/gate8-session-invitations-20261120`
conserve quatre fichiers vérifiés totalisant 174 567 429 octets.
Le dossier de preuve et son manifeste occupent 51 944 octets. Le
journal remplacé a libéré 865 octets sur F: et les profils temporaires
et copies d’essai ont libéré 8 262 108 octets sur E:.

## Lot 61 — Remplacer un code invité pendant la partie

L’hôte peut remplacer le code de la place sélectionnée dans le lanceur.
Les codes invités ont une durée de quatre heures et le serveur contrôle
leur validité à l’admission et à la reconnexion. Le code de l’hôte suit la
durée du serveur. Le registre version 3 permet de retrouver le contrôle
local authentifié après réouverture du lanceur. Le serveur conserve les
codes courants en mémoire. La commande passe par le travailleur de contrôle
en boucle locale. La simulation consulte les codes par une lecture non bloquante.

Dans le jeu Release installé, l’hôte a utilisé **Remplacer le code** avec
deux clients graphiques connectés. Les deux sont restés présents pendant
le changement puis la fermeture du lanceur. Après réouverture, le lanceur a
retrouvé le nouveau code auprès de la même autorité. Le départ de l’invité a
libéré sa place. L’ancien code a reçu un refus explicite. Le nouveau a permis
un retour dans une nouvelle fenêtre de jeu au même personnage sauvegardé.
La recette s’exécute sur un PC en TCP en boucle locale, avec lancement direct
de l’invité installé.

Une seconde recette, sur le même binaire Release, a accepté un code limité
à cinq secondes, l’a refusé après échéance puis a accepté son remplacement
sur le même serveur. L’arrêt a enregistré la campagne. Le test QUIC a aussi
vérifié que le remplacement conserve l’objet de l’invité à son retour. Le
contrôle local a refusé la commande avec le jeton d’une autre autorité et
conservé les codes des autres places. Neuf tests du contrôle local,
17 tests coopératifs, 38 tests du lanceur et la recette Release ont réussi.
Le contrat du frontend couvre la sélection de la place, le libellé
**Code expiré** et la copie désactivée dans cet état. Le contrôle UX statique
ne relève aucune alerte.

La commande d’expulsion depuis le lanceur reste à réaliser. L’endurance
et la latence sur deux accès Internet indépendants restent à qualifier.

`lot61-live-invitations-a/result.json` a pour SHA-256
`43229f4a580aeb50f7a00f99e245395595ecca1e60a27151d17cba9a3aa071cc`.
Le candidat privé `.build/qualification-data/gate8-live-invitations-20261120`
conserve quatre fichiers vérifiés totalisant 174 646 789 octets. Le dossier
de preuve et son manifeste vérifié occupent 47 676 octets. Les copies de
travail et le profil d’essai retirés sur E: ont libéré 156 800 octets.

## Lot 62 — Déconnecter un invité depuis le lanceur

Le bouton **Déconnecter l’invité** vise la place invitée sélectionnée.
L’autorité renouvelle son code et invalide la connexion en cours. Au
prochain pas, elle retire la présence et les intentions en attente de
cette connexion. Le contrôle local nécessite le jeton d’administration.
Une répétition de la même commande ne retire pas une connexion admise
entre-temps avec le nouveau code. Les autres places gardent leur accès.

Le lanceur Release installé a déconnecté l’invité alors que ses deux
clients graphiques étaient présents. Le serveur a confirmé la présence
du seul hôte pendant que la fenêtre de l’invité était encore ouverte.
Il a ensuite refusé l’ancien code dans un message d’admission portant
la même identité de jeu que la demande acceptée avec le nouveau code.
La réouverture du lanceur a retrouvé ce nouveau code sur le même serveur.
Un nouveau client graphique a repris le personnage invité. Le serveur a
enregistré la campagne à l’arrêt. Cet essai utilise TCP en boucle locale
et le lancement direct des clients invités installés.

Une autre recette avec le même runtime Release a observé la présence,
la déconnexion et le retour d’un invité graphique en QUIC authentifié
sur ce PC. Le test coopératif QUIC confirme la livraison du motif de
déconnexion et la conservation de l’objet de l’invité à son retour.
Les neuf tests du contrôle local, les 17 tests coopératifs, les 38 tests
du lanceur et la recette Release ont réussi. Le contrat du frontend
vérifie aussi le ciblage de la place sélectionnée. Le contrôle UX
statique a donné zéro alerte.

`lot62-disconnect-a/result.json` a pour SHA-256
`ba4c1b9b88a20af1485835a2abe44673e165f5bd899db4c6b08875600f0232da`.
Le reçu `quic-release.json` du même dossier a pour SHA-256
`a46a8e488d2d58f66255d57f6878bf67859f3849290d034041b2131db709f55f`.
Le candidat `.build/qualification-data/gate8-disconnect-guest-20261120`
contient quatre fichiers vérifiés pour 174 669 317 octets. Le dossier
de preuve et son manifeste occupent 49 489 octets. Le dossier d’essai
et les copies retirés ont libéré 156 866 octets sur E:. Le journal
remplacé a libéré 4 224 octets sur F:.

La qualification sur deux accès Internet indépendants, la mesure
d’endurance et le contrat d’extension LLM restent ouverts.

## Lot 63 — Endurance Release à quatre places terminée

L’export privé du lot 62 a été installé et vérifié avec ForgeDelivery.
Deux clients graphiques natifs utilisent Vulkan et deux clients Rust
envoient des intentions de déplacement à 30 Hz par place. Les quatre
places sont connectées à la même autorité par QUIC en boucle locale.
Le tableau de bord est celui du lanceur installé du jeu.

L’étalonnage de 40 secondes a confirmé le ramassage d’un objet et sa
présence dans l’inventaire après arrêt et redémarrage de l’autorité.
Rejouer la même intention n’a créé aucune seconde transaction.
Sur 38 relevés, la valeur maximale du p99 calculé par fenêtre d’une
seconde est de 0,817 ms, avec zéro échéance manquée dans les blocs.
Le SHA-256 de `lot63-calibration-final/result.json` est
`66f5f76b9c25f92d5c91edbeb35c7854fb18bba2966687ed39611dc94c7d0c6b`.
Le dossier vérifié occupe 17 148 octets. L’essai redondant et son journal
ont été retirés, libérant 19 041 octets de preuves temporaires.

Le 20 novembre à 05 h 42, heure de Paris, le superviseur a lancé l’essai
de deux heures avec le même export. Après deux minutes de chauffe,
quatre blocs de 30 minutes alternent le tableau de bord ouvert, fermé,
fermé puis ouvert. Le premier bloc a confirmé 50 échantillons avec les
quatre places connectées et zéro échéance manquée. L’autorité reste la
même et le lanceur s’y rattache à chaque réouverture. Les relevés incluent
la cadence, les échéances, le RTT et les débits QUIC, les pertes, le CPU
et la mémoire du serveur. La comparaison utilise les p99 du serveur
calculés par fenêtres d’une seconde. Le p99 de tous les pas réunis et
la latence en jeu entre deux accès Internet restent à qualifier.

Le lancement et les empreintes sont dans `lot63-endurance/run-start.json`
du catalogue central `Preuves-et-analyses/actives/gate8-multijoueur`.
Le suivi actif est dans `.build/tmp/gate8-endurance-20261120/progress.json`
du workspace. Le superviseur porte le PID 25176 et le serveur le PID
15820 pendant la mesure.

À 06 h 14, heure de Paris, le premier bloc de 30 minutes s’est terminé.
Le CSV compte 1 783 relevés sur ce bloc, avec une cadence médiane de
59,998 pas/s et zéro échéance manquée. Le plus haut p99 observé sur
une fenêtre d’une seconde vaut 8,173 ms. Le superviseur a fermé le
tableau de bord et a retrouvé les quatre places sur le même PID
serveur au début du deuxième bloc. Le p99 de tous les pas et la
comparaison complète des deux états de la fenêtre restent ouverts.

Sur les onze premières minutes de chaque bloc, les 654 relevés par état
donnent une cadence médiane de 59,998 pas/s et zéro échéance manquée.
La médiane des p99 calculés par seconde vaut 0,634 ms fenêtre ouverte
et 0,670 ms fenêtre fermée. À 06 h 15 min 26 s, un relevé du bloc fermé
atteint 13,946 ms au p99 et 0,842 ms au p95. Une seule fenêtre dépasse
12,500 ms sur les 2 511 relevés examinés. Les relevés adjacents restent
sous 0,71 ms au p99. Le verdict du budget global exige la trace par pas.

Le 20 novembre à 06 h 44, le même serveur a dépassé une heure utile
et commencé le troisième bloc, fenêtre fermée, avec les quatre places.
Le bloc fermé terminé compte 1 782 relevés. Les deux blocs à ce stade
ont la même cadence médiane de 59,998 pas/s et zéro échéance manquée.
Le CPU moyen du serveur représente 9,01 % d’un cœur logique sur le bloc
ouvert et 8,28 % sur le bloc fermé. La fenêtre a été alternée sur la
même partie.

Dans le troisième bloc, le relevé de 06 h 47 min 28 s porte le compteur
de zéro à trois échéances manquées. Le p99 de cette seconde vaut
28,029 ms. Les quatre places restent connectées. La cause et le taux
final sont à examiner sur la trace par pas du prochain candidat.

La mesure et la reprise se terminent le 20 novembre à 07 h 45, heure de
Paris. Le contrôle indépendant recalcule les quatre blocs à partir de
7 130 observations. Chaque bloc donne une médiane de 59,998 pas/s à
l’arrondi. Les quatre échéances manquées se situent dans le troisième
bloc, tableau de bord fermé. Après arrêt et redémarrage, l’invité de la
place 2 retrouve le ramassage et sa tentative répétée laisse un seul
reçu. L’audit relit un total de `[0, 0, 1, 0]` objet en inventaire et
une séquence d’effet durable égale à 1.

La médiane des p99 par fenêtre d’une seconde vaut 0,706 ms tableau de
bord ouvert et 0,670 ms fermé, soit un écart de 5,373 %. Le budget de
5 % s’applique au p99 calculé sur tous les pas retenus par état de
la fenêtre. Cette mesure relève du lot 70. Le résultat et le contrôle
indépendant figurent dans `lot63-endurance/result.json` et
`lot63-endurance/independent-audit.json`. Le SHA-256 du résultat vaut
`4b63ed37e2cbabb7fb06ecc9a45b12a0a763b2ea88a49da0c367e4329736023f`.

Pendant le troisième bloc, le propriétaire signale des déplacements
visuellement saccadés. Le pilote fait suivre aux places 2 et 3 une cible
qui décrit un cercle, avec des intentions envoyées à 30 Hz et une
orientation maintenue fixe. Sur six intervalles de relevé consécutifs,
les deux places ont reçu respectivement 1 808 et 1 806 instantanés pour
autant de pas. La demi-minute contemporaine de télémétrie donne 59,997
pas/s en médiane, un RTT maximal entre places de 108 µs en médiane et
un compteur d’échéances stable à trois. La cadence des images et le
mouvement dessiné par le client restent à mesurer ensemble sur une
trajectoire rectiligne, en vue locale puis en vue distante.

Le pilote réduit l’amplitude de l’axe à l’approche de sa cible. Le
contrôleur partagé normalise cet axe avant de lui appliquer la vitesse
de marche de 3 m/s. La cible tourne à environ 0,98 m/s. Les distances
cumulées sur les positions reçues des deux places sont de 60,73 m et
60,00 m sur 30 s vers 07 h 13, avec autant d’instantanés reçus que de
pas produits. Un modèle plan à 60 Hz sans collisions, avec commandes
à 30 Hz et accélération de 96 m/s², reproduit 60,88 m en 30 s et 341
changements de direction de commande supérieurs à 90°. Dans le même
modèle, conserver l’amplitude de l’axe donne 29,09 m et aucun changement
de direction supérieur à 90°. Ce résultat explique l’oscillation
du pilote autour de sa cible. La vérification graphique séparée vise
le déplacement d’un joueur au clavier.

Le rejeu de diagnostic reprend le plan de lancement du jeu installé et
les deux fenêtres du lot 56. Le script
`.build/tmp/gate8-motion-cadence-20261120/run-motion-cadence.ps1` se lance
depuis le poste de qualification après l’endurance et la validation
Rust différée. Dans chaque vue, la capture DXGI suit le repère du même
personnage pendant des appuis prolongés en avant et en arrière, avec
des essais sans appui. Le mode `-Profile` rapproche ces mesures des
horodatages de présentation de chaque client. L’analyse a distingué
une avance toutes les 50,01 ms d’une présentation toutes les 16,67 ms
sur des données synthétiques. La capture en jeu reste à exécuter.

## Lot 64 — Contrat de reformulation facultative à vérifier

Le runtime Rust dispose d’un contrat pour proposer la reformulation d’un indice
déjà autorisé. Le texte d’auteur est disponible immédiatement. Un seul appel
fournisseur peut s’exécuter et quatre requêtes peuvent attendre. Le délai maximal
est de 750 ms. Le travailleur vérifie la taille, le schéma fermé, l’identifiant et
la capacité de la réponse. L’autorité invalide aussi le résultat quand la
présence ou le contexte du dialogue change. Une réponse acceptée fournit un texte
temporaire. Les actions et leur sauvegarde suivent le contrat de jeu existant.

La recette prépare deux connexions QUIC sur un module de test exporté. Elle
compare le dialogue d’auteur, le ramassage, le combat, la quête et la reprise
de campagne avec le fournisseur désactivé, bloqué, indisponible puis incohérent.
Le test injecte le contrat après l’offre de dialogue de l’autorité. Le lanceur
et le dialogue du jeu distribué n’activent encore aucun fournisseur. La
compilation et la recette attendent la fin de la mesure du lot 63. La charge
CPU et GPU d’un modèle local reste à mesurer.

## Lot 65 — Mesure du p99 de tous les pas de simulation

Le lot 63 relève les percentiles de chaque seconde. Même avec une cadence
régulière, prendre la médiane de ces p99 ne mesure pas le p99 de tous les pas.
La vérification du plafond de surcoût de 5 % exige les durées individuelles
dans les phases avec la fenêtre ouverte et fermée.

La commande de lancement de qualification peut désormais transmettre
`FORGE_COOP_TRACE_STEPS=1` au processus serveur. Celui-ci écrit
`cooperative-steps.jsonl` dans le dossier de sa configuration de session.
Le travailleur de télémétrie écrit un lot borné à la fin de chaque fenêtre.
La simulation ne fait aucune écriture de trace sur le disque. Le lanceur
continue à recevoir le même format de télémétrie.

`scripts/gate8/read_step_trace.py` rapproche la trace brute du CSV du lanceur
par horodatage. Il vérifie aussi les rangs affichés, les compteurs et la
continuité des numéros de pas. Puis il compare les p99 calculés sur tous les
pas des phases ouvertes et fermées, en dehors des fenêtres de transition.
Le test synthétique a retrouvé les valeurs de référence, détecté le surcoût
au-delà de 5 % et refusé une trace trouée, un relevé divergent et un bloc
écourté. Une absence de lecture intermédiaire du lanceur reste exploitable
si les pas correspondants sont présents dans la trace source.

Le test Rust de vidage de la trace et la mesure Release instrumentée restent
à exécuter après le lot 63. Ce dernier continue sur son binaire initial.

## Lot 66 — Horloges des deux machines pour la recette Internet

Le rejeu graphique enregistre l’heure de départ du mouvement sur le poste
source et l’heure de sa première projection significative sur l’autre poste.
Le reçu indique aussi la place source et le pas observé. Si l’horloge source
est en avance, la soustraction directe cesse de produire une mesure de zéro.
Les deux horodatages restent disponibles pour appliquer une correction.

`scripts/gate8/read_remote_projection.py` calcule les bornes du p50, du p95 et
du maximum pour une place avec un intervalle de décalage mesuré séparément.
Le sens attendu est l’horloge source moins l’horloge observatrice. Les bornes
doivent couvrir aussi la dérive pendant l’essai. Le lecteur a été vérifié sur
20 mouvements synthétiques avec 75 ms de décalage. Il a aussi refusé les
traces tronquées, les doublons et les mesures incompatibles avec les bornes.

La mesure concerne la projection de l’avatar dans le moteur du client de
qualification. Le premier déplacement visible dans l’image reste une mesure
distincte. La recette N02 doit encore lancer les deux jeux graphiques depuis
des accès Internet indépendants et vérifier admission, mouvement, interaction
et reprise. Le poste hôte compte actuellement une seule passerelle IPv4 active.

## Lot 67 — Calibrer le décalage d’horloge entre les deux postes

Le pilote `scripts/gate8/measure_clock_offset.py` conserve les quatre heures
d’un aller-retour UDP. Il calcule un intervalle en tenant compte du temps
de traitement et d’un retard différent dans chaque sens. Les horloges
doivent rester stables durant les échanges. Pour N02, étalonner avant et
après la partie et documenter la dérive entre ces deux mesures.

Le pilote de qualification répond pendant une courte fenêtre. Il ignore
les datagrammes de taille inattendue et ceux dont la clé éphémère est
incorrecte. Requête et réponse ont la même taille. Le test sur deux
sockets UDP en boucle locale a accepté huit échanges valides et ignoré un
datagramme de 5 000 octets et un autre avec une authentification invalide.
L’intervalle obtenu de −42 à +85 µs inclut le zéro attendu sur cette machine.
Des données synthétiques ont vérifié l’asymétrie du trajet et le refus de
relevés incohérents. La mesure entre deux horloges distantes reste ouverte.

## Audit avant clôture de la Gate 8

La matrice ci-dessous reprend les situations P11 avec leur dernière preuve
utile. Les reçus nommés se trouvent dans la campagne centrale. La version
du candidat et les conditions de chaque essai restent celles du reçu.

| Situation | Preuve exploitable | À vérifier pour la clôture |
| --- | --- | --- |
| N01 — Processus distincts | Lot 56, `lot56-installed-release-r5/result.json`. Le jeu Studio exporté et installé, deux fenêtres Release et une autorité QUIC distincte ont joué, mesuré le mouvement et sauvegardé un ramassage. Le lot 39 a observé quatre fenêtres sur un poste. | Rejouer le parcours sur le candidat final après les changements du runtime. |
| N02 — Deux accès Internet | Lots 57–58. Le launcher Release sait produire une invitation IPv4 publique, retrouve cette invitation après réouverture et lance le client hôte. Deux fenêtres ont repris des places sur le même poste. Lots 66–67 pour la mesure entre horloges. | Jouer et se reconnecter depuis deux accès indépendants par le launcher. Relever route, version, retour des joueurs et délais. |
| N03 — Transport dégradé | Lots 19, 21 et 37. Une coupure de 8,06 s a conservé le ramassage. Les tests QUIC et codec observent datagrammes en désordre et répétés. Les rejeux de deux à quatre fenêtres exercent gigue, pertes et reconnexion. | Rejouer les profils fixés sur le candidat final. À quatre fenêtres, l’ancien p95 de projection de 157,85 ms dépassait le budget de 150 ms. Mesurer aussi les corrections de position et le RTT des confirmations. |
| N04 — Ramassage concurrent | Lots 8, 11 et 21. Deux prises du même objet causent un reçu et un seul changement d’inventaire. Le deuxième joueur reçoit un refus. | Rejouer la course de ramassage dans la recette finale. |
| N05 — Autorité sur les valeurs | Lots 8–11. Le serveur borne les entrées de mouvement, valide le contact et la portée, applique le coût et les dégâts du module, fixe les quantités de ramassage et contrôle la remise de quête. Le codec vérifie les axes et les trames incomplètes. | Confirmer les refus, recalculs et résultats sur le candidat final. |
| N06 — Interruption d’un effet durable | Lots 10 et 51. La remise de quête a une récompense unique après arrêt forcé. Le test Rust du lot 68 a réussi avec une coupure de l’invité entre l’écriture durable et l’acquittement. | Rejouer le parcours métier sur le candidat installé. |
| N07 — Retour avec un état ancien | `lot19-release-outage/result.json`. Le même processus invité retrouve son inventaire et se déplace après réouverture de son lien. Lots 60–62, un nouveau code reprend le même personnage et l’ancien code est refusé. | Vérifier le parcours sous perturbation sur le candidat final, dont le rejeu d’une intention antérieure. |
| N08 — Transition interrompue | Lot 51, `lot51-installed-inventory/result.json`. Deux fenêtres, hôte et invité répartis, chargement interrompu, reprise d’une seule présence avec quête et inventaire cohérents. | Conserver la portée Windows sur le jeu installé et vérifier la non-régression du candidat final. |
| N09 — Admission incompatible | Lots 11 et 56. Certificat d’une autre session, module ou version réseau incompatibles refusés. Le codec couvre tailles, axes et révisions de présence. | Observer le retour d’erreur au joueur et le comportement de l’autorité sur la recette finale. |
| N10 — Arrêt et reprise | Lots 29, 45 et 51. Échec de sauvegarde signalé, point de reprise des déplacements conservé, effet durable et transfert retrouvés après interruption. Le lot 63 a confirmé un seul ramassage après redémarrage et rejeu du même identifiant. | Reprendre le parcours de sauvegarde sur le candidat final. |
| N11 — Quotas et permissions | Lots 61–62. Expiration à échéance, remplacement et expulsion visibles dans le launcher. Le contrôle local refuse un jeton d’une autre autorité. Le test Rust de capacité QUIC a conservé les liaisons actives et libéré une place après départ. | Vérifier les permissions et le parcours de capacité sur le candidat installé. |

Les relevés du lot 56 établissent 26,18 ms au p95 local et 67,67 ms dans la
vue distante à 60 images/s sur un poste Windows. Les comparaisons du lot 22
mesurent le débit par joueur à 60 Hz sur un candidat de qualification à deux
places. Le lot 63 mesure deux heures avec quatre places et le lot 65 prépare
la vérification du p99 global avec et sans fenêtre d’administration. Les
recettes de repli LLM et de contention d’un modèle local restent à vérifier.

## Lot 68 — Reconnexion entre l’écriture de la récompense et sa confirmation

La recette Rust ouvre deux connexions QUIC sur un module exporté de test.
L’invité remet un jeton et le test attend que le stockage confirme l’écriture
de la campagne. Avant publication de la réponse, il coupe sa connexion.

La recette attend le retour du même personnage sur le même serveur, vérifie
que l’hôte est resté en ligne et retrouve la confirmation, la quête terminée
et une seule médaille. Elle renvoie la requête d’origine puis une nouvelle
demande de remise. Le redémarrage doit retrouver le journal d’actions,
une seule médaille et le jeton consommé. La compilation et l’exécution
attendent la fin de la mesure du lot 63. La recette couvre le protocole Rust
et son stockage sur la boucle locale.

## Lot 69 — Charge d’inférence locale pendant une partie

Ollama est installé sur le poste. Le contrôle n’a trouvé aucun service
d’inférence à l’écoute sur les ports locaux recherchés. Le pilote
`scripts/gate8/drive_local_model.py` interroge une instance isolée sur
127.0.0.1. Il vérifie que le modèle GGUF est présent et conserve son
empreinte, les fenêtres d’inférence, les jetons produits et la mémoire
vidéo déclarée. Chaque demande utilise uniquement un texte fictif.
Le test avec un service HTTP simulé a vérifié l’échauffement, la limite
de sortie, la preuve de placement et le refus d’un modèle absent.
[API de génération](https://docs.ollama.com/api/generate) · [Placement du modèle](https://docs.ollama.com/api/ps)

Pour l’essai, utiliser une instance dédiée avec `OLLAMA_NO_CLOUD=1`,
`OLLAMA_HOST=127.0.0.1:17842` et un dépôt de modèles isolé sous `.build`
sur E:. Le premier modèle prévu est `qwen2.5:0.5b` (398 Mo). Vérifier
l’empreinte installée et le journal de sélection du GPU. Comparer les
mêmes quatre places et le même état du tableau de bord avant et pendant
la génération. Joindre les p99 et les échéances du serveur, la cadence des
deux fenêtres et la période de génération. Réserver le téléchargement et
l’inférence après la mesure du lot 63. Aucun résultat de contention réelle
n’est disponible à ce stade.
[Modèle de test](https://ollama.com/library/qwen2.5%3A0.5b) · [Mode local et emplacement des modèles](https://docs.ollama.com/faq)

## Lot 70 — Rejeu Release avec la trace par pas

Le pilote dans `.build/tmp/gate8-lot70-trace-20261120` reprend la charge
à quatre places du lot 63. Le test d’installation existant assemble le
nouveau runtime Release avec le même module et un lanceur compatible.
Le pilote vérifie les empreintes installées. Il active la trace des pas
sur la seule autorité mesurée, contrôle sa copie après arrêt et rapproche
les pas des relevés du tableau de bord. La reprise du ramassage est
vérifiée à la fin du même parcours.

`lot70-run.ps1` lance quatre courts blocs pour étalonner la collecte.
`-PhaseSeconds 1800` reprend ensuite les quatre blocs de 30 minutes.
Le contrôle initial a confirmé que la recette attend la fin du lot 63 et
le reçu de validation Rust. La syntaxe
des deux pilotes et l’empreinte du pilote graphique réutilisé ont été
vérifiées. La calibration réelle attend le nouveau binaire Release.

## Lot 71 — Mesurer les corrections locales de position

Le rejeu enregistre chaque correction effectivement appliquée au personnage
local. Il conserve la distance, le pas de l’autorité, la dernière entrée
traitée et le temps écoulé dans le scénario. L’admission et la reprise
initialisent la position hors de cette série. La distance correspond au
déplacement appliqué par le client lors du rattrapage.

Le rapport de rejeu calcule le p95, le maximum et le nombre de corrections
par minute pour chaque client. Le test du lecteur couvre une série vide,
un p95 connu, une trace tronquée et un reçu historique. Le comportement de
jeu applique actuellement un rattrapage direct au-delà de 0,75 m. Dès qu’un
tel rattrapage intervient, il dépasse le repère de 0,25 m du profil nominal.
La recette graphique devra mesurer les occurrences sous gigue, pertes et
collision avant de qualifier ce budget.

## Lot 72 — Profils réseau du rejeu coopératif

Le rejeu graphique accepte `-NetworkProfile lan`, `nominal` ou `degraded`.
Ces profils utilisent le relais UDP de boucle locale avec une graine
consignée. Les deux sens ont leurs propres tirages. Le reçu indique les
paquets reçus, relayés et écartés, les erreurs de socket et le p95 du
délai mesuré dans chaque sens. Le rejeu conserve aussi ses preuves de
déplacement, de ramassage concurrent et de reconnexion.

Un écho UDP Windows a vérifié les trois profils. Les p95 par sens valent
3,076 et 3,052 ms en LAN, 34,678 et 34,680 ms en nominal et 73,057 et
73,510 ms en dégradé. Les 24 paquets LAN par sens sont tous passés. Les
séries nominales ont écarté 1 paquet sur 270 et 2 sur 269. Les séries
dégradées ont écarté 5 sur 270 et 7 sur 265. L’écho mesure le relais
sur ce poste. Le rejeu graphique sur le candidat en validation reste
à exécuter, puis la partie réelle sur deux accès Internet.

## Lot 73 — Confirmation d’entrée et RTT du même client

À la confirmation d’un déplacement de rejeu, le client relève la
séquence envoyée, celle reçue de l’autorité, le pas de la zone, le délai
écoulé sur son horloge monotone et l’estimation RTT de sa connexion QUIC.
Le rapport calcule par client les p95 de confirmation et de RTT, puis
évalue le repère du plan, soit le p95 RTT augmenté de deux périodes à
60 Hz et de 15 ms. Le lecteur a été vérifié sur valeurs synthétiques
dans les deux cas de budget, et refuse une séquence non acquittée.

La trace brute du lot 65 conserve maintenant les durées dans l’ordre
du pas de la boucle serveur. Le lecteur retrouve les mêmes rangs du
tableau de bord en les calculant séparément. L’essai synthétique a
vérifié cet ordre et le p99 global. Le pas de zone retourné au client
et le pas de la boucle d’autorité sont deux compteurs distincts. La
durée du traitement associé à une confirmation reste à rapprocher.
La recette graphique et la validation Rust attendent le lot 63.

## Lot 74 — Vérification indépendante des reçus d’endurance

`scripts/gate8/verify_endurance.py` recalcule les statistiques des quatre
blocs depuis `steps.csv` et les compare au résultat du superviseur. Il
contrôle l’ordre des phases, la couverture, les clients graphiques et la
charge des deux places pilotées par script. Le contrôle de `authoring.json`
relit le reçu de ramassage, le personnage et l’inventaire. Il produit une
empreinte et un résumé sans inclure le contenu de la campagne.

Le lecteur a retrouvé les quatre blocs de l’étalonnage de 40 secondes et
l’unique ramassage dans le point de reprise actuel du lot 63. Les essais
ont refusé un inventaire dupliqué et un résultat dont le compteur avait
été modifié. La preuve finale sera relue après arrêt et redémarrage. Ce
contrôle porte sur les p99 par seconde. Le lot 70 conserve la mesure du
p99 calculé sur tous les pas.

## Lot 75 — Relevé de version et de route avant la partie Internet

Le collecteur PowerShell relit l’installation active, le candidat privé,
les empreintes du jeu et du lanceur ainsi que la révision du module. Il
retient aussi la version Windows et l’interface choisie pour la route
IPv4 fournie. Son reçu omet les adresses d’hôte, les chemins de profil et
les invitations.

Sur le poste d’endurance, le test via Windows PowerShell a retrouvé les
empreintes du candidat privé vérifié. Le calcul de route vers une
adresse de documentation a sélectionné l’interface Ethernet physique.
Ce calcul vérifie la sélection locale dans Windows. Les deux reçus
sur les accès réels et la partie QUIC Internet restent à produire.

## Lot 76 — Relevé QUIC de la présence pendant la partie Internet

Le collecteur en lecture seule vérifie le registre du serveur à deux places,
le mode Internet du launcher et l’empreinte du certificat de session. Il
suit la présence de l’hôte, l’arrivée de l’invité, son absence et son retour.
Chaque état requiert deux réponses fraîches. Après le retour, le collecteur
exige encore des relevés RTT des deux places connectées. Les mesures et les
transitions sont horodatées sur l’hôte, avec un résumé sans adresse ni jeton.

Le test sur une socket UDP locale simulant l’autorité a confirmé la séquence,
le refus d’un relevé périmé ou d’un autre PID et le rejet d’un port différent
dans l’invitation. La connexion du deuxième PC et les observations du jeu sur
Internet restent à qualifier.

## Lot 77 — Doublons et désordre dans le banc réseau

`Invoke-CooperativeReplay.ps1 -NetworkProfile reordered` utilise le
profil nominal de la boucle locale. Le relais retarde de 80 ms un
datagramme sur 17 et en duplique un sur 23, par sens. Les pertes du
profil s’appliquent avant ces injections. Le reçu compte les copies
effectivement envoyées et les originaux livrés hors ordre par liaison.
Le rejeu exige ces deux observations dans chaque sens avant de vérifier
la course au ramassage et la reprise du personnage.

Deux clients UDP et un serveur d’écho sur Windows ont transmis 240
datagrammes au relais. Le reçu retrouve dix copies envoyées dans chaque
sens, 49 originaux hors ordre vers l’écho et 69 au retour, sans erreur
d’envoi ni paquet en attente à l’arrêt. Les clients ont reçu chacun des
doublons sur leur propre socket. La recette sur les deux clients du
jeu installé reste à exécuter.

## Lot 78 — Débit montant contraint par client

Le profil `upload-limited` reprend les délais et pertes nominaux et
limite l’envoi de chaque client à 64 kbit/s sur IPv4 et UDP. Le relais
conserve une disponibilité d’envoi par liaison. Il borne à 250 ms la
somme de l’attente en file et de la durée de transmission, puis écarte
le datagramme qui dépasserait cette borne. Le reçu sépare ces rejets
des pertes aléatoires. Le rejeu demande aussi un paquet effectivement
mis en file pour confirmer l’exercice de la contrainte.

Avec deux clients UDP envoyant chacun 90 datagrammes de 512 octets sur
Windows, l’écho mesure 64,02 et 63,96 kbit/s sur la durée écoulée entre
premier et dernier datagrammes reçus de chaque client. Le relais
enregistre 40 transmissions vers l’écho, 139 rejets dus à la limite
de file et une perte aléatoire. L’attente de file p95 vaut 181,87 ms
pour les datagrammes admis. Dans le sens retour, les 40 réponses sont
passées, avec un délai p95 de 34,21 ms. Le rejeu du jeu installé sous
cette contrainte reste à exécuter.

Le rejeu par événements exige un binaire avec la fonctionnalité
`qualification`. Le candidat distribué refuse ce mode par construction.
La mesure du candidat distribué doit brancher le même relais sur les
deux fenêtres lancées avec le contrat normal, puis utiliser le clavier
pour exercer déplacement, ramassage et reconnexion.

## Lot 79 — Mesure de l’impact d’une inférence locale

`scripts/gate8/compare_model_contention.py` rapproche les timestamps du
pilote Ollama et les durées brutes des pas de l’autorité. Il compare
le même nombre de fenêtres complètes dans les blocs 2 et 3, avec
le tableau de bord fermé. Le bloc de référence précède l’échauffement
du modèle et le bloc chargé ne retient que la période des inférences.
Le rapport calcule les p95 et p99 des pas, les échéances manquées
et la fraction de temps couverte par les requêtes HTTP locales.

Un jeu synthétique de 600 pas par période vérifie un écart de p99
de 50 %, une occupation HTTP de 98 % et le franchissement du budget
d’échéances pendant la période chargée. Le lecteur refuse un journal
d’inférence tronqué et un bloc de référence qui chevauche l’échauffement.
La génération sur un modèle local et les mesures en jeu restent à exécuter.

`lot70-run.ps1` accepte le modèle et le port d’une instance Ollama
locale déjà prête. La même installation, les mêmes quatre places et
les mêmes processus traversent les deux blocs. Le bloc 3 démarre le
pilote de génération. Le relevé `model-contention.json` joint le p99
de l’autorité et la cadence de soumission de chaque fenêtre, calculée
sur les deux intervalles comparés. Il conserve les horodatages utilisés
et les empreintes des traces. Les timestamps synthétiques confirment
le calcul pour deux cadences différentes. Le test du chemin de
lancement a vérifié le port, le modèle et la durée transmis au pilote.

## Lot 80 — Admission de Tidewater sur deux PC du même réseau

Le 25 novembre, le kit privé ouvrait la scène de l’invité avec
`Coopération · 0/4` et `Connexion…`. Le PC hôte répondait au ping et le
processus du serveur détenait le port UDP annoncé par l’invitation. La
poignée de main QUIC expirait depuis le deuxième PC. Après ajout par le
propriétaire d’une règle entrante UDP limitée au port de l’essai, au
processus serveur et au sous-réseau du profil privé, la poignée de
main a abouti. Le même kit a alors rejoint la partie depuis son
lanceur et affiché `1/4 · Partie rejointe`. Un appui sur R a fait
repasser l’invité par la reconnexion jusqu’à son retour à la même place.

Le client coopératif chargeait la carte et acceptait les commandes
locales pendant l’attente. Le correctif suspend les déplacements et
les interactions jusqu’à la réception d’un état qui confirme la place
du joueur. Une perte de connexion suspend à nouveau les commandes.
Le lanceur distingue le bouton solo et demande de consulter l’état
réseau dans le jeu. Le test JavaScript du lanceur passe.

Cette recette LAN vérifie l’admission et la reconnexion de l’invité.
Le propriétaire a ensuite confirmé que la partie fonctionnait et que
les autres joueurs voyaient le modèle 3D de son personnage. Dans sa
propre vue, le contrôleur montrait encore sa capsule bleue. Le client
fait désormais afficher à la place le modèle animé de sa propre
place, en reprenant la vitesse effective du contrôleur pour la
locomotion. La mesure des délais de déplacement à l’écran et la
recette sur deux accès Internet restent à effectuer.

## Lot 81 — Adresse d’invitation courte et code choisi par l’hôte

L’hôte choisit le code de la partie dans Multijoueur. Le lanceur laisse
saisir des mots, chiffres, caractères accentués, signes et espaces.
Un code vide reste possible. Le lanceur produit une adresse distincte
par place. L’invité saisit l’adresse et le code séparément. Les
invitations historiques restent lisibles par le nouveau lanceur.

L’adresse compacte porte la place, l’empreinte du certificat de session
et une clé de place aléatoire masquée par le code. Sur le réseau, le
client vérifie l’empreinte TLS avant d’envoyer la clé au serveur. Le
renouvellement ou la déconnexion d’une place remplace sa clé et son
adresse. Le code choisi pour la partie reste utilisable avec la
nouvelle adresse. La compatibilité du jeu et l’état des places restent
vérifiés par le serveur.

Le kit Windows 1.0.3 a été assemblé et installé dans un profil d’essai.
Les 32 tests Rust du lanceur et le scénario JavaScript passent. Deux
clients graphiques installés ont été admis par le même serveur via
l’adresse IPv4 du réseau local. Les essais séparés avec une clé de
place erronée et une empreinte de serveur incorrecte n’ont reçu aucune
admission. Le chevalier et le mage étaient visibles dans les deux vues,
y compris le personnage contrôlé par chaque client. Le reçu
`tidewater-code-libre-20261125.json` associe le test aux empreintes du
runtime et du module. Cet essai utilise deux clients sur un seul PC
et ne mesure ni la latence à l’écran ni un trajet Internet.
