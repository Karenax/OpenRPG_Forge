# Gate 8 — Héberger et jouer en coopération

**Gate 8 close sur dérogation de Fred le 29 décembre 2026.** Sur 48 actions, 44 sont vérifiées et quatre sont reportées. Fred testera la coopération avec ses amis quand le jeu sera prêt. La qualification Internet reste à établir. Voir le [suivi des réserves](../evidence/gate8/GATE8_PROGRESS_20261118.md).

Plan et ouverture du 18 novembre 2026. Le propriétaire demande un serveur Rust avec une interface graphique, des options de partie, le suivi des ressources et la possibilité de relier ultérieurement certaines fonctions en jeu à un LLM. La première qualification proposée vise un RPG coopératif de deux à quatre joueurs. Huit joueurs constituent un essai de capacité. Les cadences, budgets, bibliothèques et noms de binaires ci-dessous sont des propositions à éprouver. [Suivi de qualification](../evidence/gate8/GATE8_PROGRESS_20261118.md).

## Partie de référence

Un auteur exporte depuis le Studio un jeu multijoueur avec son launcher et son serveur. Sur un PC ordinaire, l’hôte choisit « Héberger », sélectionne une campagne et ouvre la partie. Il peut y jouer lui-même ou laisser le serveur fonctionner pour son groupe. Sur une autre machine, le même serveur démarre depuis son exécutable graphique, sans Studio ni client de jeu ouvert.

Deux joueurs rejoignent le jeu installé, se voient marcher, combattent un adversaire, se disputent un objet unique et terminent une quête ensemble. Un joueur entre dans une autre zone pendant que l’autre reste sur place. Il perd sa connexion, revient avec son personnage, puis tous deux reprennent la campagne après un redémarrage du serveur. C’est le premier parcours de bout en bout à conserver jusqu’à la clôture.

## Architecture et intégration dans Forge

| Composant | Responsabilité | Point de départ dans le checkout |
| --- | --- | --- |
| Studio et livraison | Activer le multijoueur par projet, déclarer modules, règles et limites, produire les paquets client et hôte avec versions, empreintes et notices. Réutiliser les contenus installés communs. | [Export natif](../../apps/forge_studio/src/native_game_export.rs), [manifeste de livraison](../../tools/forge_delivery/src/manifest.rs) |
| Launcher du jeu | Héberger, rejoindre par adresse ou invitation, sélectionner le personnage autorisé, expliquer un refus et proposer la reconnexion. Suivre le chemin réellement livré du launcher exporté. | [Installation du jeu](../../tools/forge_delivery/src/install.rs) |
| Serveur dédié Rust | Une instance possède une campagne. Elle charge zones, collisions, navigation, personnages et règles nécessaires. Elle arbitre les intentions de tous les joueurs, y compris celui de l’hôte. Charger les données de simulation sans initialiser rendu 3D, audio ou caméra du jeu. | [Moteur](../../crates/forge_engine), [simulation](../../crates/forge_gameplay/src/simulation.rs), [monde](../../crates/forge_world) |
| Interface de l’hôte | Administrer la même instance depuis le launcher ou l’entrée dédiée du jeu. Proposition Windows : un exécutable serveur dont l’ouverture normale présente le tableau de bord. Réutiliser Tauri/Leptos et les contrôles Forge si le prototype satisfait le budget. | [Découpage produit](../../PROJECT_CONTEXT.md), [Studio natif](../../apps/forge_studio) |
| Client Rust | Collecter les entrées, prédire le mouvement local, présenter les acteurs distants, afficher les confirmations et refus. Partager les règles et le contrôleur de déplacement avec le serveur. | [Runtime du jeu exporté](../../apps/forge_runtime/src/bin/forge-module.rs) |
| État persistant | Un seul écrivain par campagne. Étendre les sauvegardes et registres d’effets existants avec identité des joueurs, révision et reçus d’actions. | [Sauvegardes](../../crates/forge_gameplay/src/save.rs), [stockage natif](../../crates/forge_gameplay/src/native_storage.rs), [registre des conteneurs](../../crates/forge_gameplay/src/container_ledger.rs) |

