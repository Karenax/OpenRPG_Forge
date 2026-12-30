# ADR-0098 · Interfaces de jeu et état de partie

Décision du 29 décembre 2026. [Gate 8 bis close avec réserves](../planning/RESPONSABILITES_TIDEWATER.md#cloture-g8b) le 30 décembre. Le [format des retouches](ADR-0099-style-elements-interface.md) complète cette décision.

## Décision de conception

Les vues du jeu lisent la session active. Les commandes de jeu passent par le domaine commun. Les cibles sont identifiées par leur identité de domaine, jamais par leur rang dans une liste. Une vue ne peut valider un transfert, une dépense ou une action à la place du domaine. Le jeu en réseau garde l’autorité du serveur.

La configuration facultative de l’interface de zone, version 1, porte palette, raccourcis, repères, classification des capacités et attaches visuelles. Les modèles réutilisent les ressources déjà admises. Une pièce portée est une représentation sans nouvelle identité physique. La caméra d’inspection travaille sur une couche isolée. Le choix d’un écran ne doit pas recadrer le monde.

Les raccourcis personnels, la quête suivie et les factions suivies sont enregistrés séparément par module, zone et acteur dans le stockage local du joueur. Leur perte ne retire aucun droit. Les cartes configurées enregistrent les lieux découverts à partir des positions physiques acceptées. Sans configuration, la carte conserve la découverte en mémoire pour la session. Ils ne sont jamais déduits d’un objectif non révélé.

Le profil de réputation publique v1 définit cinq axes facultatifs. Une valeur absente reste inconnue. Les opinions historiques des témoins gardent leur sens et continuent de gouverner la poursuite. Les variations publiques proviennent des reçus d’agression observée. Le couple séquence et faction identifie le signalement. L’horloge de simulation détermine sa visibilité. Le profil de présentation ne réécrit aucun reçu. Une modification de ce profil peut changer la projection de faits passés.

Le nombre facultatif de sorts préparés et leur liste éligible entrent dans l’identité fonctionnelle. Les choix se reconstruisent à partir des commandes de préparation acceptées. Une affectation à une touche ne prépare aucun sort.

La création et la progression, les recettes et les stocks, les ordres et le secours ont des conséquences persistantes. Leurs données appartiennent aux règles et à la partie. Le brouillon de création, le devis et la sélection locale n’accordent rien. Une recette peut remplacer une référence usée par une autre ou produire une référence de qualité différente. Les piles ordinaires restent homogènes.

## Conséquences

Un projet sans nouvelle règle doit conserver son comportement. Les champs facultatifs absents et les collections vides destinées à l’extension doivent préserver la lecture des données existantes. La visibilité des écrans et le style n’ont aucune incidence sur les droits du joueur. Les mutations auteur utilisent les commandes de prévisualisation et l’historique existants.

Le produit garde les emplacements du jeu et la protection des écritures existantes. Aucun duplicata du jeu ni aucune copie exécutable de secours ne sont créés pour ces interfaces.

Le format de sauvegarde 13 identifie les projets qui activent l’interface avec découverte persistante, la création de personnage, l’atelier, le camp, les secours, le recrutement ou les relations de groupe. La version 12 reste associée aux gestes de porte sans ces extensions. Le lecteur vérifie la version attendue selon le document admis avant la reprise.

## État de la vérification à la clôture

Le [bilan des six lots](../planning/RESPONSABILITES_TIDEWATER.md#criteres-g8b) distingue les contrôles effectués et les réserves acceptées. Il couvre notamment l’export privé 1.2.13 et la réapplication de six retouches sur un second module en mémoire. Les parcours complets sur les deux installations et la reconnexion en cours d’échange restent à vérifier.

## Présentation et feuilletage · 29 décembre 2026

Le champ facultatif `screens` de `GameInterface` associe les numéros stables 1 à 34 au titre, à l’accent, à la largeur et à la visibilité des ornements. Une table vide est omise pour conserver la représentation des documents antérieurs. Ces choix restent hors de l’identité fonctionnelle des sauvegardes. Le menu principal lit l’écran 15 de la zone d’entrée après admission du module. Les commandes de l’éditeur suivent la révision, le brouillon, l’aperçu et l’historique existants.

Le journal et le grimoire conservent les textes et boutons natifs. Le feuilletage emploie une feuille maillée sur la couche 27, une caméra hors écran et le temps réel. L’inspection du personnage et celle des objets conservent les couches 28 et 29. Le réglage joueur de réduction des mouvements court-circuite l’animation. Les illustrations embarquées sont décrites par le [manifeste](../../crates/forge_engine/src/native_gameplay/presentation/illustrations.json). Leur diffusion externe reste à examiner. Aucune maquette avec des données fictives n’est utilisée comme écran du jeu.

## Aperçu des interfaces dans le Studio

Chaque élément porte une clé de présentation dans sa planche. Ses réglages facultatifs versionnés conservent le décalage en millièmes de la vue, les deux facteurs de taille, la teinte et le plan local. Les lignes répétées sont liées à leur emplacement. Le moteur garde les identités de jeu et les actions. Une planche sans retouche conserve les valeurs natives.

Le plan de travail permet de sélectionner les éléments absents de la situation courante. Pour les pages du moteur, la commande locale de lecture `preview_interface` associe le brouillon validé à la carte active puis appelle le moteur du kit vérifié, sans accepter de chemin de la WebView. Le processus temporaire n’ouvre aucune sauvegarde. Il renvoie une image RGBA et la géométrie des éléments visibles. Le Studio ignore les réponses périmées et ne conserve aucune image dans les données du jeu. Le menu du lanceur reste sous la responsabilité de sa présentation HTML.

Pour les portraits des écrans 02, 03, 16, 17, 19, 20 et 21 et les livres des écrans 05 et 06, la demande explicite d’animation réserve la série interne `65535`. Les autres séries restent bornées de 0 à 63. Le même processus dessine les images avec les caméras du portrait et la feuille maillée du jeu. Il renvoie douze images RGBA de 800 × 450 disposées sur quatre colonnes et trois lignes, sans cibles de sélection. Le pont contrôle la longueur attendue selon la demande. Lecture et déplacement dans la séquence restent locaux au Studio, sans démarrer d’autre processus. Le choix de simuler une partie à reprendre dans le menu 15 reste local à la vue.
