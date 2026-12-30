# Tidewater — Références visuelles du jeu

Maquettes conceptuelles générées avec ImageGen le 27 décembre 2026 pour la conception de Tidewater. Les illustrations, textes et valeurs ne constituent pas une spécification des règles ni une capture du jeu.

[Gate 8 bis · Suivi des 34 interfaces et contrôles en jeu](../../planning/RESPONSABILITES_TIDEWATER.md)

## Modifier les écrans dans le Studio

1. Ouvrir le projet de travail Tidewater puis sa carte de départ. Quitter la partie d’essai avant de modifier la carte.
2. Dans **Objets**, ouvrir **Personnages, objets et objectifs** puis **Interface en jeu**. Dans **Présentation des écrans**, choisir le numéro de la planche dans **Écran à personnaliser**. Le menu principal porte le numéro 15. Il utilise les réglages de la carte de départ.
3. Ajuster les éléments sur le plan, puis choisir l’habillage de l’écran sous le plan. Un titre vide laisse le jeu employer le nom habituel. La largeur générale varie de 75 à 125 % dans la limite de l’espace disponible. La vignette illustre le titre, sa couleur et les ornements.
4. Utiliser **Examiner l’interface**, vérifier les modifications, les appliquer puis enregistrer. Relancer la partie d’essai pour vérifier la lisibilité et l’accès aux commandes en situation.
5. Pour mettre à jour le menu d’accueil et la partie installée, exporter le jeu depuis le projet enregistré et installer la mise à jour privée.

### Disposer les éléments

Sur l’écran 05 **Grimoire**, choisir **Livre** pour déplacer les deux pages ensemble. Choisir **Page droite** pour ajuster cette page et son contenu, ou **Illustration** pour ne déplacer que la gravure. Lorsqu’un élément est recouvert, le sélectionner dans la liste **Élément**.

**Rechercher un élément** filtre les noms de la page actuelle. Choisir un résultat pour le sélectionner, même si un autre élément le recouvre. Sur les écrans 02 et 03, chercher « Vie » ou « Endurance ». Le groupe déplace toute la ligne. Le libellé, la valeur actuelle, la barre oblique et le maximum se règlent aussi séparément. Les nombres suivent toujours la partie.

**Copier le style** garde la taille et la teinte pendant l’édition. Sélectionner la destination, éventuellement sur un autre écran, puis choisir **Coller la taille** ou **Coller la teinte**. La position et le plan de la destination restent inchangés. **Teinte initiale** enlève la couleur propre à l’élément pour retrouver celle du groupe ou du jeu.

- **Déplacer** en faisant glisser l’élément. Appuyer sur **Échap** avant de relâcher pour annuler le geste. Sur le plan, les flèches déplacent la sélection d’un pas et **Maj + flèche** de dix pas.
- **Décalage X** et **Décalage Y** se mesurent en millièmes de la largeur et de la hauteur de l’écran. Par exemple, X à 50 décale vers la droite de 5 % de la largeur. Un Y négatif remonte l’élément.
- **Redimensionner** avec la poignée ou régler séparément la largeur et la hauteur de 25 à 300 % de la taille initiale. **Taille initiale** ramène les deux valeurs à 100 % en conservant les autres réglages.
- **Plan** règle la superposition entre voisins, de −20 à +20. Augmenter la valeur pour passer devant. **Teinte** agit sur le texte, l’image ou le fond de l’élément. Un groupe sans fond visible peut demander de choisir directement le texte ou l’image à recolorer.
- **Série de lignes ou de cases**, lorsqu’elle est proposée, permet d’atteindre les choix, informations, cases ou lieux suivants. Dans l’inventaire, la série 1 présente les cases 1 à 24 et la série 2 les cases 25 à 48. La retouche suit le numéro de la case, même si son contenu change. Un écran accepte jusqu’à 512 éléments personnalisés.

