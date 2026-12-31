# N25 · Inventaire de l’éditeur avant remplacement

**30 décembre 2026 · Branche Rust · Base `d4db01d6` avec modifications locales**
[Tableau filtrable](INVENTAIRE_STUDIO_N25.csv) · [Plan N25 à N40](REMPLACEMENT_STUDIO.md) · [Contrôles par écran](REMPLACEMENT_STUDIO.md#ecrans)

**Relevé statique effectué. La parité reste à démontrer.** Le Studio sait déjà éditer simultanément des données de monde, de règles et de présentation dans une même carte. Le risque majeur est qu’une opération 3D remplace les corrections d’une autre spécialité. Préserver en priorité le document partagé, les brouillons et les commandes de l’éditeur d’interfaces. Aucun accès ne peut être retiré sur la seule foi de cet inventaire.

## Mode d’emploi

1. Trouver ci-dessous le parcours, son contexte et le résultat à préserver. Les numéros N désignent les lots de destination proposés. Les codes en début de ligne identifient les parcours de cette édition.
2. Filtrer le CSV (UTF-8, séparateur point-virgule) par **Domaine**, **Contexte**, **Type** ou **Source**. Les lignes `Montage` indiquent où rechercher l’appel d’un composant. Les lignes `Composant` indiquent sa définition. Un nom calculé ou une boucle peut produire plusieurs commandes visibles. Pour un élément sans libellé fixe, partir du contexte et de la ligne.
3. Pour chaque changement d’accès, consigner dans **Parité** le profil et l’accès cible vérifié, puis dans **Preuve** la révision, le résultat, le refus attendu et le lien utile. Garder les identifiants en cas de renommage. Les cibles calculées par fichier sont des propositions de tri à affiner au niveau de l’action.
4. Si un accès n’apparaît pas, distinguer module absent, document historique, fonction masquée par le profil, sélection requise, essai en cours, mode technique et véritable omission. Conserver les lignes non résolues. Une autorisation native ne prouve pas qu’un bouton est accessible.

| Périmètre du relevé | Entrées | Ce qu’on peut en déduire |
|---|---:|---|
| Studio Rust | 2 730 | Déclarations, usages, gestes et commandes, dont 227 composants, 312 montages repérés, 24 points d’entrée Tauri et 34 écrans. |
| Contrats de projet et de jeu hors application | 118 | Variantes de requêtes, actions et pouvoirs d’édition à rapprocher des accès utilisateur. |
| Vue locale Vulkan et retour | 229 | Éléments des fragments HTML, écouteurs et libellés de retour. Garder les outils propres à N24 pendant la convergence. |
| Références du [registre Forge](ACTIONS_FORGE.md) | 202 | Exigences et critères d’origine. Certaines concernent uniquement le moteur ou la livraison. |
| **Total** | **3 279** | **Repères de migration. Plusieurs lignes contribuent à une même fonction.** |

### Cinq composants sans appel retrouvé

Le filtre **Constat → Définition sans appel repéré** isole 54 entrées dans cinq fichiers. Leurs noms apparaissent uniquement à la définition dans les sources Rust du Studio. Ils restent à examiner, sans supposer que leurs commandes sont accessibles ou qu’il faut restaurer une ancienne présentation.

| Définition | Traitement proposé |
|---|---|
| [ZoneChooser](../../apps/forge_studio/src/authoring_catalog.rs) | Comparer l’ancien choix des zones aux sélecteurs de module et de carte, y compris les explications des indisponibilités. |
| [CreationControls du terrain](../../apps/forge_studio/src/authoring_controls/creation.rs) et [CreationControls du module](../../apps/forge_studio/src/workspace_controls/creation.rs) | Comparer les réglages de création avec [CreateControls](../../apps/forge_studio/src/workspace_controls/create.rs), appelé par le panneau Modules. Conserver toute option utile sans dupliquer l’ancien formulaire. |
| [ZoneInformation](../../apps/forge_studio/src/authoring_zone_information.rs) | Retrouver l’information utilisateur et distinguer les identités réservées au diagnostic. |
| [AdoptionControls](../../apps/forge_studio/src/workspace_controls/adoption.rs) | L’hôte connaît l’adoption. Vérifier le parcours disponible pour une zone indépendante avant de conclure à son remplacement. |

Les 222 autres définitions ont une correspondance de nom dans les montages détectés. Ce rapprochement ne démontre ni l’activation du composant dans le build courant ni sa visibilité dans chaque profil.

## Cadre, documents et clavier · N26, N28

Sources principales [barre et onglets](../../apps/forge_studio/src/authoring_controls.rs), [raccourcis](../../apps/forge_studio/src/editor_shortcut.rs), [atelier](../../apps/forge_studio/src/atelier_protocol.rs), [documents](../../apps/forge_studio/src/authoring_documents.rs).

| ID | Accès et condition | Fonctions à conserver et vérification décisive |
|---|---|---|
| C01 | Sans carte | Ouvrir Modules ou Départ & suivi, choisir une carte, accéder aux éléments de suivi disponibles. Les outils de carte ne doivent pas agir sur une sélection précédente. |
| C02 | Ctrl+Maj+1 à 8 | Dans l’ordre, Modules, Terrain, Nature, Chemins, Eau, Objets, Construire, Départ & suivi. Respecter les touches physiques sur AZERTY, le focus et la position de défilement. |
| C03 | Projet → Créer et raconter | Accès directs aux personnages et objets RPG, dialogues, quêtes et journal, scripts, assistant. Garder les cinq documents Carte, Jeu, Dialogue, Quête et Script, leurs liens et Ctrl+Maj+0 pour revenir à la carte. |
| C04 | Scène, carte, repères PNJ | Afficher ou masquer les repères, rechercher, filtrer, paginer, sélectionner, cadrer et rejoindre la fiche du même objet ou personnage depuis l’arbre et la carte. Ne pas confondre deux occurrences d’un modèle. |
| C05 | Panneaux et atelier secondaire | Ancrer, modifier les dimensions, libérer la carte, ouvrir et rapatrier l’atelier. Synchroniser sélection, rubrique, catalogue, brouillon de transformation et reprise après fermeture sur la bonne révision. |
| C06 | Aperçu en attente | Examiner la différence, appliquer avec Ctrl+Entrée ou abandonner. Échap respecte d’abord la boîte de dialogue, la liste et le geste local. Ne jamais appliquer implicitement au changement de rubrique. |
| C07 | Historique | Ctrl+Z, Ctrl+Y ou Ctrl+Maj+Z, examen puis confirmation selon le document. Distinguer annulation de texte, terrain, zone et module. Parcourir les opérations récentes et anciennes, identité de commande et journal d’événements. |
| C08 | Ctrl+S, fermeture | Sauvegarder explicitement, détecter les champs encore en brouillon, reprendre ou abandonner explicitement, distinguer une erreur de lecture d’une carte propre. Fermer aussi l’atelier lié sans perte. |
| C09 | Vue de carte | Déplacement par flèches et boutons, modificateur Maj, glissement milieu/droit, molette, +/−, Origine, orientation, inclinaison, vue d’ensemble, boussole et coordonnées du point. Suspendre la brosse pendant la navigation. |

## Projet, module et carte · N28–29

Sources [navigation](../../apps/forge_studio/src/workspace_controls.rs), [création](../../apps/forge_studio/src/workspace_controls/create.rs), [hôte](../../crates/forge_project/src/authoring/workspace.rs), [commandes de carte](../../crates/forge_project/src/authoring.rs).

| ID | Entrée | Fonctions et cas sensibles |
|---|---|---|
| P01 | Projets récents | Lister, examiner un dossier, ajouter, mémoriser le projet courant, rattacher après déplacement, choisir la prochaine ouverture. Conserver un brouillon plus récent. |
| P02 | Création | Initialiser l’espace de travail, créer projet et module, préparer une nouvelle carte extérieure, dimensions et identité, revoir, créer ou abandonner. Conserver les données de langue et de repli. |
| P03 | Sélecteurs de module et de carte | Ouvrir directement une zone gérée, acquérir les ressources et le terrain du module, vérifier leur identité, réessayer après échec, fermer et revenir. Bloquer les changements incompatibles pendant aperçu ou essai. |
| P04 | Import et adoption | Importer un paquet de module, distinguer zone indépendante et zone gérée, lister et examiner les candidats à l’adoption lorsque ce parcours est exposé. Préserver les accès spécialisés Aurora et leurs diagnostics séparément. |
| P05 | Configurer le jeu | Identité et présentation propres au jeu, images, options de création, règles et capacités disponibles. Abandonner une saisie sans changer les réglages acceptés. Revoir la présentation du lanceur. |
| P06 | Passages | Créer, examiner et retirer les liens entre cartes. Vérifier départ, destination, étage, orientation, trajet retour et arrivée bloquée. |
| P07 | Reprise après interruption | Examiner la version sur disque, la tentative interrompue et les brouillons locaux. Promouvoir la bonne version ou conserver la sauvegarde et archiver la tentative. Vérifier séparément zone et espace de travail. |
| P08 | Documents antérieurs | Ouvrir terrain historique et zone agrégée, examiner la migration, convertir explicitement, contrôler le journal et sa réduction avant enregistrement. Conserver l’original en cas d’erreur. |
| P09 | Source, révision, historique | Lire par blocs les sources de relief et de végétation, inspecter les identités, reprendre les retouches après régénération, résoudre les promotions ambiguës et annuler au bon niveau. |

## Monde, bibliothèque et objets · N27, N30–31

Sources [outils de zone](../../apps/forge_studio/src/authoring_zone.rs), [bibliothèque](../../apps/forge_studio/src/asset_library_ui.rs), [import](../../apps/forge_studio/src/asset_import_ui.rs), [manipulation](../../apps/forge_studio/src/authoring_assets/placement_controls.rs). Les outils disponibles varient selon terrain natif, zone importée, origine de l’objet et verrouillage.

| ID | Entrée | Fonctions et cas sensibles |
|---|---|---|
| M01 | Terrain → Sculpter | Lever, abaisser, aplatir, lisser, bruit et pente. Placer un point ou tracer avec la brosse, régler l’influence et quitter sans appliquer. Conserver relief calibré depuis un croquis et altitude de base. |
| M02 | Terrain → Peindre | Choisir le matériau, modifier localement les poids et surcharges, conserver les références de textures dérivées et les zones non visées. |
| M03 | Nature → recette | Préparer et générer, choisir les espèces, nommer, ordonner et régler les couches, densité, espacement, altitude et pente. Examiner la régénération avant validation. |
| M04 | Nature → retouches | Peindre ponctuellement, dessiner une clairière, verrouiller ou déverrouiller, restaurer la recette, gérer exclusions et instances promues. Inspecter provenance et identité. |
| M05 | Nature → plantes importées | Sélectionner la source, modifier un décalage, restaurer la source, placer une espèce du catalogue, déplacer, modifier l’apparence ou retirer une instance ajoutée. |
| M06 | Chemins | Dessiner par points ou à main levée, reprendre et terminer, ajouter ou corriger des points, translater le tracé entier, contrôler raccords et croisements, cadrer, verrouiller, supprimer. |
| M07 | Eau | Créer et choisir une rivière, modifier nom, source, protection, section, creusement et berges, placer, insérer et retirer des points, verrouiller et supprimer. Séparer teinte d’aperçu et modification persistante. |
| M08 | Construire | Créer une pièce, sélectionner, nommer, positionner, orienter, dimensionner, régler épaisseurs et porte, cadrer, aligner, dupliquer, verrouiller ou supprimer. Retrouver la bibliothèque des bâtiments importés. |
| M09 | Ambiance et physique | Matières, lumière, atmosphère, vent et collisions. Revoir les réglages acceptés sans confondre aperçu allégé, rendu final et diagnostics de qualité. |
| B01 | Collection locale | Importer, créer une variante, examiner, appliquer ou annuler l’import, actualiser, afficher une vignette, écouter, placer ou préparer un remplacement. Vérifier le refus d’un fichier invalide. |
| B02 | Bibliothèque et palette | Rechercher, affiner, paginer, inspecter la portée et l’emplacement, gérer l’absence de résultat. Consulter dimensions, passage, provenance, dépendances, métadonnées et attestations actuelles ou sauvegardées. |
| B03 | Fiche du modèle | Distinguer modèle du module, objet source et Vault. Vérifier la révision, afficher modèle et collision, inspecter physique, particules, démarrer ou arrêter l’émission. Préserver les aperçus spécialisés des graphes et décalcomanies. |
| B04 | Pose | Déposer depuis le catalogue, choisir dans la vue ou entrer des coordonnées, examiner l’orientation et le contact terrain, cadrer, dupliquer, verrouiller, déverrouiller ou supprimer. |
| B05 | Inspecteur | Axes X/Y/Z, déplacement local précis, rotation et pivot, échelle, poignées, magnétisme, options de l’instance. Vérifier un objet verrouillé et une référence sauvegardée. |
| B06 | Réemploi | Former une rangée sur un tracé, clôture ou mur. Comparer les révisions d’un modèle, remplacer la référence simple ou épinglée et préserver les autres exemplaires. |

## Jeu, narration et économie · N32–34

Accès par **Objets → Personnages, objets et objectifs**, par le sélecteur de tâches ou depuis les documents liés. Sources [éditeur](../../apps/forge_studio/src/authoring_gameplay/editor.rs), [navigation](../../apps/forge_studio/src/authoring_gameplay/navigation.rs), [règles](../../apps/forge_studio/src/authoring_gameplay/editor/creator_controls.rs), [temps et simulation](../../apps/forge_studio/src/authoring_gameplay/editor/temporal_controls.rs).

| ID | Entrée | Fonctions et cas sensibles |
|---|---|---|
| J01 | Activer le jeu et les surfaces d’auteur | Profil du module, identité, règles et historique. Vérifier les 14 variantes de `CreatorSurface` selon les capacités requises. Distinguer une surface désactivée d’un éditeur manquant. |
| J02 | Personnages, objets et lieux | Ajouter, choisir, nommer, positionner, rattacher une réplique, modifier puis supprimer avec contrôle des liens. Revenir d’une conversation à son personnage. |
| J03 | Corps, portes et mécanismes | Propriétés physiques, gestes de porte, contact, supports et charges. Afficher répliques, scripts et quêtes liés, remplacer une porte dans les conditions. Depuis la bibliothèque, comparer les ouvertures, vérifier la pièce posée, sélectionner l’obstacle. |
| J04 | Personnage et modèle partagé | Statistiques, patrouille, modèle depuis une occurrence, révision, propagation, liaison, dérogation locale, retour aux valeurs du modèle et suppression du modèle inutilisé. |
| J05 | Visuels des personnages et objets | Actualiser les modèles importés, inspecter isolément, associer, positionner, tourner, dimensionner, régler animations et repères de contact, retirer la liaison et revenir à la carte. |
| J06 | Création et évolution du joueur | Caractéristiques, origines, silhouettes, compétences, talents, apprentissage par quête, expérience et barème de progression, pénalité de précision en mouvement. |
| J07 | Capacités et effets | Créer, modifier, retirer une capacité inutilisée, préparer coûts et effets, affecter les acquisitions, définir conditions et effets temporaires, vérifier sur une partie temporaire. |
| J08 | Déplacements et groupe | Déplacement, navigation, suivi, rencontres planifiées et combat d’équipe. Vérifier les comportements observables en essai, y compris les refus. |
| J09 | Factions et réputation | Définir relations et appartenance, modifier ou supprimer une faction inutilisée, simuler une attaque, vérifier les conséquences locales, la réputation et les signalements. |
| J10 | Habitants | Fiche, souvenirs et métiers, simulation de trois échanges, lecture ou rejet d’un conseil, retrait et dépôt simulés. Séparer ces outils des développements futurs sur les mondes vivants. |
| R01 | Dialogue et variables | Nœuds, réplique, choix, entrée, conditions, liens et suppression. Revenir au choix ou à la réplique d’origine, modifier la valeur d’une variable, retrouver ses usages et vérifier la conversation. |
| R02 | Quêtes | Créer une quête de récupération, régler réponses, prérequis, solutions, flux, journal et objectifs. Parcourir ses liens, diagnostiquer et réparer localement. Conserver les retouches non concernées. |
| R03 | Scripts et permissions | Créer, modifier, supprimer, préparer, réordonner ou retirer une instruction et sa descendance. Relire le diagnostic et vérifier sur une nouvelle partie sans toucher aux parties existantes. |
| R04 | Horloge et événements | Activer le calendrier, régler l’horloge, définir les conditions et événements, contrôler les rencontres et effets programmés. |
| R05 | Cinématiques et audio | Créer, monter, réordonner, retirer des segments, gérer la fin de séquence. Actualiser les sons, lier et retirer voix, ambiances et effets. Préserver la distinction entre essai et progression de quête. |
| R06 | Brouillons de documents | Voir la version appliquée, reprendre le brouillon ou conserver la saisie, examiner une écriture interrompue, récupérer ou archiver une tentative, remplacer explicitement par la version appliquée. |
| E01 | Inventaire et équipement | Créer, modifier ou supprimer un objet inutilisé. Préserver caractéristiques, équipement, références visuelles, quantités et appartenance. |
| E02 | Conteneurs | Préparer ou retirer une pile, choisir le contenu initial et les filtres de dépôt. Vérifier une quantité invalide ou un objet incompatible. |
| E03 | Commerce et métiers | Offres, propriété, prix, ingrédients, recettes et résultats. Retrouver artisanat, réparation, récupération, extraction, alchimie et simulation sans effet sur la partie. |

## Interfaces du jeu · N26 dès le premier lot, N35 pour la parité

Ouvrir **Objets → Personnages, objets et objectifs → Interface en jeu**. Conserver la carte de départ comme référence du menu 15. Le [sélecteur de l’éditeur](../../apps/forge_studio/src/authoring_gameplay/editor/creator_controls/interface.rs) déclare les 34 écrans. Le CSV donne chaque numéro, son nom exact et sa ligne. Les [34 scénarios distinctifs](REMPLACEMENT_STUDIO.md#ecrans) et le [guide des manipulations](../design/tidewater/README.md#modifier-les-écrans-dans-le-studio) complètent ce relevé.

| ID | Sous-ensemble | À retrouver dans le nouvel accès Interfaces |
|---|---|---|
| I01 | Configuration de jeu | Bandeau d’exploration, palette, fiche, raccourcis du personnage, ciblage, apparence, silhouettes, modèles portés, attaches, cartes, étages, repères et sorts du grimoire. Préserver la séparation des préférences du joueur et des règles du jeu. |
| I02 | Présentation des écrans | Écran, page, série, titre, largeur générale, ornements, palette et teinte. Ne pas oublier les sept vues de préférences, la seconde série de l’inventaire et les deux états du menu principal. |
| I03 | Sélection | Plan, recherche, liste, clic dans le rendu du moteur, groupe et enfant. Sélectionner un élément recouvert ou conditionnel. Distinguer texte, valeur, maximum, barre, illustration, quantité, contour et remplissage. |
| I04 | Géométrie | Déplacement, Échap, flèches et Maj, décalages en millièmes, poignées, taille par axe, plan, rotation et opacité. Vérifier les zones cliquables après déplacement. |
| I05 | Style | Police, corps, ombre, libellé fixe, vignette, icône, teinte héritée, quatre angles et quatre côtés indépendants. Copier taille ou couleur entre écrans sans copier position ni action. |
| I06 | Éléments libres | Ajouter du texte, importer ou remplacer une image PNG, JPEG ou WebP, dupliquer en décoration, masquer, réafficher et supprimer. Conserver les octets intégrés sans dépendre d’un chemin de poste. |
| I07 | Groupes | Créer, rejoindre, déplacer ensemble, quitter, dissocier sans décalage. Vérifier séparément les dimensions et couleurs individuelles. |
| I08 | Mouvement et portrait | Survol, respiration, flottement, balancement, durée et amplitude. Angle, élévation, zoom, lumière et rotation sur 02, 03, 16, 17, 19, 20, 21. |
| I09 | Aperçus | Plan de travail, rendu du brouillon par le jeu, vue joueur, fond d’essai, changement de page, rotation, feuilletage, pause, curseur, reprise et fermeture. Garder la caméra du monde et les sauvegardes intactes. |
| I10 | Persistance | Réinitialiser la saisie, une propriété, un élément, une planche ou l’ensemble selon la portée. Examiner, appliquer, annuler, rétablir, sauvegarder et rouvrir. Préserver les versions v1–v3 et l’export vers jeu et lanceur. |

**Contrôle à réaliser en premier.** Modifier le sac 02, puis le relief en Vulkan. Annuler uniquement le relief et rouvrir en WebGPU. Vérifier les clés et valeurs du sac. Répéter en sens inverse avec le menu 15. Les [2 368 sélections historiques](RESPONSABILITES_TIDEWATER.md#avancement-studio) dépendent du contenu et des ajouts. Leur nombre ne prouve ni l’identité des éléments ni leur comportement.

## Assistant, essais et livraison · N36–38

Sources [assistant](../../apps/forge_studio/src/assistant_ui.rs), [MCP](../../apps/forge_studio/src/mcp_ui.rs), [essai](../../apps/forge_studio/src/authoring_native_game.rs), [export](../../apps/forge_studio/src/module_export_ui.rs), [modes techniques](../../apps/forge_studio/README.md).

| ID | Accès | Fonctions et limites à conserver |
|---|---|---|
| A01 | Objets → Assistant | Choisir le fournisseur, ajouter et tester un serveur local, vérifier la configuration sans envoi, tester la connexion, enregistrer et activer un profil, traiter son interruption. Pouvoir tout éditer sans fournisseur. |
| A02 | Demande | Choisir cibles et périmètre, examiner région, contexte, faits et données à envoyer, préparer, autoriser, générer, reprendre, interrompre ou annuler. Afficher le diagnostic de la tâche. |
| A03 | Revue | Rechercher les références en bibliothèque, comparer une substitution et ses dimensions, inspecter le diff et l’identité des données, appliquer uniquement les changements approuvés. Refuser une révision obsolète. |
| A04 | Aide locale et récupération | Recharger les faits d’une quête, ajouter ou retirer le contexte, situer la source, diagnostiquer sans écrire, examiner, appliquer ou abandonner la correction. Reprendre une demande ou une écriture interrompue. |
| A05 | Client MCP | Statut, périmètre, données exposées, autorisation, révocation, actualisation des propositions et application du seul diff approuvé. Vérifier qu’une autorisation révoquée est sans effet. |
| T01 | Départ & suivi | Choisir le point de départ dans la vue, reprendre les valeurs acceptées, modifier ou retirer le départ de zone. Préparer l’essai sur la bonne empreinte et distinguer départ temporaire et départ enregistré. |
| T02 | Jouer et revenir | Démarrer depuis le départ ou un point choisi, suivre le jeu natif, consulter diagnostics et bilan, arrêter et revenir à la carte. Distinguer chargement et sauvegarde de partie des sources gelées. |
| T03 | Export de module | Produire un paquet .orpmod, suivre, annuler, contrôler les ressources admises puis jouer l’export. Signaler une ressource manquante sans substitution implicite. |
| T04 | Export du jeu | Préparer le jeu et son lanceur, reprendre les images et le menu définis dans le projet, respecter les droits de redistribution, arrêter un travail et retrouver un export utilisable hors du checkout. |
| T05 | Diagnostics et outils conditionnels | Chargement et erreurs, projections, géométrie, collisions, qualité effective, végétation, eau, météo, mesures et mémoire GPU. Séparer aide d’auteur, profils de preuve, scènes Gate0, Visual Valley et WorldSketch, vues fixes, kit gouverné et sondes techniques. Préserver leurs accès autorisés sans exposer de diagnostic privé dans l’interface métier. |

## Fonctions supplémentaires de la vue Vulkan locale · N27–31

Ces fonctions complètent le relevé de l’éditeur historique. Leur disponibilité dans le [prototype N24](GATE10_PREPARATION.md) ne garantit pas leur retour intégral dans le document de projet.

| ID | Accès | Comportement à conserver |
|---|---|---|
| V01 | Vue Vulkan sur carte compatible, hors essai | Protéger les saisies, reprendre le brouillon de la révision, garder, rouvrir, quitter sans transmettre ou examiner dans le Studio. Vérifier la révision avant application et revenir à WebGPU après échec. |
| V02 | Espace 3D | Vol libre, vues, cadrage, zoom, panneaux redimensionnables, filtre, dossiers, rangement et dissolution, raccourcis personnalisés, conflits et réinitialisation. |
| V03 | Manipulation | Sélection multiple, poignées, pas, duplication par glissement, alignement, répartition, aimantation, matériaux par instance et restauration. Conserver dossiers et finitions actuellement locaux. |
| V04 | Placement | Bibliothèque, remplacement, verrouillage, définitions de préfabriqués, aperçu puis série en ligne ou cercle, chemin libre ou existant, annulation groupée. |
| V05 | Paysage et ouvrages | Sculpture, peinture et végétation, tracés, raccordements, rivières, plans d’eau libres, berges et ponts courbes. Repérer les ouvrages de base en lecture seule. |
| V06 | Simulation locale | Débit, crue, obstacles, courant, flottaison, nage dirigée, trajet de sortie sur terre et pont dans les deux sens. Garder la distinction entre simulation guidée et partie jouable. |
| V07 | Ambiance | Éclairage, heure, animation du ciel, retour à l’heure de la carte, application explicite, personnage animé, herbes et eau. Distinguer réglage auteur et effet calculé. |

## Périmètre, traçabilité et écarts ouverts

- Relevé du checkout commun, incluant les modifications non validées dans Git. Lecture des 349 sources Rust sous `apps/forge_studio/src`, de 28 fichiers Rust de contrats et de 16 fragments HTML distincts référencés par N2 hors ancienne page N1. La liste des 202 actions est traitée séparément. Les données de projet et le Vault sont inchangés.
- Repères de source issus des déclarations de composants, montages reconnaissables, balises et événements, variantes de protocoles, commandes Tauri, sélecteur d’écrans et raccourcis. Les extraits sont abrégés. La colonne de condition reprend les attributs locaux détectés, sans résoudre les conditions des parents. Les lots sont indicatifs. Une entrée dynamique ou une fonction technique peut être absente du parcours normal. Les références locales N24 dépendent du checkout de travail.
- Empreinte SHA-256 de la séquence de chemins et contenus normalisés parcourue hors registre des actions `6dd2804cff46b03a1683a438621677032ef76045700bb5db8c0be385ffa76046`. Les IDs F sont des repères de cet état, calculés sur la source, le type, le contexte et l’expression, avec un rang pour les doublons. Lors d’une évolution, rapprocher par sens et conserver le lien avec la ligne précédente.
- **Écarts à lever avant retrait.** Vérifier les accès selon le profil de règles et les documents anciens, la visibilité des parcours auxiliaires, les entrées générées à l’exécution, les menus et gestes natifs, la fermeture avec brouillon, l’aller-retour réel Tauri et les propriétés locales N24. Les lignes `Référence` conservent les critères du registre sans transformer les travaux prévus en fonctions livrées.
- Pour chaque tranche, vérifier d’abord les lignes touchées et leur retour au document. Refaire le rapprochement des accès ajoutés par l’autre chantier avant N39. Aucun changement de moteur par défaut, aucune suppression de WebGPU et aucune validation graphique ne découle de cet inventaire.