**Boucle serveur.** Réception réseau → décodage borné → file d’intentions par joueur → validation au pas fixe → règles, physique et événements → état pertinent pour chaque client. Séparer les tâches d’E/S de la simulation. Un propriétaire applique les mutations dans un ordre défini. Limiter le travail par client et par pas, compter les échéances manquées et borner le rattrapage. La GUI lit des instantanés de métriques et envoie des commandes d’administration avec résultat. Sauvegardes, LLM et rafraîchissement de fenêtre ont leurs files et délais propres.

**Identités et compatibilité.** Versionner le protocole, le jeu, le schéma de sauvegarde et les capacités. À l’admission, vérifier identité de session, empreintes des règles, du module et des données qui affectent la simulation. Prévoir un délai de chargement et un état « prêt ». Attribuer des IDs stables de campagne, joueur, personnage et objet. Associer les IDs réseau temporaires à une génération pour ignorer les messages d’une ancienne apparition. La sauvegarde conserve les IDs métier.

## Choix techniques et pratiques réseau

| Décision à éprouver | Application à Forge | Compromis à mesurer |
| --- | --- | --- |
| Bibliothèque de réplication | Première candidate, Lightyear dans une version compatible avec Bevy 0.19.1. La 0.28.0 documente la prise en charge de Bevy 0.19 et les deltas. Prototyper son intégration au contrôleur Rapier de Forge, notamment collisions sur marches et corrections après contact. | Le support annoncé d’Avian ne qualifie pas Rapier. Vérifier arbre Cargo, fonctionnalités activées, poids du serveur, licence, mises à jour et compatibilité avec le correctif Rapier du dépôt. [Version upstream](https://github.com/cBournhonesque/lightyear/releases/tag/0.28.0) · [Dépendances Forge](../../Cargo.toml) |
| Transport | Comparer une configuration complète de Lightyear à un témoin minimal Quinn sur QUIC avec datagrammes et flux fiables. Quinn fournit le transport. L’estimation doit inclure la réplication, l’historique de prédiction et la maintenance applicative qu’il reste à fournir. | Rejouer la même scène, les mêmes entrées et pertes. Comparer latence, débit sur le fil, CPU et intégration. Consigner transport exact, versions et options retenues dans un ADR avant généralisation. [Quinn](https://docs.rs/quinn/latest/quinn/struct.Connection.html) · [RFC 9221](https://www.rfc-editor.org/rfc/rfc9221) |
| Prédiction locale | Numéroter les entrées. Le client simule immédiatement son mouvement. Le serveur retourne l’état et le numéro de la dernière entrée traitée. Le client repart de cet état et rejoue ses entrées restantes. Lisser la présentation des petites corrections, appliquer immédiatement téléportations et changements de zone. | Mesurer délai de réponse visuelle, distance et fréquence des corrections sur sol, pente et collision mobile. Limiter l’historique et prévoir la resynchronisation intégrale. [Gabriel Gambetta, prédiction et réconciliation](https://www.gabrielgambetta.com/client-side-prediction-server-reconciliation.html) |
| Acteurs distants | Interpoler entre instantanés horodatés. Adapter progressivement le tampon à la gigue. Borner l’extrapolation lors d’un trou puis reprendre sur l’état serveur. | Un tampon plus long absorbe les pertes mais vieillit l’image distante. Mesurer cet âge et les ruptures visibles côte à côte. [Glenn Fiedler, interpolation d’instantanés](https://gafferongames.com/post/snapshot_interpolation/) |
| Combat | Déclencher immédiatement animation et son de départ. Le serveur confirme portée, impact, coût, temps de recharge et dégâts. Pour un tir instantané seulement si le jeu le requiert, comparer la vérification courante à une consultation bornée des positions passées. Simuler les projectiles et durées d’effet selon le temps du serveur. | Une fenêtre historique généreuse favorise le tireur après une mise à couvert. Tester les deux points de vue et fixer la fenêtre par type d’action. [Gabriel Gambetta, compensation de latence](https://www.gabrielgambetta.com/lag-compensation.html) |
| Accès Internet | Qualifier d’abord l’adresse directe d’un serveur joignable. Pour un hôte résidentiel, comparer connexion directe négociée et relais configuré si le NAT empêche la connexion. Séparer invitation, découverte et transfert de jeu. | Mesurer taux de connexion, temps d’entrée, surcroît de RTT, débit et coût du relais. Identifier qui exploite le service avant de proposer une invitation universelle. [Valve, architecture NAT et relais](https://github.com/ValveSoftware/GameNetworkingSockets/blob/master/README_P2P.md) |

### Contrats sur le fil

| Trafic | Livraison et ordre proposés | Comportement en cas de perte |
| --- | --- | --- |
| Entrées continues, orientation | Datagrammes séquencés avec quelques entrées récentes redondantes, cadence plafonnée | Dédupliquer les séquences, borner les entrées futures et expirées, neutraliser le déplacement si les entrées cessent |
| Positions et animations distantes | Instantanés périssables, priorité aux voisins et menaces. Delta par rapport à une base acquittée, état complet pour l’arrivée ou la reprise | Écarter les paquets anciens, renouveler la base manquante. Respecter la taille de datagramme négociée. Fractionner l’état par entité ou priorité |
| Admission, apparition, retrait et changement de zone | Messages fiables avec génération et révision, état initial complet puis deltas. Barrière de chargement par joueur | Le client conserve l’état de chargement et demande la révision manquante. Prévoir l’arrivée d’un mouvement avant l’apparition |
| Butin, échanges, quêtes, consommation, sauvegarde | Commandes fiables identifiées, validation serveur, mutation atomique, reçu durable pour les effets persistants | Une retransmission reçoit le résultat déjà décidé. Un délai dépassé déclenche une lecture du statut |
| Conversations et notifications | Canal fiable distinct, visibilité par groupe et zone, limites de taille et de débit | La conversation ou un téléchargement ne retarde pas les entrées prioritaires |

Limiter la réplication aux cellules pertinentes, au groupe et aux informations effectivement visibles. À distance, réduire cadence et précision suivant une erreur maximale en mètres. Réserver du débit pour les événements essentiels. Quand un client prend du retard, remplacer les états périmés et resynchroniser à partir d’un état complet. Mesurer la congestion partagée même avec plusieurs flux. Acquérir les gros contenus depuis le parcours d’installation avant l’entrée en partie.

## Interface graphique de l’hôte

| Vue | Tâches et informations indispensables | Essai d’acceptation |
| --- | --- | --- |
| Héberger | Choisir jeu installé et campagne, créer ou reprendre, régler nom, places, accès privé, interface réseau et port. Afficher les réglages applicables immédiatement et ceux qui attendent un redémarrage. | Depuis le paquet installé, créer une partie, inviter un second PC, corriger un port occupé et reprendre une sauvegarde existante |
| Partie en cours | État démarrage/prêt/sauvegarde/arrêt, temps de fonctionnement, zone(s), places, dernière sauvegarde réussie. Copier l’adresse ou l’invitation disponible. Sauvegarder, fermer les admissions, arrêter proprement | Fermer puis rouvrir la fenêtre tout en jouant. L’action explicite « Arrêter le serveur » annonce la fin, enregistre la campagne et rend un résultat vérifiable |
| Joueurs | Nom, personnage, zone, statut et RTT. Révoquer une invitation, déconnecter un joueur, expliquer un refus d’accès | Révoquer une invitation expirée ou active et vérifier l’effet au prochain accès. Les commandes sensibles exigent le rôle d’hôte |
| Ressources | CPU du processus, mémoire résidente, espace libre du volume de campagne, débit entrant/sortant, durée du pas p95/p99, échéances manquées, perte et RTT. Graphiques courts avec unités et valeurs accessibles au clavier | Comparer aux compteurs OS et aux mesures internes. Suspendre le rafraîchissement de la fenêtre et vérifier la continuité de la simulation |
| Diagnostics | Dernière erreur exploitable, date, action de reprise, export borné expurgé des secrets. Distinguer disque plein, sauvegarde échouée, version incompatible et accès Internet impossible | Vérifier navigation clavier, focus, lecture sans couleur, lisibilité en petite fenêtre, fermeture en cours d’écriture et nouvelle tentative |

Démarrer avec une lecture des métriques à 1 Hz, sur une file bornée où la dernière observation remplace la précédente. En cas d’indisponibilité afficher « mesure indisponible ». Restaurer les options de l’hôte indépendamment de l’état sauvegardé du monde. Les réglages propres au jeu définissent ce que l’hôte peut modifier. L’administration se fait localement par défaut, avec contrôle des droits distinct de l’admission des joueurs.

## Budgets et protocole de mesure

Propositions initiales pour quatre joueurs, jeu exporté, scène et machines de référence identifiées. Comparer 30 et 60 pas de simulation/s avec 15, 20 ou 30 envois d’état/s. À 60 Hz la période vaut 16,67 ms. Un pas plus fréquent réduit l’attente de traitement mais consomme du temps CPU. Choisir la combinaison la plus réactive qui garde une marge en combat dense et pendant une sauvegarde. Figer profil, seuils et configuration avant la qualification finale.

| Mesure | Objectif initial | Instrumentation |
| --- | --- | --- |
| Entrée → première image locale du mouvement | p95 ≤ 33 ms à 60 images/s sur le client de référence | Horloge monotone du client, capture d’entrée et présentation de l’image. Documenter l’étape observable et valider un échantillon par capture à haute cadence si l’on annonce un délai écran physique |
| Entrée → confirmation reçue | p95 ≤ RTT p95 de la fenêtre + 2 périodes de simulation + 15 ms, réseau nominal | Même horloge client à l’envoi et au reçu, ID d’action et durée serveur associés. Publier aussi le délai jusqu’à l’affichage chez le second joueur |
| Simulation | p99 du travail d’un pas ≤ 75 % de la période retenue, moins de 0,1 % d’échéances manquées en régime nominal | Temps CPU et durée murale par phase, temps de file, pire rafale de dépassements. Séparer réception, simulation, physique et réplication |
| Mouvement distant | Au profil nominal, âge p95 proposé ≤ 150 ms, correction locale p95 ≤ 0,25 m hors téléportation | Synchronisation des horloges avec incertitude publiée, courbes d’âge, distance et nombre de corrections par minute, revue visuelle à deux joueurs |
| Bande passante | Point de départ par client, descendant ≤ 256 kbit/s et montant ≤ 64 kbit/s en moyenne pendant le parcours nominal | Octets sur le fil incluant en-têtes et retransmissions. Publier pointes sur une seconde et coût par joueur, séparer entrée en jeu et régime stable |
| Ressources et sauvegarde | Fenêtre ouverte, surcoût p99 du pas ≤ 5 % par rapport à la même instance fenêtre fermée. Zéro effet durable acquitté perdu ou dupliqué | Mesurer CPU, RSS, disque, débit, durée de sauvegarde et files. Comptabiliser les actions par ID après redémarrage. Comparer deux heures de charge stable après échauffement |

1. Épingler révision et entrées locales, binaires Release, empreintes du module, matériel, pilotes, versions, options, population, route et graines. Mesurer jeu solo, serveur seul, puis serveur et client sur le PC hôte. Mesurer aussi le joueur distant sur une machine indépendante.
2. Préparer trois profils émulés reproductibles. LAN de référence à 5 ms RTT et pertes nulles. Internet nominal à 60 ms RTT, variation du délai de ±5 ms par sens, pertes indépendantes de 0,5 % par sens. Réseau dégradé à 120 ms RTT, ±15 ms, pertes de 2 %, puis séries dédiées avec coupures, paquets doublés, désordre et débit montant contraint. Documenter distribution, sens et RTT réellement observé.
3. Comparer les candidats avec les mêmes séquences, puis faire jouer deux humains. Échauffement proposé de deux minutes, cinq répétitions de dix minutes par configuration finaliste, en alternant l’ordre. Publier p50/p95/p99, maxima, nombre d’échantillons et dispersion entre essais. Pour une action rare, donner les valeurs individuelles et augmenter le nombre d’actions avant de conclure sur un percentile.
4. Monter de deux à quatre puis huit joueurs, concentrés dans une cellule et dispersés entre zones. Ajouter PNJ actifs, sorts, ramassages et arrivées simultanées. Distinguer clients simulés et clients graphiques. Déterminer le premier goulot et la population effectivement supportée. En réseau dégradé, exiger convergence, refus compréhensibles et intégrité même si le budget nominal est dépassé.
5. Refaire le parcours sur deux accès Internet indépendants, mesurer leur RTT naturel, identifier trajet direct ou relayé. Faire noter aux deux joueurs retard ressenti, animation qui saute, correction près d’un obstacle et lisibilité d’une action en attente. Conserver les événements corrélés aux observations et la portée exacte du verdict.

Pour le trajet IPv4 direct de N02, l’hôte choisit **Sur Internet** dans
le launcher du jeu installé. Il saisit l’IPv4 locale de son PC,
l’IPv4 publique du routeur et le port UDP. Le routeur doit rediriger
ce port vers la même adresse locale et le même port. Le launcher
construit l’invitation avec l’adresse publique et le certificat de
la partie. Le client hôte rejoint par l’adresse locale. Depuis
l’autre accès Internet, l’invité utilise le code complet dans le
launcher du même candidat. Le rapport conserve les versions, la route
et les mesures de jeu. Les codes d’invitation sont des accès privés.

Sur chaque poste, `scripts/gate8/Read-InternetQualificationContext.ps1`
relève l’installation active et recalcule les empreintes du serveur et
du lanceur à partir du manifeste. Il prend le dossier d’installation
qui contient `Jouer.exe`, le `candidate.json` livré à côté de
`Installer.exe`, le rôle `host` ou `guest` et un identifiant d’essai
commun. L’option `-RemoteEndpoint` côté invité sélectionne la route IPv4
actuelle vers le point de connexion dans Windows. Le reçu conserve le
nom et le type de l’interface. La séparation des accès se confirme par
le montage physique et par la partie QUIC observée sur ce trajet.

Sur l’hôte, lancer `scripts/gate8/observe_internet_match.py` avec le
registre `authority/authoring.json` de la campagne Internet et le même
`--trial`. Commencer avec l’hôte en jeu avant l’arrivée de l’invité.
Le relevé confirme deux lectures successives de chaque état, de l’hôte
seul au retour de l’invité. Il mesure aussi le p95 du plus grand RTT QUIC
des deux connexions. Associer ce relevé aux deux postes, au trajet et aux
observations du mouvement et des interactions pour le verdict N02.

Pour comparer les horloges avant et après la partie, le port UDP du jeu
peut servir au [calibrage ponctuel](../../scripts/gate8/measure_clock_offset.py)
pendant que le serveur de jeu est arrêté. L’hôte utilise `serve` avec son
IPv4 locale. L’autre poste utilise `measure` avec l’IPv4 publique de l’hôte.
Les deux transmettent `--port` et `--address` et saisissent la même clé
éphémère de 32 octets à l’invite. Le reçu de `measure` garde les quatre
horodatages et l’intervalle source moins observateur. Pour la direction
inverse, changer les signes et inverser les bornes. Joindre les deux reçus
d’étalonnage au rapport et tenir compte de la dérive pendant la partie.
Utiliser une autre mesure de synchronisation si un ajustement d’horloge
pendant la partie empêche d’établir l’incertitude. Le RTT du jeu reste
mesuré indépendamment sur la connexion QUIC.

## Ordre de réalisation et sorties attendues

| Lot | Travail et dépendances | Condition pour poursuivre |
| --- | --- | --- |
| 0. Référence solo | Rejouer sur le kit retenu déplacement, combat, quête, changement de zone, sauvegarde et reprise. Cartographier les systèmes utilisant caméra, horloge de rendu ou ressources globales. Identifier les données réellement nécessaires au serveur. | Parcours solo stable et mesuré, composants à découpler identifiés, périmètre Windows/Linux et capacités de test consignés |
| 1. Serveur jouable minimal | Sur le moteur commun, démarrer une campagne et une fenêtre d’hôte minimale. Brancher deux clients du jeu exporté en processus distincts. Instrumenter dès la première entrée. Comparer les piles réseau sur le même déplacement avec collision et une interaction. | Les deux joueurs se voient, interagissent avec le même objet et peuvent quitter. Décision de transport et de réplication motivée par des mesures et un coût d’entretien |
| 2. Session et présence | Gérer admission, identité de joueur, sélection de personnage, compatibilité, limite de places, départ, retour et arrivée en cours de partie. Un jeton de reprise est lié à la session et au joueur, révocable et périssable. | Un personnage par joueur autorisé, aucune présence fantôme après reconnexion, refus compréhensible depuis le launcher |
| 3. Déplacement et réplication | Appliquer prédiction locale, réconciliation et interpolation. Tester portes, angles, pentes, collisions et joueurs quittant la visibilité. Mesurer à 30/60 Hz. | Les budgets de mouvement sont tenus sur le profil retenu, l’état converge après perte et la physique solo reste conforme |
| 4. Combat et groupe | Répliquer santé, ressources, cible, effets, menace des PNJ, mort et reprise selon les règles du module. Distinguer action lancée, touchée, refusée ou interrompue. Définir partage d’expérience et droits du groupe via les règles communes. | Les deux clients observent les mêmes conséquences. Un coup simultané, un sort interrompu et une reconnexion pendant le combat ont un résultat unique |
| 5. Inventaire et progression | Rendre transactionnels butin concurrent, échange, consommation, choix de dialogue, progression de quête et attribution de récompense. Définir par quête la progression personnelle ou commune et le cas d’un nouvel arrivant. | N04–N06 passent. Les journaux de quête des deux joueurs et les propriétaires d’objets correspondent aux règles après reprise |
| 6. Zones et persistance | Charger les zones occupées selon les règles du monde. Préparer la destination, engager le transfert une fois, acquitter l’arrivée et conserver une position de reprise valide. Écrire des instantanés cohérents avec journal durable pour les effets déjà confirmés. Prévoir migration de schéma et récupération de la dernière version valide. | Tester groupe séparé, arrêt pendant transfert, double ouverture de campagne, panne disque et redémarrage après confirmation. Rejouer une sauvegarde antérieure prise en charge sur copie isolée |
| 7. Hébergement et export | Finaliser fenêtre d’hôte, contrôles et ressources. Intégrer les réglages auteur, installation autonome, mise à jour, restauration de version compatible et conservation des campagnes. Tester l’hôte qui joue et le serveur sur PC distinct. | Depuis les paquets installés, un hôte configure et reprend une partie au clavier, deux joueurs la rejoignent et le départ du joueur local laisse jouer le groupe |
| 8. Internet et qualité de service | Authentifier le serveur, protéger le transport, borner taille, débit, files et coût de validation par session. Vérifier autorisations de chaque commande, révocation et gestion des secrets. Traiter IPv4/IPv6 selon support annoncé, pare-feu, adresse inaccessible, reprise et relais si proposé. | N02, N03, N09 et N11 documentés, résultats sur réseaux distincts, chemins réellement supportés identifiés. L’administration reste réservée à l’hôte |
| 9. Extension LLM | Définir et tester le contrat asynchrone décrit ci-dessous avec un fournisseur simulé lent, indisponible ou incohérent. | Même combat, mêmes règles et sauvegarde cohérente dans les trois cas. Aucun appel fournisseur dans le chemin critique |
| 10. Qualification finale | Rejouer les onze situations P11, le parcours humain complet, les budgets et l’endurance. Vérifier la distribution sur les plateformes revendiquées, notamment pilote graphique absent côté simulation et prérequis de la GUI. | Matrice critère/preuve/candidat/plateforme, limites et décision du propriétaire. Les essais Linux ou de machine propre reportés en Gate 7 conservent leur portée datée |

## Préparer les fonctions en jeu d’un LLM

Premier usage envisagé pour plus tard : un PNJ reformule un indice déjà autorisé par l’état de quête. L’action de parler reste disponible avec un texte local écrit par l’auteur. Le module déclare les capacités permises et les données narratives utilisables. L’hôte active le fournisseur de son choix et peut le couper en cours de partie.

Le serveur compose une requête minimale avec identifiant, joueur, PNJ, révision du contexte, langue, capacité demandée et échéance. Un travailleur Rust prend la requête sur une file de taille bornée, applique limite de concurrence, délai maximal et annulation. Réutiliser ce qui est portable du [fournisseur natif de l’assistant](../../apps/forge_studio/src/assistant_provider_native.rs) après revue des dépendances et permissions. Le service de jeu ne requiert pas le Studio.

Au retour, vérifier schéma, taille, capacité et révision. Une réponse tardive pour un PNJ disparu, un joueur parti ou une quête déjà terminée expire. Toute conséquence persistante passe par une commande métier validée et dédupliquée. Enregistrer dans la campagne le résultat accepté nécessaire à la reprise. Protéger les clés dans la configuration de l’hôte et limiter les données transmises au fournisseur. Tester aussi le cas d’un modèle local qui concurrence le jeu pour le CPU ou le GPU. La Gate 8 qualifie le contrat, le repli et l’isolation temporelle. Les fonctions narratives réelles feront l’objet de leur propre qualification.

Le contrat Rust de reformulation admet un travail en exécution, quatre en attente
et une requête par joueur. L’autorité borne l’attente à 750 ms. L’adaptateur du
fournisseur utilise cette échéance et le signal d’annulation pour interrompre ses
E/S. L’autorité ne fait qu’offrir et relever des messages sans attendre. Le
travailleur vérifie l’identifiant, la capacité et le texte de la réponse. Avant
tout affichage, l’autorité revalide la génération de présence et la révision du
contexte, y compris la validité du dialogue. Le résultat est un texte de
présentation temporaire. La reprise recharge le dialogue d’auteur et l’état
métier depuis la campagne. L’export, l’activation chez l’hôte et le choix d’un
fournisseur seront à qualifier avec la première fonction narrative réelle.

## Matrice de clôture

| Critère de la roadmap | Preuve minimale dans le jeu exporté |
| --- | --- |
| Simulation serveur et transport | État autoritaire comparé sur deux clients, horodatage des échanges, choix de pile justifié, campagne jouable sans fenêtre de jeu sur l’hôte |
| Admission et présence | N01, N07, N09 et N11. Identités, versions, entrées et sorties correctes, reconnexion au bon personnage |
| Mouvement | N01, N03 et N05. Traces de prédiction/correction, mesures par profil, observation humaine des deux côtés |
| Combat | N03, N05 et N06. Résultats identiques, coûts et récompenses uniques, interruption et reprise |
| Inventaire et quêtes | N04 et N06. Course entre deux prises, récompense interrompue, rejeu du même ID et conservation après redémarrage |
| Changements de zone | N08. Groupe réparti sur deux zones, chargement interrompu, reprise dans une seule zone avec son état |
| Sauvegarde de campagne et reconnexion | N06, N07 et N10. Redémarrage propre et interruption pendant écriture, dernière confirmation durable retrouvée |
| Sécurité WAN | N02, N09 et N11. Serveur authentifié, permissions et limites observées, accès révoqué refusé, erreurs visibles dans le launcher |
| Plusieurs processus et réseaux distincts | N01–N03. Hôte et deux clients séparés, puis deux accès Internet réels avec métriques, route et versions identifiées |
| Serveur graphique, ressources, export et extension LLM | Parcours d’hôte sur machine installée, métriques confrontées aux mesures système, comparaison fenêtre ouverte/fermée, faux fournisseur lent ou indisponible |

Conserver la [matrice P11 originale](preparation-parallele-20260926/GATES6_8_CONTRATS_ET_PREUVES.md) et le [verdict Gate 7](../evidence/gate7/GATE7_CLOSURE_20261118.md). Pour chaque essai, relier attendu, observé, version, configuration et preuve. À l’ouverture, estimer l’espace nécessaire et réutiliser kits et assets immuables. Regrouper les mesures utiles en une campagne dans le catalogue central, traiter les traces temporaires et documenter le volume résiduel à la clôture selon les règles du workspace.