**Rétablir cet élément** efface toutes les retouches de la sélection. **Rétablir cet écran** efface aussi celles des autres éléments de la planche et son habillage. **Examiner le retour aux réglages par défaut** concerne l’ensemble de l’interface.

### Comparer le plan et le rendu du jeu

Le **Plan de travail** montre aussi les éléments conditionnels. Choisir le texte, l’image, la quantité ou le contour d’une case dans **Élément** pour les retoucher séparément. Pour les réglages, choisir d’abord la page dans la liste des sept vues.

**Rendu du jeu** transmet le brouillon de la carte ouverte au moteur livré avec le Studio. La vue fixe est calculée en 1920 × 1080. Cliquer sur un élément visible pour le sélectionner. Les dimensions des cibles viennent de cette vue. Le plan réapparaît pendant l’actualisation automatique qui suit une retouche d’élément. Choisir **Plan de travail** pour enchaîner des retouches sans solliciter le moteur. Changer d’écran revient au plan. **Vue joueur** agrandit la vue courante et masque les repères de sélection. **Fond d’essai** permet de vérifier le contraste sur une capture locale. Ce fond reste temporaire.

Les événements de la partie, le décor 3D de la carte et les sauvegardes ne sont pas rejoués. La création et les réglages utilisent des exemples. Le sac, la fiche et l’apparence peuvent afficher le portrait de groupe du module importé si son intégrité est vérifiée et si aucun autre modèle n’est lié au joueur.

### Feuilleter et examiner un personnage

Sur **Grimoire** ou **Journal**, choisir **Tourner la page**. Sur les écrans 02, 03, 16, 17, 19, 20 et 21, choisir **Faire tourner le personnage**. La rotation demande un modèle vérifié. Le feuilletage demande les illustrations du livre.

Le moteur calcule douze vues de 800 × 450 à la demande. **Pause** arrête le mouvement. Déplacer le curseur pour inspecter les images, puis choisir **Lire** ou **Rejouer**. **Fermer l’animation** rétablit les cibles de l’éditeur. Pour modifier la disposition, revenir à l’édition et relancer l’animation. Ces commandes ne changent ni la page de quête ni l’orientation du personnage dans la partie.

### Comparer deux états du menu principal

Sur la planche 15, activer **Vue joueur**. Sans **Partie à reprendre**, le menu met en avant **Jouer en solo**. Cocher la case pour afficher **Reprendre** et observer les autres actions se décaler. Cette simulation ne lit aucune sauvegarde. Le Studio reprend le titre et les images du projet, et compose le menu sur une surface de référence de 1 920 × 1 080. Vérifier les retours à la ligne et le démarrage effectif dans le lanceur.

### Détail des jauges

Sur la planche 03, chercher « Contour », « Remplissage », « Valeur actuelle » ou « Maximum ». Les textes numériques du panneau de caractéristiques se règlent indépendamment de ceux du bandeau sous le portrait. Les groupes de valeurs déplacent ensemble le nombre courant, la barre oblique et le maximum. Un changement de couleur appliqué à un enfant reste prioritaire sur celui du groupe.

### Personnaliser un écran

Choisissez une planche puis cliquez sur un élément. Le panneau de droite adapte les commandes à la sélection. Si un élément est masqué, retrouvez-le dans la liste.

