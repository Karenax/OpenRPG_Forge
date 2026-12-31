# Gate 8 bis · Plan des 34 interfaces de jeu

[Retour au registre](ACTIONS_FORGE.md#interfaces-tidewater) · [Planches et consignes graphiques](../design/tidewater/README.md) · [Gate 9 · exécution en pause](GATE9_TIDEWATER_PREPARATION.md)

<a id="cloture-g8b"></a>
**Close avec réserves par Fred le 30 décembre 2026.** Ouverte le 28 décembre. La décision G8B-D clôt le chantier des 34 interfaces par dérogation. Les états des lignes et les contrôles ci-dessous décrivent les preuves disponibles à la clôture.

| Réserve conservée | Portée de la décision |
|---|---|
| G8B-A · Parcours | Les 34 écrans sont accessibles. Les parcours complets et les refus en situation réelle ne sont pas tous établis, notamment avec un inventaire rempli et une quête active. |
| G8B-B · Second jeu | Retouches sauvegardées et exportées dans Tidewater. Annulation, réapplication et rendu sur l’Observatoire en mémoire. L’édition dans le Studio, le second export et la reprise de chaque capacité restent à établir en Gate 9. |
| G8B-C · Interaction et coopération | Couverture partielle du clavier, de la souris, du focus et des trois résolutions. Les conflits sur la dernière unité et la reconnexion en cours d’échange restent à vérifier ensemble. |

La Gate 9 est ouverte par décision distincte du même jour. Son développement est en pause. Les 154 actions restent closes. Aucun feu vert de diffusion publique. Voir le [bilan par critère](#criteres-g8b) et les [critères de sortie](MIGRATION_ROADMAP.md#gate-8-bis).
Les 154 actions sont closes. Les 34 points ci-dessous ont leur propre suivi. Chaque numéro renvoie à une maquette. Les colonnes décrivent le travail cible. Réutiliser les fonctions citées, établir ce qui manque sur le trajet complet et ne développer que cet écart. Une image ne prouve ni l’existence d’une règle ni son activation dans une partie.

**Complément du 31 décembre.** Le [bilan N41](REMPLACEMENT_STUDIO.md#n41) distingue les retouches et les exports sur deux jeux, les rendus aux trois résolutions et les contrôles du lanceur installé. Les réserves historiques ci-dessus restent celles de la décision G8B-D.

<a id="avancement-studio"></a>
## Avancement de l’édition des interfaces

### Tidewater privé 1.2.13 · sept chantiers du 30 décembre 2026

**Sept fonctions intégrées, vérification ciblée sur le sac.** Les 39 contrôles du contrat de données passent. Le Studio a ouvert les 34 planches et recensé 2 366 sélections avant les deux ajouts, puis 2 368 après réouverture (2 190 sur les vues initiales et 178 sur les autres pages des réglages). La sélection des éléments reste liée aux propriétés applicables. Les 34 parcours ne sont pas tous qualifiés.

**Essai dans le Studio.** Sur 02, modification de la police du titre, des angles haut gauche et bas droit et du bord haut à 90 %, du survol du premier onglet et du cadrage du personnage. Création du texte « Tidewater », duplication, masquage, réaffichage et suppression de la copie. Import de l’illustration existante `harbour.png`, flottement de 2 px sur 3,5 s, déplacement lié de 9 millièmes de largeur, dissociation et regroupement. Après sauvegarde et réouverture, les valeurs ont été relues et l’illustration sélectionnée directement dans le rendu du moteur. Aperçus fixes inspectés sur 02, 03 et 16. Sur Identité, inspection des positions 1 et 6 de la séquence de 12 images, de trois quarts et de dos.

**Jeu installé.** Export privé coopératif depuis le Studio, installation en révision 10. Vérification des propriétés de la zone installée, ouverture du sac au clavier sur Radeon RX 7800 XT en 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Captures dans `Preuves-et-analyses/actives/gate8-bis-interfaces/Studio-Sac-1213.png` et `Sac-1213.png`. Base modifiée `edbcf32f`. SHA-256 de la zone installée `6a2c89113b134cd237443382420f7944f0a06aba4c2b364d7f3e7c4132d22dbc`.

**À vérifier.** Le sac était vide. Contrôler le chevauchement avec les descriptions longues et les commandes d’objet, le survol dans le jeu et les autres états conditionnels. Le menu du lanceur a été exercé avec un profil simulé aux trois résolutions. Les contrôles ne prouvent pas le parcours de démarrage avec une vraie sauvegarde.

| Chantier | Réglage disponible dans le code | Limite |
|---|---|---|
| Images personnelles | Import PNG, JPEG ou WebP sur un emplacement compatible ou dans un nouvel élément. | Conversion locale en PNG de 512 px maximum sur le grand côté, 256 Kio par image. |
| Typographie | Famille par texte, taille et ombre. | Trois familles intégrées en plus du choix par défaut. |
| Cadres | Intensité distincte pour chacun des quatre angles et des quatre côtés des cadres marins. | Le motif de base reste commun. |
| Éléments libres | Ajouter du texte ou une image, dupliquer, masquer, réafficher et supprimer. | 64 ajouts par écran. Une copie décorative ne duplique jamais une action de jeu. |
| Groupes | Créer, rejoindre, déplacer ensemble et dissocier. | Le déplacement est commun. Taille et style restent individuels. |
| Animation et survol | Respiration, flottement, balancement, amplitude, durée et couleur au survol. | Le survol dépend des zones interactives. |
| Portraits 3D | Orientation, inclinaison, zoom, lumière et rotation automatique sur 02, 03, 16, 17, 19, 20 et 21. | Ces réglages cadrent le personnage existant. Le remplacement de son modèle relève du personnage. |

Le [format des retouches](../ADR/ADR-0099-style-elements-interface.md) conserve les données antérieures. Les limites sont consignées dans la [décision de clôture](#cloture-g8b).

### Tidewater privé 1.2.12 · édition individuelle du 30 décembre 2026

**34 écrans ouverts, 2 366 sélections proposées.** Le Studio a rapproché la liste des éléments et les cibles du plan sur les 34 vues de départ, sans doublon par écran. Le total inclut 2 188 cibles initiales et 178 clés supplémentaires sur les six autres pages de réglages, soit 88 sélections de plus qu’en 1.2.11. Les groupes et emplacements conditionnels comptent dans ce relevé. Les séries suivantes et les éléments supplémentaires mesurés seulement lors du rendu sont hors décompte.

**Huit retouches enregistrées, relues et retrouvées dans le jeu installé.** Sur l’écran 02, « Sac de voyage » à 108 % avec ombre, rose des vents à −12° et 85 % d’opacité, quantité à 105 % du corps initial. Le maximum conserve sa taille et l’avatar reste à 86 %. Sur le commerce, le navire remplace la balance du marchand. Dans Identité, le premier fond de ligne après l’en-tête passe à 94 % d’opacité. Le menu utilise une étoile pour la reprise, une rose à 96 % d’opacité et un libellé de jeu solo à 104 % avec ombre.

**Vérifications.** 38 tests du contrat de données réussis. Dans le rendu du Studio, la sélection directe du titre, du médaillon et du fond de ligne a retrouvé les valeurs précédentes. Les cinq et six commandes du menu ont été observées aux trois résolutions avec un profil simulé dans la page du lanceur. Le jeu privé avec coopération locale est installé en révision 9, sur la base de travail modifiée `edbcf32f`. SHA-256 de la zone exportée `691f60d4107afa2c9980f9e062dbe2efa94b5821ed847a5a94d9bc77e531ce5c`.

**Affichage.** Sac ouvert au clavier dans le module installé sur Radeon RX 7800 XT à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Premier essai intermédiaire écarté à 2 560 × 1 369, puis contrôlé à la taille exacte. Le sac est vide. Captures dans `Preuves-et-analyses/actives/gate8-bis-interfaces/` sous les noms `Studio-Sac-1212.png`, `Studio-Commerce-1212.png`, `Sac-1212.png` et `Menu-Reprise-1212.png` (profil simulé).

**Objectif.** Sur chaque écran, sélectionner un élément dans le plan ou le rendu du moteur, le retoucher, enregistrer puis vérifier dans le jeu exporté. Un changement de présentation doit laisser intacts les coûts, les valeurs, les états et les commandes de jeu.

| Travail | Implémentation | Contrôle restant |
|---|---|---|
| Propriétés communes aux 34 écrans | Rotation, opacité, copie du style sans déplacer la cible. Sélection des éléments supplémentaires mesurés dans le rendu du moteur. | Vérifier le déplacement au sein de groupes tournés, les éléments conditionnels en partie et la copie entre familles. |
| Textes | Taille, ombre et remplacement de libellés fixes. Les chiffres de la partie restent dynamiques. | Vérifier les textes longs, le retour à l’original et l’effet d’un changement de langue. |
| Iconographie | Choix parmi 16 illustrations marines ou 16 symboles du menu sur les emplacements compatibles. | Rejouer le commerce avec des articles et le lancement avec une vraie sauvegarde. |
| Réglages, création et progression | Fonds de lignes et groupes de commandes identifiables séparément. | Contrôler les différentes séries et les pages graphiques. |

À cette étape, les fichiers personnels, la sélection d’une famille de caractères, le découpage des quatre coins d’un cadre, l’ajout de nouveaux composants libres et l’édition des animations restent à traiter. Les valeurs d’opacité vont de 10 à 100 % pour conserver une trace visible des commandes. Voir la [décision de format](../ADR/ADR-0099-style-elements-interface.md).

### Tidewater privé 1.2.11 · 30 décembre 2026

**34 écrans ouverts dans le Studio et 2 278 sélections recensées**, soit 189 de plus que dans la version 1.2.10. Le contrôle a rapproché la liste des éléments et les cibles du plan sur les 34 vues initiales, sans doublon par écran. Elles totalisent 2 103 cibles. Les six autres pages de réglages ajoutent 175 identifiants distincts. Ce décompte inclut les groupes, les emplacements vides et les variantes conditionnelles. Il exclut les séries suivantes et ne valide pas chaque geste d’édition.

**Sept retouches enregistrées, relues et retrouvées dans la zone installée.** Filet du sac à 94 %, quantité à 106 % en or clair, filets du commerce à 96 % chacun, icône de jeu solo à 112 % en doré, libellé ivoire et première valeur de l’identité en turquoise. Le maximum du sac reste à 100 % et l’avatar à 86 %. Export privé avec coopération locale depuis le Studio, installation révision 8 sur la base de travail modifiée `edbcf32f`. SHA-256 de la zone exportée `296b4e170f7d4e021624b434a429a9762fc91dd9e0daebdcdfa17ee9425a5f52`.

**Menu et aperçu.** Sur Radeon RX 7800 XT, les cinq actions du menu et la sixième en cas de reprise ont été comparées à 1080p, 1440p et 4K dans le Studio et sur la page du lanceur avec un profil simulé. La commande Actualiser est distincte. L’icône multijoueur du Studio affiche ses deux silhouettes après correction. Le lanceur installé reste à vérifier avec un profil réel. Le Studio a appelé le moteur sur le sac, le commerce et l’identité. Le rendu fixe interne reste en 1 920 × 1 080 quelle que soit la taille de l’éditeur. Les libellés de personnage et le titre du sac, invisibles au premier contrôle, apparaissent après correction de leur largeur.

**Jeu installé.** Ouverture du sac au clavier sur Radeon RX 7800 XT en 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Titre, balance, quantité et plafond visibles sur les trois captures. Les ornements sont proportionnellement plus petits en 4K. Le sac était vide. Vérifier la lisibilité des descriptions longues et le détail d’un objet équipé. Captures conservées sous `Preuves-et-analyses/actives/gate8-bis-interfaces/` avec les noms `Sac-1211.png`, `Menu-Studio-1211.png`, `Menu-Reprise-1211.png` (profil simulé) et `Identite-1211.png` (données d’exemple).

| Écrans | Ce que l’auteur peut régler séparément | Limite à vérifier |
|---|---|---|
| 15 · Menu principal | Pour chaque action, le bouton déplace l’ensemble. L’icône et le texte ont chacun leur position, leur taille, leur teinte et leur plan. | Le texte vient toujours de la langue du lanceur. Vérifier les intitulés longs et le logo personnalisé. |
| 02 à 06 · Personnage et livres | Balance, quantité, séparateur et capacité du sac, filet, médaillons des jauges, marques de navigation et lignes de détail des objets, des quêtes et des sorts. | La sixième ligne regroupe la suite du texte. Comparer les pages remplies et les changements d’équipement. |
| 09 · Commerce | Chaque colonne dispose de son médaillon, de son enseigne et de son filet. Les cases occupées et libres ont des bordures distinctes. | Les articles du plan sont des exemples. Vérifier un échange réel et les pages suivantes du marchand. |
| 14 et 16 à 23 · Réglages, création et progression | Neuf jauges de préférences, libellés des quatre étapes de création, valeurs des lignes, aide et commandes graphiques. | Vérifier les variantes de personnage et les réglages extrêmes dans une partie. |
| 01, 07, 08, 10 à 13 et 24 à 34 · Autres plans | Espacement des commandes et des titres, dimensions des cadres et styles de la carte, des réponses et des panneaux de choix. | Les corrections du plan de travail ne qualifient pas le rendu du jeu. |

### Tidewater privé 1.2.10 · 29 décembre 2026

**34 écrans ouverts dans le Studio, 33 rendus fixes par le moteur, 4 aperçus animés et 2 états du menu de lancement.** Le Studio a dénombré 1 917 éléments sur les vues initiales. Avec les 172 clés supplémentaires des réglages, on obtient 2 089 sélections hors séries supplémentaires. Le contrôle individuel porte sur les retouches indiquées ci-dessous. Les 34 parcours restent en cours de qualification.

| Écrans | Résultat observé | Limite et prochaine vérification |
|---|---|---|
| 15 · Menu principal | Les positions reprennent les mesures du lanceur. La case **Partie à reprendre** insère ou retire l’action, décale les suivantes et change la mise en avant. Les six puis sept commandes ne se chevauchent pas aux trois résolutions. | Le Studio simule le profil. Comparer les résumés longs, un logo et un titre personnalisé au lanceur installé. |
| 05 et 06 · Grimoire et journal | Le moteur dessine la feuille maillée. Le journal a été lu, relancé, mis en pause et parcouru au curseur dans le Studio. La dernière image revient au repos. | La séquence montre le mouvement sans faire avancer la quête. Vérifier les contenus réels de deux pages consécutives et le sens inverse. |
| 02 et 03 · Inventaire et fiche | Douze angles de rotation du modèle du module. Sur la fiche, le curseur a retrouvé l’image choisie avant le retour à l’édition. | Vérifier les autres modèles et les variantes d’équipement. |
| 03 · Caractéristiques | Huit cibles ajoutées pour les deux jauges. Les valeurs courantes ont été relues à 103 %, avec leurs teintes et deux contours distincts. Les maximums restent à 100 % de leur taille. Les groupes conservent leur décalage de −4 millièmes. | Contrôler la lisibilité à faible vitalité, les valeurs à quatre chiffres et la reprise avec un autre personnage. |

Le rendu animé est calculé à la demande. Les 12 images de 800 × 450 proviennent du moteur, sans lecture de sauvegarde. Les écrans 05 et 02 ont été exercés par le moteur hors fenêtre, les écrans 06 et 03 également dans le Studio. Les captures et séquences sont dans `Preuves-et-analyses/actives/gate8-bis-interfaces/` sous les noms `Menu-1210.png`, `Menu-Reprise-1210.png`, `Studio-Feuilletage-1210.png`, `Journal-1210.webp` et `Personnage-1210.webp`.

**Export et installation privée.** Sur la base `edbcf32f` avec modifications locales, la version 1.2.10 a été créée depuis le Studio et installée. Les jauges de la fiche ont été inspectées dans le jeu sur Radeon RX 7800 XT en 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Voir `Fiche-1210.png`. Empreinte SHA-256 de la zone exportée `c6609c9fee9a5f4f7f56c979b5da4ab70f51ad3839fb157d67bdbdcfe908c631`. Les séquences WebP illustrent le mouvement sur le fond du Studio avant les dernières retouches de teinte des jauges. Ces résultats ne qualifient ni les 34 parcours complets ni un second module.

<a id="criteres-g8b"></a>
### Bilan des critères de sortie

La décision de clôture conserve les écarts aux [critères de la feuille de route](MIGRATION_ROADMAP.md#gate-8-bis). Les 2 368 sélections recensées décrivent la finesse de l’édition. Elles ne donnent pas un pourcentage d’achèvement.

| Critère | Ce qui a été observé | Ce qui reste à établir |
|---|---|---|
| G8B-A · Parcours et refus | Les 34 écrans s’ouvrent. Les contrôles par lot décrivent les actions et refus déjà exercés. | Relier chaque fiche à une preuve du parcours complet et du refus attendu. Pour le Sceau, la liaison entre journal, sac rempli et reprise dans l’export reste à observer. |
| G8B-B · Édition et réutilisation | Les retouches des jauges ont été enregistrées, relues et observées dans le jeu exporté. Les décalages de groupe antérieurs sont conservés. | Pour chaque capacité, vérifier l’annulation, la réapplication et la reprise après export, puis reproduire l’exemple dans un second module indépendant. |
| G8B-C · Affichage et interactions | Les deux états du menu simulé et la fiche installée ont été contrôlés aux trois résolutions. Les commandes de lecture ont été exercées dans le Studio sur les écrans 03 et 06. | Étendre les contrôles au clavier et à la souris, au focus et au cadrage des autres parcours. En session partagée, vérifier droits, conflits et reconnexion. |
| G8B-D · Décision | Bilan accepté avec réserves le 30 décembre 2026. | Décision enregistrée. |

### Bilan ciblé du 30 décembre 2026

**Quête et sauvegarde.** Réutilisation des [contrôles du Sceau](../../crates/forge_gameplay/tests/first_loop.rs) du 29 décembre. Ils couvrent la remise, le refus quand le sac est plein, l’octroi unique et la reprise. La sauvegarde en jeu au pas 594 est une preuve distincte. Ces résultats ne démontrent pas la remise avec récompense dans le paquet 1.2.13. La quête n’a pas été rejouée.

**Second module.** Une seule sonde locale sur la base de travail modifiée `edbcf32f`. Lecture des archives installées de Tidewater et de l’Observatoire d’altitude du [Relais des nuages](../../Preuves-et-analyses/suite/IA-36-38/20261227-rapprochement/RAPPORT.md), zone du second jeu SHA-256 `bc155012f8e55e4fce30aaeaf41484832c71284c5672e6839ec8f275ca98a580`. Transfert en mémoire des réglages de six éléments de l’écran 02, avec le texte « Observatoire ». La [session d’édition commune](../../crates/forge_project/src/zone_authoring/session.rs) a prévisualisé et appliqué la modification, l’annulation et le rétablissement. Après chaque opération, réouverture de l’archive et comparaison de toutes les corrections avec l’état attendu. Une image invalide a ensuite été refusée sans changement des corrections.

Le moteur installé a rendu le document rétabli sur Radeon RX 7800 XT en 1 920 × 1 080. Le Messager conserve ses valeurs propres et ses huit places. Le texte et l’image ont deux cibles distinctes. Aucun modèle de portrait n’a été fourni au rendu. Capture locale `Preuves-et-analyses/actives/gate8-bis-interfaces/Observatoire-1213.png`. Aucun fichier des deux jeux n’a été modifié.

**Coopération.** Les contrôles existants couvrent notamment [l’offre et l’acceptation répétées sans second transfert](../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs) et la [reconnexion de l’invité](../evidence/gate8/GATE8_PROGRESS_20261118.md) séparément. L’interruption pendant un échange et la concurrence sur la dernière unité restent des réserves.

### Contrôles précédents

**29 décembre 2026 · Tidewater privé 1.2.9.** Les 34 planches sont accessibles dans le Studio. Le moteur produit une vue fixe pour 33 d’entre elles. Le menu 15 utilise une composition du lanceur avec les ressources du projet. Le Studio recense 1 909 éléments dans les vues initiales, soit 16 de plus que dans la version 1.2.8. Les six autres pages de réglages ajoutent 172 clés, soit 2 081 éléments au total hors séries supplémentaires. Ce décompte mesure les possibilités de sélection. Les 34 parcours restent en cours de qualification.

| Lot | Plan de travail | Rendu du moteur | Dernier contrôle et suite |
|---|---:|---:|---|
| 1 · Quête du Sceau | 5/5 | 5/5 | Illustration sélectionnée dans le rendu du journal. Les deux filets à 89 % ont été relus après sauvegarde. Journal installé en 1080p et sac en 4K. Rejouer avec une quête et des objets. |
| 2 · Accès au jeu | 4/4 | 3/4 | Les sept vues des réglages sont accessibles. Les 68 cibles des préférences incluent les libellés et valeurs. Rapprocher le menu 15 du lanceur réel, avec et sans partie existante. |
| 3 · Personnage | 9/9 | 9/9 | Portrait de la fiche et deux valeurs décalées de −4 millièmes, relues après réouverture. Fiche installée en 1440p. Les valeurs courantes du bandeau sont éditables séparément. Apparence testée avec et sans modèle. Vérifier la création complète puis la progression après reprise. |
| 4 · Combat et groupe | 8/8 | 8/8 | Aperçus à l’état initial. Vérifier les cibles, coûts, refus et états de groupe en partie. |
| 5 · Objets et métiers | 5/5 | 5/5 | La dernière commande du commerce tient dans le panneau à 1080p après correction. Vérifier avec stock, recette et prix variables. |
| 6 · Échanges et réputation | 3/3 | 3/3 | Les deux états d’échange peuvent se ressembler sans partenaire. Vérifier les rôles et les conflits avec deux joueurs. |

**Retouches de la version 1.2.9.** Pour les écrans 02 et 03, le Studio sépare les libellés, les valeurs courantes, les barres obliques et les maximums de vie et d’endurance. Les anciens groupes restent sélectionnables. Recherche, copie de taille et de teinte entre écrans, retour à la teinte initiale et deux actualisations automatiques vérifiés. Les quatre valeurs courantes ont été relues à 103 % après réouverture, vie en or clair et endurance en turquoise, sans modifier les maximums ni les retouches antérieures.

Le jeu privé installé a affiché le sac en 1080p et en 4K et la fiche en 1440p sur Radeon RX 7800 XT. Voir `Sac-129.png`. Les fenêtres du Studio ont été exercées en 1080p, 1440p et 4K, avec une texture d’aperçu fixe de 1 920 × 1 080. Référence locale `edbcf32f` avec modifications, zone exportée SHA-256 `a075ce8c6bdd447a2e731a1ae7b98c6fd14714b46dc61d5b7fde7d828fa57555`. Ces contrôles ne couvrent pas encore l’annulation de chaque retouche, les parties reprises et le second module.

Pour l’écran 20, le portrait du module importé est disponible dans la vue moteur si le modèle de repli est vérifié. Sur la vue de 1 920 × 1 080, le texte passe de 930 à 1 180 pixels de large en l’absence du modèle. La création utilise des données d’exemple. La rotation interactive et la personnalisation du modèle restent à vérifier en partie. Voir `Studio-Apparence-129.png` et `Studio-Sac-129.png` dans le même dossier de preuves.

[Mode d’emploi et limites du rendu](../design/tidewater/README.md#comparer-le-plan-et-le-rendu-du-jeu) · [Comparaison publique du journal, de la fiche et du sac](https://karenax.net/openrpgforge/avancement.html#interfaces). Les captures locales sont dans `Preuves-et-analyses/actives/gate8-bis-interfaces/` sous les noms `Studio-Journal-128.png`, `Journal-128.png`, `Fiche-128.png` et `Sac-128.png`.

**Règle de finition pour les six lots.** Conserver une commande de groupe et donner aux composants visibles des identifiants stables pour les déplacer, les redimensionner et les teinter séparément. Préserver les retouches du groupe et la liaison aux données de jeu. Contrôler le contenu variable, l’annulation, la sauvegarde, la réouverture et l’export avant de conclure sur chaque parcours.

## Ordre de réalisation initial

Le lot 1 commence par **G8B-01**. Les numéros reprennent les planches.
Pour chaque ligne, remplacer « À examiner » par « En cours », « Bloqué » avec motif ou « Vérifié »
avec lien vers les preuves. Compter une seule fois chaque identifiant, même si plusieurs parcours
mobilisent la même interface. Réutiliser les résultats des 154 actions qui restent applicables.

| Lot | Points | Résultat à démontrer |
|---|---|---|
| 1 · Quête du Sceau | 01, 02, 08, 06, 13 | Interagir, retrouver le Sceau dans le sac, le remettre en dialogue, consulter le journal, sauvegarder et reprendre sans doubler la récompense. |
| 2 · Accès au jeu | 15, 12, 14, 07 | Lancer ou reprendre, ajuster les réglages et consulter la carte sans perdre le suivi. |
| 3 · Personnage | 16 à 23, 03 | Créer le personnage, consulter sa fiche et retrouver sa progression après reprise. |
| 4 · Combat et groupe | 27, 04, 05, 24 à 26, 32, 33 | Cibler, agir avec les compagnons, camper et résoudre une mise hors de combat. |
| 5 · Objets et métiers | 28, 29, 09, 10, 11 | Fouiller, stocker, négocier et fabriquer avec un inventaire cohérent. |
| 6 · Échanges et réputation | 30, 31, 34 | Vérifier les deux côtés d’un échange et les conséquences connues des actes auprès des factions. |

## Qui décide et qui exécute

- **Moteur commun** — Le domaine valide et applique les règles. Le runtime présente les données autorisées, traduit les entrées en intentions et gère le focus. En réseau, l’autorité vérifie chaque demande, tranche les conflits et renvoie le résultat. Aucun identifiant Tidewater dans le moteur.
- **Éditeur Forge** — L’auteur choisit les capacités, configure les règles, compose les vues et prévisualise les états. Fournir des commandes typées, un aperçu des changements, la validation des références, l’annulation et la réouverture. Signaler précisément les incohérences avant export.
- **Module Tidewater** — Le projet fournit des données versionnées, des ressources, des textes et une présentation. Les préférences du joueur et la progression d’une partie restent hors du projet source. Les valeurs du [manuel](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md) et du [référentiel de règles](../design/OPENRPG_FORGE_RULESET_FR.md) concernent le profil qui les active.

**Point de départ.** L’installation locale examinée utilise le profil minimal `forge.gate3-minimal` v1. Le Sceau et sa quête offrent un premier parcours. Les 24 unités de capacité ne définissent pas 24 cases. Le profil ne suffit pas à démontrer la création standard, les compagnons, les factions ou le retour après la mort. Conserver la lecture des anciennes parties et masquer une commande sans capacité disponible.

**Socle à compléter pour toutes les vues.** Relier chaque élément à une donnée ou commande publique, avec ses conditions de disponibilité et son motif de refus. Prévoir dans le Studio l’ordre de navigation, les raccourcis, l’échelle, les styles et des aperçus vide, chargé, indisponible et en attente. En jeu, conserver la caméra, le cadrage et la scène courante sous les surimpressions. Restaurer le focus à la fermeture et éviter qu’un clic traverse un panneau. Tester au clavier et à la souris en 1080p, 1440p et 2160p. Réduire particulièrement les planches 01 à 05. Tidewater fournit la palette marine, le laiton, les portraits et les icônes.

## Exploration, personnage et récit

Réutiliser les [actions](../../crates/forge_gameplay/src/actions.rs), l’[équipement](../../crates/forge_gameplay/src/equipment.rs), les [capacités](../../crates/forge_gameplay/src/ability_runtime.rs), le [récit](../../crates/forge_gameplay/src/narrative.rs) et l’[édition du gameplay](../../apps/forge_studio/src/authoring_gameplay.rs). Distinguer une action exécutable de son affichage, de son affectation à un raccourci et de l’outil qui la configure.

| Point | État et preuve | Planche | Moteur commun | Éditeur Forge | Module Tidewater | Contrôle ciblé | Couverture partielle et vérification restante |
|---|---|---|---|---|---|---|---|
| G8B-01 | [En cours](#suivi-g8b-01) | [01 Exploration](../design/tidewater/01-exploration.png) | Exposer état du personnage, cible, interaction prioritaire et raccourcis disponibles. | Composer le HUD et tester les conflits de commandes. | Icônes, cadres, ordre initial et libellés. | Sortir de portée pendant l’ouverture du menu retire l’interaction. | [Contrôle associé](../../crates/forge_engine/src/native_gameplay/tests.rs) · Portée contrôlée à l’exécution. Retrait dans le menu ouvert à observer. |
| G8B-02 | [En cours](#g8b-lot-1) | [02 Inventaire et équipement](../design/tidewater/02-inventaire.png) | Projeter piles, capacité, emplacements et effets comparés. Isoler la prévisualisation 3D de la caméra du monde. | Associer modèles, attaches, compatibilités et variantes visuelles. | Objets, silhouettes et ensembles compatibles. | Refuser un remplacement impossible sans perdre l’objet ni modifier la protection. | [Contrôle associé](../../crates/forge_gameplay/tests/temporal/contract.rs) · Propriété, emplacement et protection. Vérifier le refus dans le sac. |
| G8B-03 | [En cours](#g8b-lot-3) | [03 Fiche de personnage](../design/tidewater/03-personnage.png) | Détailler valeur de base, contributions et total calculé par le domaine. | Choisir groupes, formats, formules autorisées et sources visibles. | Caractéristiques du profil et descriptions. | Retirer un objet et laisser expirer un effet actualise le même total partout. | [Contrôle associé](../../crates/forge_gameplay/tests/temporal/contract.rs) · Protection et effets temporaires. Comparer les totaux affichés. |
| G8B-04 | [En cours](#g8b-lot-4) | [04 Techniques](../design/tidewater/04-techniques.png) | Lister techniques connues, coûts, cibles et motifs de blocage. Mémoriser les raccourcis par personnage. | Lier conditions, effets et modes de ciblage aux techniques. | Techniques, catégories, gestes et icônes. | Une technique devenue indisponible ne consomme rien. | [Contrôle associé](../../crates/forge_gameplay/tests/temporal/contract.rs) · Coût atomique. Vérifier la désactivation du raccourci. |
| G8B-05 | [En cours](#g8b-lot-4) | [05 Grimoire](../design/tidewater/05-grimoire.png) | Partager l’exécution avec 04. Distinguer connaissance, préparation éventuelle et lancement. | Configurer écoles, composants et préparation si le profil la prévoit. | Sorts et conditions d’apprentissage. | Un composant déjà utilisé interdit le lancement sans second débit. | [Contrôle associé](../../crates/forge_gameplay/tests/temporal/contract.rs) · Préparation exigée. Rejouer avec le dernier composant consommé. |
| G8B-06 | [En cours](#g8b-lot-1) | [06 Journal](../design/tidewater/06-journal.png) | Projeter étapes révélées, échecs, suivi et récompenses déjà accordées. | Relier objectifs, embranchements et repères, prévisualiser chaque issue. | Quête du Sceau, textes et objectifs. | Recharger après remise conserve une seule récompense et clôt le suivi. | [Contrôle associé](../../crates/forge_gameplay/tests/first_loop.rs) · Remise et reprise sans double crédit. Contrôler le suivi dans le journal. |
| G8B-07 | [En cours](#g8b-lot-2) | [07 Carte du monde](../design/tidewater/07-carte-du-monde.png) | Convertir positions et étages en repères, filtrer par découverte et suivi. | Caler fond, échelle, couches et liens entre lieux. | Cartographie et noms des lieux visitables. | Un objectif intérieur ne révèle pas une zone inconnue. | [Contrôle associé](../../crates/forge_gameplay/tests/container_contract.rs) · Découverte filtrée par étage et distance. Vérifier l’objectif intérieur. |
| G8B-08 | [En cours](#g8b-lot-1) | [08 Dialogue](../design/tidewater/08-dialogue-exploration.png) | Afficher texte et réponses autorisées dans la vue courante, revalider le choix. | Relier répliques, conditions et conséquences. Détecter les branches sans sortie. | Voix, textes et interlocuteurs. | Fermer ou perdre le PNJ rend la main sans déplacer la caméra ni appliquer un choix. | [Contrôle associé](../../crates/forge_gameplay/tests/first_loop.rs) · Choix du dialogue. Vérifier la perte du PNJ et la caméra. |

## Commerce, fabrication et métiers

Les [échanges](../../crates/forge_gameplay/src/trade_runtime.rs) portent sur des offres entre joueurs. Une boutique demande aussi un vendeur, un stock et des règles d’achat et de revente. Métier, fabrication et alchimie doivent partager les contrôles d’inventaire et la [gestion du temps](../../crates/forge_gameplay/src/temporal.rs).

| Point | État et preuve | Planche | Moteur commun | Éditeur Forge | Module Tidewater | Contrôle ciblé | Couverture partielle et vérification restante |
|---|---|---|---|---|---|---|---|
| G8B-09 | [En cours](#g8b-lot-5) | [09 Marchand](../design/tidewater/09-commerce-grille.png) | Calculer un devis par lot, vérifier stock, paiement et capacité, puis transférer ensemble. | Définir les stocks, prix, critères de reprise et filtres de grille. | Marchands, assortiments, armes, armures et potions. | Si le stock change, présenter le nouveau devis avant tout débit. | [Contrôle associé](../../crates/forge_gameplay/tests/container_contract/workshop.rs) · Devis périmé refusé sans débit. Vérifier le nouveau montant affiché. |
| G8B-10 | [En cours](#g8b-lot-5) | [10 Artisanat](../design/tidewater/10-artisanat.png) | Valider outils et poste, réserver les ingrédients, résoudre durée, qualité, réparation, récupération et échec. | Éditer recettes et métiers, simuler rendements et détecter les cycles de duplication. | Ateliers, recettes, matériaux et progression des métiers. | Interrompre puis reprendre une fabrication ne produit ni perte indue ni double résultat. | [Contrôle associé](../../crates/forge_gameplay/tests/container_contract/workshop.rs) · Réservation, reprise et annulation. Comparer les quantités à l’écran. |
| G8B-11 | [En cours](#g8b-lot-5) | [11 Alchimie](../design/tidewater/11-alchimie.png) | Étendre 10 aux propriétés découvertes, à l’extraction et aux effets temporaires à la consommation. | Définir combinaisons, révélations, cumul et dissipation de toxicité. | Plantes, propriétés, formules et indices. | La découverte persiste. Préparer une potion ne déclenche pas sa toxicité. | [Contrôle associé](../../crates/forge_gameplay/tests/container_contract/workshop.rs) · Recettes et matières. Vérifier découverte et toxicité après reprise. |

## Lancement et continuité de la partie

Partir du [runtime partagé](../../apps/forge_runtime/src/module_game/mod.rs), des [préférences joueur](../../apps/forge_runtime/src/module_game/player_preferences.rs) et de la [sauvegarde](../../crates/forge_gameplay/src/save.rs). Le launcher appartient au jeu exporté. Les outils de l’auteur restent dans le Studio.

| Point | État et preuve | Planche | Moteur commun | Éditeur Forge | Module Tidewater | Contrôle ciblé | Couverture partielle et vérification restante |
|---|---|---|---|---|---|---|---|
| G8B-12 | [En cours](#g8b-lot-2) | [12 Pause](../design/tidewater/12-menu-pause.png) | Distinguer suspension solo et menu local en coopération. Restaurer les entrées après fermeture. | Prévisualiser les commandes selon le mode et les droits de l’hôte. | Habillage et libellés du menu. | Ouvrir le menu d’un invité laisse les autres joueurs agir. | [Contrôle associé](../../crates/forge_engine/src/native_gameplay/presentation/navigation.rs) · Pause locale. Essayer avec un invité pendant une action de l’hôte. |
| G8B-13 | [En cours](#g8b-lot-1) | [13 Sauvegardes](../design/tidewater/13-sauvegardes.png) | Lister les parties compatibles, protéger l’écriture et expliquer un refus de chargement. | Configurer les points de reprise et vérifier les migrations sur une copie de test. | Noms et illustrations des lieux de reprise. | Une écriture interrompue laisse la dernière partie valide accessible. | [Contrôle associé](../../crates/forge_engine/src/native_gameplay/tests.rs) · Écriture interrompue et reprise. Voir le relevé de sauvegarde. |
| G8B-14 | [En cours](#g8b-lot-2) | [14 Paramètres](../design/tidewater/14-parametres.png) | Appliquer les préférences locales, détecter les conflits et restaurer l’affichage après un essai refusé. | Prévisualiser les réglages pris en charge et les valeurs initiales. | Présentation et commandes spécifiques proposées. | Changer l’échelle puis relancer conserve le choix sans modifier le projet. | [Contrôle associé](../../crates/forge_gameplay/tests/container_contract.rs) · Conflits de touches. Vérifier l’échelle après relance. |
| G8B-15 | [En cours](#g8b-lot-2) | [15 Menu principal](../design/tidewater/15-menu-principal.png) | Résoudre continuer, nouvelle partie, chargement, accès réseau selon les capacités et sortie. | Composer et tester le lancement avec ou sans sauvegarde. | Titre, fond, musique autorisée et scénario de départ. | Une installation neuve permet de démarrer sans fausse option Continuer. | [Contrôle associé](../../apps/forge_launcher/scripts/test-desktop.mjs) · DOM simulé. Démarrage sans sauvegarde à vérifier sur installation neuve. |

## Création et progression

Comparer les [règles](../../crates/forge_gameplay/src/rules.rs) et l’[expérience](../../crates/forge_gameplay/src/experience.rs) au profil standard. Un cumul d’expérience et de rangs ne démontre pas la progression par pratique. Prévoir un brouillon unique pour les étapes 16, 17, 19 et 20–21. Les catalogues 18 et 22 modifient ce même brouillon.

| Point | État et preuve | Planche | Moteur commun | Éditeur Forge | Module Tidewater | Contrôle ciblé | Couverture partielle et vérification restante |
|---|---|---|---|---|---|---|---|
| G8B-16 | [En cours](#g8b-lot-3) | [16 Identité et caractéristiques](../design/tidewater/16-creation-personnage.png) | Valider origine, bornes et budget sans imposer de classe. | Paramétrer caractéristiques, budgets et contraintes. Vérifier qu’une répartition existe. | Profil standard de sept caractéristiques, 40 points, de 3 à 8. | Refuser un total erroné et conserver les autres choix au retour. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Validation du brouillon. Vérifier le retour après un total refusé. |
| G8B-17 | [En cours](#g8b-lot-3) | [17 Compétences initiales](../design/tidewater/17-creation-competences.png) | Garantir des groupes disjoints et un bonus unique. | Configurer quotas, valeurs et groupe éligible au bonus. | Six à 10, six autres à 5 et un bonus de 5 sur une des premières. | Retirer la compétence bonifiée libère le bonus. Les 30 autres restent à zéro après validation complète. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Retrait du bonus et trente scores nuls. Vérifier le compteur visible. |
| G8B-18 | [En cours](#g8b-lot-3) | [18 Catalogue des compétences](../design/tidewater/18-catalogue-competences.png) | Rechercher, filtrer et refléter les choix sur toute la liste. | Contrôler identifiants, familles et références aux actions. | 42 fiches et exemples d’usage. | Un filtre ne modifie ni les quotas ni les choix masqués. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Filtre sans mutation du brouillon. Comparer les sélections masquées. |
| G8B-19 | [En cours](#g8b-lot-3) | [19 Talent initial](../design/tidewater/19-talent-initial.png) | Évaluer les prérequis réels, autoriser le report sans octroi implicite. | Signaler un profil sans candidat accessible et configurer le report. | Choisir plus tard tant que les règles restent incompatibles. | Avec 15 au maximum et un minimum requis de 25, aucun talent accordé. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Refus du talent et conservation du point. Vérifier le motif affiché. |
| G8B-20 | [En cours](#g8b-lot-3) | [20 Apparence](../design/tidewater/20-apparence.png) | Composer les variantes compatibles et conserver leurs identifiants stables. | Prévisualiser morphologies, coiffures et attaches avec équipement. | Modèles, palettes et variantes disponibles. | Changer de silhouette signale les variantes incompatibles sans effacer les scores. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Création standard. Il manque un modèle avec variantes incompatibles. |
| G8B-21 | [En cours](#g8b-lot-3) | [21 Finalisation](../design/tidewater/21-finalisation.png) | Revalider le brouillon complet, créer une seule partie et initialiser son état. | Tester la synthèse, les dotations et le point d’arrivée. | Résumé, objets initiaux et lieu de départ. | Un double clic ne crée qu’un personnage. Un refus rend le brouillon modifiable. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Confirmation idempotente. Tester le double clic et la correction après refus. |
| G8B-22 | [En cours](#g8b-lot-3) | [22 Catalogue des talents](../design/tidewater/22-catalogue-talents.png) | Partager l’éligibilité entre création et progression. Distinguer acquis et talent par identifiant. | Valider dépendances, coûts, cycles et conditions inaccessibles. | 100 talents et descriptions des prérequis. | L’acquis Souffle de visée ne débloque pas son homonyme. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Identités des acquis. Comparer les deux homonymes dans le catalogue. |
| G8B-23 | [En cours](#g8b-lot-3) | [23 Progression](../design/tidewater/23-progression-personnage.png) | Tracer pratique, tests, paliers, acquis et dépenses. Attribuer chaque récompense une fois. | Simuler les seuils et afficher le détail du calcul avant publication. | Barèmes de pratique et niveaux du profil standard. | Rejouer le franchissement de 25 après reprise ne crédite pas deux fois les points. | [Contrôle associé](../../crates/forge_gameplay/src/character_creation/tests.rs) · Seuil de 25 et répétition sans nouveau gain. Rejouer après rechargement. |

## Groupe, combat et interactions partagées

Points d’appui du domaine commun — [combat de groupe](../../crates/forge_gameplay/src/party_combat.rs), [conteneurs](../../crates/forge_gameplay/src/containers.rs), [offres](../../crates/forge_gameplay/src/trade_runtime.rs), [observations](../../crates/forge_gameplay/src/faction_observation.rs) et [édition des factions](../../apps/forge_studio/src/authoring_gameplay/editor/faction_controls.rs). Les fiches détaillées du [registre](ACTIONS_FORGE.md#interfaces-tidewater) conservent les cas de jeu et les valeurs de référence.

| Point | État et preuve | Planche | Moteur commun | Éditeur Forge | Module Tidewater | Contrôle ciblé | Couverture partielle et vérification restante |
|---|---|---|---|---|---|---|---|
| G8B-24 | [En cours](#g8b-lot-4) | [24 Groupe](../design/tidewater/24-groupe-compagnons.png) | Distinguer membre, contrôleur, disponibilité et droits de commande. | Définir conditions de recrutement, limites et départs. | Compagnons, portraits et rencontres. | Un invité ne prend pas le contrôle d’un membre réservé. | [Contrôle associé](../../crates/forge_gameplay/src/party_combat.rs) · Autorisation de recrutement. Vérifier les commandes d’un invité. |
| G8B-25 | [En cours](#g8b-lot-4) | [25 Ordres tactiques](../design/tidewater/25-ordres-tactiques.png) | Arbitrer ordre ponctuel, comportement par défaut, cible perdue et interruption. | Éditer priorités et conditions, simuler les conflits et le repli. | Profils tactiques et consignes initiales. | La disparition d’une cible libère l’ordre sans bloquer le compagnon. | [Contrôle associé](../../crates/forge_gameplay/src/party_combat.rs) · Libération après défaite de la cible. Vérifier la disparition hors combat. |
| G8B-26 | [En cours](#g8b-lot-4) | [26 Relations](../design/tidewater/26-relations-compagnons.png) | Mémoriser séparément chaque sens de la relation et les événements connus. | Régler déclencheurs, seuils et confidentialité par paire. | Affinités, différends et scènes associées. | Une réaction de A envers B ne modifie pas automatiquement B envers A. | [Contrôle associé](../../crates/forge_gameplay/src/party_combat.rs) · Réaction orientée au secours. Comparer les deux fiches. |
| G8B-27 | [En cours](#g8b-lot-4) | [27 Combat](../design/tidewater/27-combat-ciblage.png) | Sélectionner une cible valide au clic ou au clavier, conserver son identité et revalider portée, coût et état. | Configurer filtres de cible, marqueurs et règles de combat. | Indicateurs et adversaires des rencontres. | Deux ennemis superposés restent sélectionnables. Une cible morte avant résolution ne coûte rien. | [Contrôle associé](../../crates/forge_gameplay/src/party_combat.rs) · Menace et résolution de cible. Essayer deux ennemis superposés. |
| G8B-28 | [En cours](#g8b-lot-5) | [28 Fouille](../design/tidewater/28-fouille-cadavre.png) | Relier la dépouille à un inventaire persistant et vérifier l’accès et la capacité par pile. | Associer tables de butin, droits et durée de disponibilité. | Contenu des dépouilles et icônes. | Deux fouilles simultanées du dernier objet donnent un seul bénéficiaire. | [Contrôle associé](../../crates/forge_gameplay/tests/container_contract.rs) · Transfert atomique. Faire concourir deux joueurs sur le dernier objet. |
| G8B-29 | [En cours](#g8b-lot-5) | [29 Coffre](../design/tidewater/29-butin-coffre.png) | Réutiliser les transferts de 28 avec verrou, clé et dépôt si autorisé. | Régler accès, capacité et sens du transfert par instance. | Coffres, clés, contenu et emplacement. | Perdre la clé ou s’éloigner interdit le transfert même si la fenêtre reste ouverte. | [Contrôle associé](../../crates/forge_gameplay/tests/container_contract/workshop.rs) · Retrait de clé après ouverture. Tester aussi la sortie de portée. |
| G8B-30 | [En cours](#g8b-lot-6) | [30 Proposition](../design/tidewater/30-echange-proposition.png) | Identifier offre, destinataire, pile offerte et contrepartie éventuelle. Permettre l’annulation par l’émetteur. | Régler prix imposés et dons admis. Prévisualiser les deux côtés. | Objets échangeables et tarifs du profil. | Refuser un don qui contourne un prix fixé. L’offre seule ne vaut pas transfert. | [Contrôle associé](../../crates/forge_gameplay/src/trade_runtime/tests.rs) · Prix du module et capacité. Tenter un don à prix imposé. |
| G8B-31 | [En cours](#g8b-lot-6) | [31 Réception](../design/tidewater/31-echange-reception.png) | Réserver l’acceptation au destinataire, recalculer les deux inventaires et appliquer les mutations ensemble. | Simuler inventaire plein, offre annulée et reconnexion. | Textes et présentation du récapitulatif. | Si l’annulation précède l’acceptation, aucun transfert. Une réussite rejouée ne double rien. | [Contrôle associé](../../crates/forge_gameplay/src/trade_runtime/tests.rs) · Rejeu des reçus. Vérifier l’ordre annulation puis acceptation en réseau. |
| G8B-32 | [En cours](#g8b-lot-4) | [32 Campement](../design/tidewater/32-repos-campement.png) | Calculer prévision, temps écoulé, interruption, soins et plafonds par membre. | Éditer conditions du lieu, dangers, tours de garde et effets du repos. | Lieux sûrs, événements et barèmes court et long. | De 22 h à 6 h, Borin gravement blessé sans soin reste plafonné à 70 %. | [Contrôle associé](../../crates/forge_gameplay/src/party_combat.rs) · Plafond des blessures et durée de repos. Vérifier le bilan au réveil. |
| G8B-33 | [En cours](#g8b-lot-4) | [33 Secours et mort](../design/tidewater/33-secours-mort-resurrection.png) | Distinguer délai de secours, stabilisation, relèvement, décès et retour éventuel. | Définir délais, moyens de secours, destination et solution de repli. | Difficulté, lieux et politique de retour choisie. | Une reconnexion ne réinitialise pas le délai. En l’absence de retour, aucune résurrection proposée. | [Contrôle associé](../../crates/forge_gameplay/src/party_combat.rs) · Échéance sérialisée. Vérifier le délai en reconnexion réelle. |
| G8B-34 | [En cours](#g8b-lot-6) | [34 Factions](../design/tidewater/34-reputation-factions.png) | Conserver les anciennes opinions et dissocier axes, témoignages, transmission et suivi personnel. | Configurer relations orientées, réactions et visibilité. Tester la migration de la valeur unique. | Factions, liens, protections et cinq axes du profil standard. | Un acte non observé reste caché. Un signalement différé vaut une seule fois. Inconnu reste distinct de zéro. | [Contrôle associé](../../crates/forge_gameplay/tests/factions_contract.rs) · Témoin local et signalement après reprise. Vérifier la propagation entre zones. |

## Dépendances et décisions à prendre

1. **Avant de composer les vues**, inventorier les données déjà exposées et les commandes disponibles dans le jeu exporté. Raccorder d’abord un trajet court sur le profil minimal, de l’interaction au dialogue, à la remise du Sceau puis au journal et à la reprise. Vérifier ce même trajet dans le Studio après modification du texte et de la récompense.
2. **Avant les variantes**, mutualiser les transferts de piles pour 02, 09–11 et 28–31, le ciblage pour 04–05 et 25–27, et l’horloge pour 10–11 et 32. Conserver un délai réel distinct pour 33. Une offre entre joueurs, un achat et une fouille ont des droits différents.
3. **Avant d’activer le profil standard**, arbitrer le talent initial de 19 et la correspondance des anciennes opinions de 34. En attendant, conserver le report du talent et la lecture historique des opinions. Ne pas inventer quatre autres valeurs à partir de la première.
4. **Pour chaque ligne**, créer ou modifier l’exemple dans le Studio, annuler puis réappliquer, sauvegarder, rouvrir, exporter et jouer le contrôle indiqué. Vérifier la reprise et, pour les états partagés, la reconnexion. Refaire le contrôle avec un second module aux données ou capacités différentes, sans ressource Tidewater. Consigner séparément les résultats moteur, édition et jeu exporté.

Cet enchaînement décrit les dépendances des interfaces. L’ordre de travail du registre et les autorisations de gate restent en vigueur.

## Développement des six lots · 29 décembre 2026

**34 points en cours, aucun qualifié.** Les contrôles ont repris le 29 décembre. La campagne concerne le checkout commun Rust sur `567b7d9e` avec les modifications locales. Chaque ligne reste ouverte jusqu’à la preuve de son parcours complet. Les 154 actions et les verdicts de Gate 8 restent séparés.

**Contrôles communs du 29 décembre.** Le domaine `forge_gameplay` a passé 263 tests répartis sur 15 cibles. Le premier passage a détecté l’absence de crédit de pratique lors de la remise de quête. Après correction, le scénario du Sceau vérifie l’octroi unique, la répétition de la demande et la reprise. Le lanceur a passé `node apps/forge_launcher/scripts/test-desktop.mjs` sur DOM simulé. Le Studio passe la vérification Cargo du binaire Windows et de la bibliothèque WebAssembly. Le moteur passe 97 tests natifs et le test de lecture du trajet solo exécuté séparément sur le plan local `sauvegarde.json` (une zone, SHA-256 `1b84821a391be4f325ed2d12e83528172d016de510d5142f7fba407e0142878f`). Cette dernière vérification porte sur la lecture du plan. Le contrôle statique de 27 fichiers Studio et lanceur a donné zéro avertissement après correction de trois textes.

**Studio et export.** Les 12 tests de [création](../../crates/forge_project/tests/module_creator.rs), les 61 tests de [paquets](../../crates/forge_project/tests/module_package.rs) et les 20 tests du [Studio sans interface graphique](../../apps/forge_studio/tests/module_workspace_bootstrap.rs) ont réussi. Ils couvrent notamment l’aperçu sans écriture, l’annulation et le rétablissement après réouverture, les modules indépendants et le réexport. La reproduction de chaque modification à l’écran dans deux jeux reste à faire.

**Jeu et coopération.** 152 tests du client et du serveur coopératifs ont réussi, dont le choix du secours, la transmission de sa phase, la séparation des versions du protocole et le curseur d’échange après retrait d’un choix. Le binaire de développement `8bcdcd0daf2322143542929960fd1d02c2e1cb06d29113425a1b0df932ea88ef` a lu la zone installée de Tidewater indiquée plus bas, avec un dossier joueur temporaire. Vulkan a signalé AMD Radeon RX 7800 XT, 1002:747e. Les rapports indiquent une projection prête et une sortie réussie. Les captures locales sont sous `Preuves-et-analyses/actives/gate8-bis-interfaces`.

- `Exploration-1080.png`, `Sac-1080.png`, `Journal-1440.png`, `Pause-2160.png` montrent le bandeau et les panneaux ouverts par I, J et P. Les panneaux conservent le cadrage. Le module affiche une capsule et ne déclare aucun modèle de personnage dans la projection observée. Le sac est vide et aucune quête n’est commencée.
- `Refus-1080.png` montre le refus initial. L’objet mobile était le Bloc de contrepoids (`10282a61-6bec-59cb-a3ab-502f8e5a35c2`). Il descend la pente au démarrage. La demande attend désormais douze pas stables dans le panneau Sauvegardes, au plus 1 800 pas depuis la demande. Le changement de page annule l’attente. La commande normale vérifie toujours la sécurité de l’écriture.
- **G8B-13** · Sur la zone `e620dd19-ead9-5913-a6d6-0f93109148c0` du module installé et un profil jetable, le binaire de développement `a2928afe43b2b4d9a410712b5c485376c31a7be7632695450879d839984ada86` a accepté une seule écriture depuis la pause en 1080p puis la demande F9. Après fermeture et relance en 1440p, la trace de démarrage indique `resumed=true`, sans refus. Les états JSON complets du fichier et de la session au pas 594 sont identiques. Une nouvelle pression sur F5 a proposé de conserver la partie. Son empreinte SHA-256 est restée `312a45ed9a8eb74fd69997012a40460cf5c1456f9dea80d91f906e8f700e1977`. Voir `Sauvegarde-1080.png` et `Reprise-1440.png`.
- Sur le binaire final `9a64aa1fce8ccd73e397ca9302b599f2586502de85d3eb53b6f584d0373fd59c`, l’annulation au clavier en 4K a ramené le panneau à son état initial sans commande d’écriture ni fichier de partie (`Annulation-2160.png`). Le moteur vérifie aussi le refus de F5 pendant la récupération, le clic unique, le bouton maintenu et la conservation de la partie après interruption de l’écriture. Les essais de clic Windows ont été stoppés faute de pouvoir confirmer le focus ou la cible.
- Ces essais ne couvrent pas chaque panneau aux trois tailles, la saisie complète à la souris, la modification dans le Studio suivie de deux exports ni la revue du propriétaire.

| Lot | Contrôle ciblé et limite |
|---|---|
| 1 | [Quête du Sceau](../../crates/forge_gameplay/tests/first_loop.rs) et [touches réservées, conflits et réouverture](../../crates/forge_gameplay/tests/container_contract.rs). La récompense distincte reste à vérifier dans le paquet. |
| 2 | [Menu et reprise](../../apps/forge_launcher/scripts/test-desktop.mjs) avec et sans sauvegarde. La simulation ne mesure ni la lisibilité ni le placement dans la fenêtre. |
| 3 | [Catalogue, épreuve, talent de mouvement et brouillon validé](../../crates/forge_gameplay/src/character_creation/tests.rs). Le calcul de précision ne démontre pas la trajectoire d’un projectile. |
| 4 | [Groupe, garde, repos, secours](../../crates/forge_gameplay/src/party_combat.rs) et [préparation des sorts](../../crates/forge_gameplay/tests/temporal/contract.rs). La reprise tolère le changement des indices visuels et refuse une modification des emplacements de sorts. |
| 5 | [Transactions, réservations, annulation et refus sans perte](../../crates/forge_gameplay/tests/container_contract/workshop.rs). Les cas portent sur des sessions de domaine. |
| 6 | [Réputation bornée et conservation de l’effet unique](../../crates/forge_gameplay/tests/factions_contract.rs). La transmission entre zones reste à qualifier. |


[Décision de conception](../ADR/ADR-0098-interfaces-jeu-et-projections.md) · [Navigation et commandes](../../crates/forge_engine/src/native_gameplay/presentation/navigation.rs) · [Édition de l’interface](../../apps/forge_studio/src/authoring_gameplay/editor/creator_controls/interface.rs)

<a id="g8b-lot-1"></a>
### Reprise artistique du 29 décembre 2026

Le jeu de développement `b346b41accb00d3a76ecd41b4ed0b21a724b173e5a757099022e5b088bec0652` charge directement le paquet installé du Marché du port avec un profil temporaire. Le lanceur installé reste inchangé. Les observations antérieures sur la capsule restent valables dans le monde.

| Écran | Capture dans le répertoire de preuves actif | Pas de simulation entre la capture et la fin |
| --- | --- | --- |
| Inventaire | Sac-marin-1080.png | 392 → 426 |
| Journal | Journal-marin-1440.png et Feuilletage-1440.jpg | 409 → 443 |
| Inventaire | Sac-marin-2160.png | 374 → 412 |

Sur Radeon RX 7800 XT, Vulkan, les trois exécutions de 430 images ont validé la projection et la sortie. Le premier essai ajoutait un modèle au monde et rompait la correspondance avec le manifeste. Le suivant ajoutait des lumières directionnelles au soleil et interrompait la simulation. La version mesurée conserve le monde intact et utilise un portrait hors écran éclairé par des sources ponctuelles. Le modèle du premier siège coopératif provient du manifeste contrôlé et sert seulement en l’absence de modèle solo lié. Il est stylisé et son arme peut toucher le bord de la vue. La grille vide et les quatre emplacements suivent la partie neuve. Le journal est vide. La page souple tourne au-dessus des textes fixes.

Les 34 réglages de présentation ont passé une sérialisation et une relecture avec rejet des données invalides. Le Studio a passé le contrôle de compilation WebAssembly. Le positionnement libre des composants, la conformité visuelle des 34 écrans, le grimoire peuplé, le parcours de modification dans le Studio installé et le réexport complet restent à établir. Ces essais ne donnent aucun verdict de gate.

### Lot 1 · Quête du Sceau

01, 02, 08, 06, 13 · Bandeau configurable, sélection des objets visibles, inventaire et comparaison des protections, [inspection des modèles statiques](../../crates/forge_engine/src/native_gameplay/presentation/inspection.rs), [attaches portées](../../crates/forge_engine/src/gameplay/visuals/equipment.rs), interlocuteur choisi et suivi personnel. La reprise utilise l’emplacement admis par le jeu. Une sauvegarde existante demande confirmation. La présentation de plusieurs emplacements indépendants reste hors du fonctionnement actuel. Prévoir un modèle de ramassage et un squelette compatibles pour juger les attaches. Reprendre le parcours du Sceau ci-dessous, avec récompense distincte créée dans le Studio.

<a id="g8b-lot-2"></a>
### Lot 2 · Accès au jeu

15, 12, 14, 07 · [Lanceur](../../apps/forge_launcher/scripts/desktop.js), suspension de l’horloge virtuelle solo, [pause locale en coopération](../../apps/forge_runtime/src/module_game/cooperative/client/pause.rs), [réglages](../../apps/forge_runtime/src/module_game/player_preferences.rs) et [restauration de l’affichage](../../apps/forge_runtime/src/module_game/graphics/ui.rs). Carte locale par étage avec liens et objectif découvert. Les cartes configurées conservent les lieux découverts dans la sauvegarde. Sans configuration, la découverte reste limitée à la session. Examiner notamment les intérieurs superposés, la fermeture au clavier et les changements de profil.

<a id="g8b-lot-3"></a>
### Lot 3 · Personnage

16 à 23, 03 · [Profil et progression](../../crates/forge_gameplay/src/character_creation.rs), [édition](../../apps/forge_studio/src/authoring_gameplay/editor/creator_controls/character.rs) et [brouillon du joueur](../../apps/forge_runtime/src/module_game/character_creation.rs). Les répertoires du manuel, les scores, les règles de choix et les traces de quête ont des rôles distincts. Un talent sans règles exécutables reste verrouillé. Conserver le report initial lorsqu’aucun talent n’est admissible. L’[aperçu du modèle](../../crates/forge_engine/src/native_gameplay/presentation/inspection.rs) utilise les maillages admis avec une caméra dédiée. Les variantes règlent les proportions et la teinte d’une pièce nommée. La géométrie des coiffures, visages ou signes distinctifs dépend des modèles disponibles. Le talent 32 applique ses réductions au calcul présenté dans la fiche de progression. Aucune trajectoire de projectile ne consomme encore ce résultat. Les autres effets du catalogue standard restent verrouillés. La pratique est alimentée par les dénouements de quête explicitement configurés.

<a id="g8b-lot-4"></a>
### Lot 4 · Combat et groupe

27, 04, 05, 24 à 26, 32, 33 · [Ciblage en exploration](../../crates/forge_engine/src/native_gameplay/presentation/targeting.rs), raccourcis, écoles et [préparation facultative](../../crates/forge_gameplay/src/creator/preparation.rs), [ordres et secours](../../crates/forge_gameplay/src/party_combat.rs), [affichage de groupe](../../crates/forge_engine/src/native_gameplay/presentation/party.rs). Le recrutement peut exiger une quête achevée ou une opinion minimale. Les relations orientées réagissent au relèvement. Les tours de garde sont automatiques. Les ordres disponibles couvrent suivre, attendre et attaquer. Restent notamment les consignes conditionnelles, la sélection manuelle des gardes, les autres déclencheurs relationnels et le traitement de toutes les causes de décès entre zones. Contrôler les droits de chaque rôle et les pertes de cible. Distinguer le temps de simulation du délai de secours réel et la défaite du décès. Les cas de repos interrompu, de soins et de changement de zone doivent être exercés.

<a id="g8b-lot-5"></a>
### Lot 5 · Objets et métiers

28, 29, 09, 10, 11 · [Transferts](../../crates/forge_gameplay/src/containers.rs), [magasin, recettes et propriétés](../../crates/forge_gameplay/src/workshop.rs), [grilles et confirmation des devis](../../crates/forge_engine/src/native_gameplay/presentation/navigation/shop.rs). La dépouille exige une source explicite et un décès. Le moteur solo résout aussi les pertes de vitalité dues aux collisions et à la chaleur par une commande liée au pas physique. Vérifier la réactivation d’un PNJ, les changements de zone et les délais de secours après reconnexion. Réparation, récupération et qualité s’appuient sur les références choisies par l’auteur. La toxicité utilise les effets temporels existants. Un malus physiologique général et l’usure individuelle des objets empilés ne sont pas modélisés. Vérifier la dernière unité concurrente, la perte de clé, le changement de prix et l’annulation avant reprise.

<a id="g8b-lot-6"></a>
### Lot 6 · Échanges et réputation

30, 31, 34 · [Offre locale](../../crates/forge_engine/src/native_gameplay/presentation/navigation/trade.rs), [client coopératif](../../apps/forge_runtime/src/module_game/cooperative/client/commerce.rs), [réputation](../../crates/forge_gameplay/src/creator/reputation.rs) et [édition des réactions](../../apps/forge_studio/src/authoring_gameplay/editor/creator_controls/reputation.rs). Le serveur conserve la décision finale. La projection publique se limite aux agressions observées et aux axes explicitement définis. Les anciennes opinions restent distinctes. Contrôler la reconnexion, les destinataires, les témoins multiples et le délai de transmission.

<a id="suivi-g8b-01"></a>
## Démarrage du lot 1 · 28 décembre 2026

**G8B-01 · Exploration.** Le panneau d’actions [du moteur](../../crates/forge_engine/src/native_gameplay/presentation.rs) filtre déjà les objets selon leur état et la portée du profil. Si une action ciblée disparaît, sa confirmation ne se reporte plus sur la ligne de remplacement. Une ligne recréée sous un bouton de souris maintenu exige un nouveau clic.

**Contrôle moteur** · Windows, branche Rust, base `567b7d9e` modifiée. La commande `cargo test --locked -j 6 -p forge_engine --features qualification --lib native_gameplay:: -- --test-threads=2` donne 94 réussites et aucun échec après initialisation de l’état narratif manquant dans deux tests de passage. Un test de trajet nécessitant un fichier de rejeu identifié reste ignoré. Le contrôle `out_of_range_action_does_not_redirect_confirmation_to_save` simule le retrait de la ligne d’une porte après perte de portée, puis deux confirmations successives. La première ne produit aucune commande et seule la seconde sauvegarde. Le test souris distingue bouton maintenu et nouveau clic. Ce contrôle sans rendu ne couvre pas encore la mise à jour visuelle à l’ouverture du panneau.

Le [Studio](../../apps/forge_studio/src/authoring_gameplay/editor/creator_controls.rs) expose la [portée d’interaction](../../crates/forge_gameplay/src/rules.rs) dans les règles du profil. La composition de l’interface d’exploration et la gestion des conflits de raccourcis joueur restent à vérifier dans le parcours auteur. Les raccourcis propres à l’éditeur ne couvrent pas ce besoin. Pour le module, rapprocher la présentation du [modèle d’exploration](../design/tidewater/01-exploration.png) en conservant la caméra du joueur.

**État initial du jeu installé.** Lecture seule du paquet actif de Tidewater, empreinte SHA-256 de la zone exportée `566c9599acbb39a583aba5a404fc33cef126729597a5ef00376af074dbd1b8ec`. Le profil minimal v1 donne une portée de 3 m. Le ramassage fournit un Sceau et « Rapporter le Sceau » en exige un. L’Intendant du village propose l’acceptation puis la remise selon le statut de la quête. Le module déclare une récompense nulle et un seul type d’objet.

| Point | État observé au lancement | Contrôle restant dans le jeu exporté |
|---|---|---|
| 01 | Le panneau présente vitalité, endurance et actions disponibles. | Quitter la portée en ouvrant le panneau, au clavier puis à la souris. |
| 02 | Le résumé affiche le nom et la quantité des objets possédés. | Retrouver le Sceau après ramassage puis constater sa disparition à la remise. Vérifier séparément le refus d’équipement. |
| 08 | Le dialogue dépend de la présence du PNJ et de la distance. | Modifier la réplique dans Studio. Perdre le PNJ sans valider le choix ni déplacer la caméra. |
| 06 | Le résumé reprend le journal du domaine. Le contrôle générique [de remise et de reprise](../../crates/forge_gameplay/tests/container_contract.rs) a réussi sur le binaire en cache `container_contract-7ca11844223e942a` avec deux jetons. | Créer un objet distinct et régler une unité de [récompense dans Studio](../../apps/forge_studio/src/authoring_gameplay/editor/quest_definition_controls.rs). Vérifier que la remise ne crédite cet objet qu’une fois après reprise. |
| 13 | Sauvegarde puis reprise du même état au pas 594. L’interruption est couverte par un test de stockage. | Interrompre une écriture et retrouver la dernière sauvegarde valide depuis le lanceur. |

La suite du lot vérifie successivement le Sceau dans le sac (02), la remise en dialogue (08), la récompense unique dans le journal (06), puis la reprise de cette même quête après sauvegarde (13). Les parcours Studio, les deux jeux exportés et les contrôles visuels aux trois résolutions restent à réaliser.