1. Dépliez **Ajouter un élément** pour créer un texte ou importer une image PNG, JPEG ou WebP. **Remplacer l’image** modifie une illustration compatible sur place. Gardez votre original, le Studio intègre une copie optimisée de 512 pixels au maximum. Utilisez des images dont vous avez les droits.
2. Sur un texte, choisissez **Police** puis **Corps**. Si vous modifiez un libellé, vérifiez aussi la place disponible pour les textes longs.
3. Sélectionnez le contour du sac. Dans **Angles et bordures**, ajustez la visibilité de chaque coin ou côté entre 0 et 100 %. **Rétablir le cadre** réinitialise les huit valeurs.
4. Pour reprendre un texte personnalisé ou une image importée, choisissez **Dupliquer en élément libre**. La copie est décorative. Vous pouvez la masquer ou la supprimer sans toucher à la commande du jeu. Chaque écran accepte jusqu’à 64 ajouts.
5. Pour déplacer un texte avec une illustration, choisissez **Créer un groupe** sur le premier puis **Rejoindre le groupe** sur la seconde. Déplacez un des deux. **Quitter le groupe** libère la sélection. **Dissocier le groupe** libère tous ses membres en conservant leurs positions.
6. Dans **Animation et survol**, réglez le mouvement et la durée du cycle. Les commandes compatibles proposent aussi une teinte au passage du pointeur.
7. Sur les planches 02, 03, 16, 17, 19, 20 et 21, sélectionnez le portrait 3D. Réglez l’angle, l’inclinaison, le zoom, l’éclairage et la vitesse de rotation du personnage.

Vérifiez le **Rendu du jeu**, puis choisissez **Examiner l’interface**, appliquez les retouches et enregistrez la carte. Vérifiez le menu principal dans le lanceur et les états conditionnels en partie.

### Tidewater privé 1.2.13 · résultat du 30 décembre 2026

Le Studio propose 2 368 sélections sur les 34 planches et les pages de réglages, dont 2 ajouts dans le sac. L’illustration du port et le texte « Tidewater » sont liés pour le déplacement. Leurs tailles, opacités et animations restent individuelles. Ces réglages ont été retrouvés après réouverture et export privé. Le [bilan de clôture](../../planning/RESPONSABILITES_TIDEWATER.md#cloture-g8b) détaille les limites des essais.

### Retoucher un élément existant

Dans **Rendu du jeu**, cliquez sur le titre du sac ou le médaillon du marchand. Le panneau de droite donne accès aux propriétés applicables. Les éléments momentanément absents de la scène restent accessibles dans le plan quand ils y sont répertoriés.

- **Rotation** et **Opacité** règlent l’inclinaison et la transparence. L’opacité minimale est de 10 %.
- **Corps** change la taille des caractères indépendamment de la boîte de texte. **Ombre du texte** renforce le contraste.
- **Libellé personnalisé** remplace un intitulé fixe dans toutes les langues. Effacez le champ pour revenir au texte du jeu. Les valeurs de la partie restent dynamiques.
- Pour une icône compatible, choisissez une des 16 vignettes ou un des 16 symboles du menu. **Icône d’origine** annule uniquement cette substitution.
- **Copier le style**, puis **Coller le style complet** réutilise taille, teinte, rotation, opacité, corps et ombre. La position, le plan, le texte et l’image propres à la cible sont conservés.

### Contrôle antérieur de Tidewater 1.2.11

Le 30 décembre 2026, les 34 écrans proposent 2 278 sélections en comptant les pages de réglages. Sur **Menu principal**, choisir l’action pour déplacer le bouton entier, ou rechercher « Icône » ou « Texte » pour ajuster un seul composant. Cocher **Partie à reprendre** pour voir la commande correspondante. Le libellé suit la langue du lanceur. La teinte, la taille et la position se règlent dans le Studio.

Sur **Inventaire**, chercher « Balance », « Quantité transportée » ou « Capacité maximale ». Le filet du sac se redimensionne indépendamment. Les six premières lignes des livres et du détail d’un objet sont réglables séparément, la dernière conservant le texte restant. Pour **Commerce**, choisir le médaillon ou le filet du marchand ou du sac. Les exemples du plan et les valeurs réelles de la partie peuvent différer.

### Contrôle antérieur de Tidewater 1.2.10

Le 29 décembre 2026, le Studio a ouvert les 34 écrans. Les quatre aperçus animés concernent l’inventaire, la fiche du personnage, le grimoire et le journal. Le moteur fournit aussi un rendu fixe pour ces écrans. Le menu principal utilise la simulation décrite ci-dessus.

Les retouches de couleur et de taille des valeurs courantes ont été relues après réouverture. Les maximums et les positions de groupe ont conservé leurs réglages. La fiche du jeu installé a été inspectée en 1080p, 1440p et 4K. Sur **Apparence**, le texte récupère désormais la place du portrait quand le modèle manque. Voir le [bilan détaillé et les contrôles restants](../../planning/RESPONSABILITES_TIDEWATER.md#avancement-studio).

### Contrôle antérieur de Tidewater 1.2.8

Le 29 décembre 2026, le Studio a ouvert les 34 planches. Les vues initiales comptaient 1 893 éléments sélectionnables au total. Les six autres pages de réglages ajoutaient 172 clés distinctes. Les séries suivantes et les états conditionnels peuvent modifier ce décompte. Le contrôle a parcouru les listes et vérifié la sélection de l’illustration du journal dans le rendu du moteur. Il ne valide pas individuellement chaque modification possible.

Après enregistrement et réouverture, les deux filets du journal conservaient leur largeur de 89 % et deux valeurs de la fiche personnage leur décalage horizontal de −4 millièmes. Dans le module installé, le journal a été contrôlé en 1080p, la fiche en 1440p et le sac en 2160p sur Radeon RX 7800 XT. Le rendu fixe du Studio ne reproduit pas le survol, le focus ni le décor de la partie. L’étape **Apparence** peut réserver un espace vide au modèle. Les écrans sans quête, discussion ou échange actif montrent seulement les éléments disponibles au départ.

### Limites du plan

Le plan 16∶9 représente les éléments proposés par le Studio. Le jeu adapte les dimensions et le contenu à la partie. Certains textes et décors restent groupés. Le moteur définit la géométrie des pages et les animations. Déplacer une case ou un choix ne crée aucun objet ni aucune action. Les règles de la carte et la situation du joueur déterminent les choix disponibles.

La rubrique **Exploration** règle la palette et le contenu du bandeau. Le fond du menu principal relève de la présentation du jeu.

## Direction retenue

Conserver les trente-quatre références pour la réalisation. Laiton patiné, bleu nuit, turquoise, rose des vents, portraits naturalistes et illustrations marines sur parchemin.

## Échelle PC

Les cinq premières vues sont trop agrandies. Prendre le journal comme repère de densité pour les menus sur ordinateur. Garder une navigation fine, des commandes compactes et le monde visible autour des fenêtres. Adapter la largeur au contenu. Vérifier la lisibilité à 1080p, 1440p et 2160p.

- [01-exploration](01-exploration.png)
- [02-inventaire](02-inventaire.png)
- [03-personnage](03-personnage.png)
- [04-techniques](04-techniques.png)
- [05-grimoire](05-grimoire.png)
- [06-journal](06-journal.png)
- [07-carte-du-monde](07-carte-du-monde.png)
- [08-dialogue-exploration](08-dialogue-exploration.png)
- [09-commerce](09-commerce-grille.png)
- [10-artisanat](10-artisanat.png)
- [11-alchimie](11-alchimie.png)
- [12-menu-pause](12-menu-pause.png)
- [13-sauvegardes](13-sauvegardes.png)
- [14-parametres](14-parametres.png)
- [15-menu-principal](15-menu-principal.png)
- [16-creation-personnage](16-creation-personnage.png)
- [17-creation-competences](17-creation-competences.png)
- [18-catalogue-competences](18-catalogue-competences.png)
- [19-talent-initial](19-talent-initial.png)
- [20-apparence](20-apparence.png)
- [21-finalisation](21-finalisation.png)
- [22-catalogue-talents](22-catalogue-talents.png)
- [23-progression-personnage](23-progression-personnage.png)
- [24-groupe-compagnons](24-groupe-compagnons.png)
- [25-ordres-tactiques](25-ordres-tactiques.png)
- [26-relations-compagnons](26-relations-compagnons.png)
- [27-combat-ciblage](27-combat-ciblage.png)
- [28-fouille-cadavre](28-fouille-cadavre.png)
- [29-butin-coffre](29-butin-coffre.png)
- [30-echange-proposition](30-echange-proposition.png)
- [31-echange-reception](31-echange-reception.png)
- [32-repos-campement](32-repos-campement.png)
- [33-secours-mort-resurrection](33-secours-mort-resurrection.png)
- [34-reputation-factions](34-reputation-factions.png)

La carte reprend le village, la forêt, le poste de danger et la quête « Rapporter le Sceau ». La géographie et les itinéraires sont illustratifs.

## Dialogue en exploration

Conserver la caméra, le zoom et toute l’interface de jeu. Seul le panneau de texte apparaît avec le nom du PNJ, sa réplique et les réponses. Le placement en bas à gauche est proposé pour dégager le centre. La première vue cinématique est écartée.

Le dialogue reprend la réplique de l’intendant et « J’accepte. » de la quête du Sceau. « Je dois y réfléchir. » est une proposition pour différer la décision.

## Commerce

Commerce sans changement de caméra. Remplacer les listes par deux grilles de 6 × 5 cases avec des filtres indépendants (Tout, Armes, Armures, Potions, Divers). Afficher les prix du marchand et les quantités du sac. Prévoir un tri par nom ou prix. La maquette montre un regroupement par famille malgré le libellé de tri par prix. Le marchand à gauche et le sac à droite laissent le centre libre. Les panneaux masquent temporairement les compagnons et le suivi de quête. Les articles, la monnaie et les prix sont illustratifs.

## Artisanat

La grille de projets et la fiche de fabrication conservent la caméra d’exploration. Le [manuel du joueur](../OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#artisanat) définit les propriétés, matériaux, outils ou postes, le temps et la compétence, avec un seuil indicatif de 18 pour un objet courant. La zone installée ne fournit aucune recette. La lanterne, les quantités disponibles et requises, la durée et les autres projets illustrent la proposition.

## Alchimie

La maquette distingue les formules connues, l’extraction et l’expérimentation. Selon le [manuel du joueur](../OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md), stabiliser une préparation connue relève de la difficulté 18. Une potion courante ajoute à titre indicatif 20 points de toxicité temporaire à la consommation. La recette de soin, les ingrédients, l’alambic et les dix minutes de préparation sont illustratifs.

## Menu Échap, sauvegardes et paramètres

Le menu latéral laisse le personnage visible. La fenêtre de sauvegarde distingue les nouvelles parties sauvegardées des emplacements existants. Prévoir une confirmation avant remplacement. Les paramètres regroupent les réglages par catégorie. Les miniatures, les parties et les valeurs affichées sont illustratives. Ces maquettes ne valident pas les fonctions en jeu.

## Menu principal au lancement

Le menu occupe le tiers gauche et laisse le port visible. La maquette illustre une reprise avec « Continuer » sélectionné. Proposition pour le premier lancement sans sauvegarde disponible : masquer « Continuer » et sélectionner « Nouvelle partie ».

## Création du personnage

Après « Nouvelle partie », regrouper identité, origine et attributs sur le premier écran. Le [manuel du joueur](../OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md) prévoit 40 points répartis entre sept attributs de 3 à 8 à la création. La batellerie, le contact et la boussole illustrent une origine possible. Proposer ensuite les compétences, le talent initial puis la finalisation avec apparence, histoire et équipement. Ces choix ne verrouillent aucune classe.

À la deuxième étape, les deux listes montrent les douze compétences retenues sur 42. Maëlys place son bonus de 5 en Tir pour atteindre 15. Souffle de visée est acquis dès 10 en Tir. La sélection est illustrative et librement modifiable.

La troisième étape montre le talent Tir en déplacement au rang I. Maëlys remplit la condition de Dextérité (7 pour 4), mais il lui manque 10 en Tir (15 pour 25). Le report du choix avec conservation du point est une proposition à valider.

La quatrième étape comporte deux vues. Apparence propose un portrait et une vue en pied. Récapitulatif permet de revoir le personnage équipé et de corriger son histoire avant le départ. Les options physiques, la disparition du bac et les objets de Maëlys sont des exemples. Le point conservé illustre le report proposé à l’étape 3.

Depuis « Voir les 100 talents » à l’étape 3, le catalogue permet de consulter les dix domaines. La maquette montre les dix talents du combat à distance. Consulter un rang verrouillé laisse le point disponible.

## Progression en jeu

Dans Personnage → Progression, les jalons déterminent le niveau global et les traces font progresser la compétence choisie. Exemple illustratif du profil standard du manuel, sans présumer de son activation dans Tidewater. Maëlys attend une épreuve de difficulté 18 pour franchir le palier 25 en Tir.

## Groupe et compagnons

La vue Groupe → Compagnons montre les quatre membres actifs. Sélectionner un portrait donne accès aux consignes, à la doctrine, à l’équipement et aux ordres rapides. Borin, Élyne et Kaël illustrent des rôles évolutifs. Les onglets Ordres et Relations sont proposés pour les détails tactiques et narratifs.

Dans Groupe → Ordres, la file de Borin contient trois ordres. Le trajet vers le levier, les 6 m, les 4 points d’Endurance et les 3 secondes sont illustratifs. Le profil de référence solo fixe la vitesse à 15 % et dépense 20 points de Concentration par seconde réelle. Le trajet reste une estimation fondée sur les dangers perçus.

Dans Groupe → Relations, la maquette illustre ce que Borin pense d’Élyne. Les sept dimensions reprennent le manuel du joueur. Les valeurs, les personnages et le sauvetage sont des exemples. Inverser le point de vue et consulter les souvenirs sont des interactions proposées.

## Combat et ciblage

Conserver la vue d’exploration et superposer les repères de cible sans ouvrir de panneau. L’anneau et le chevron distinguent le Gardien de la forêt du second adversaire illustratif. Le suivi de quête s’efface provisoirement dans cette proposition. Le clic et la molette sont des commandes proposées. Les valeurs illustrent un coup de base du profil installé, avec 20 dégâts et 5 points d’Endurance dépensés.

## Fouille et butin

Conserver la caméra et le panneau compact en surimpression. Dans cet exemple, prendre les sept unités sur le Gardien remplit le sac de 12 à 19 sur 24. Le coffre contient onze unités. Il reste cinq places et Maëlys en sélectionne deux. La clé, le contenu et la scène sont illustratifs. Masquer en réalisation l’aide « Changer de cible » résiduelle de la vue 28 pendant la fouille.

## Commerce entre joueurs

Deux points de vue sur une seule offre, en surimpression. Maëlys propose deux potions contre six pièces. Ronan voit le solde prévu avant acceptation (14 − 6 = 8). Les objets, prix et stocks sont illustratifs. Le moteur compte la monnaie comme un objet. Adapter les quantités à la capacité du profil actif et masquer le don si le prix impose une contrepartie.

## Repos et campement

Avant confirmation, présenter la durée, le lieu, les risques connus et la récupération prévue du groupe. La scène illustre un repos long de 22 h à 6 h. La blessure grave non traitée de Borin limite sa vitalité à 70 %. Le bouton de soins propose de choisir un traitement disponible.

## Secours, mort et résurrection

La planche illustre trois états alternatifs du panneau en surimpression. En jeu, afficher seulement celui qui correspond à la situation, sur la vue courante du joueur. Aucun décor imposé, changement de caméra, zoom ou filtre de scène. Le lieu de retour et les 30 points de Vitalité sont un exemple de configuration facultative, distinct des 15 points après secours.

## Réputation et factions

Le panneau se superpose à la vue courante du joueur. Les cinq axes du manuel restent indépendants. La fiche de la Guilde des bateliers illustre la différence entre les valeurs actuelles et les variations dues au dernier événement. Les factions, emblèmes, scores et événements sont fictifs. Le suivi par étoile est un favori personnel sans effet sur les relations.
