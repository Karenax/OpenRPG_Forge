# Charte graphique du Studio Forge

**Proposition de refonte · 12 décembre 2026 · Éditeur de jeux de rôle**

Un auteur retouche la porte du gué, ouvre la conversation de Mara puis lance la partie. Il doit pouvoir dire à chaque étape quel document il édite, ce qu’il a sélectionné et ce qui sera enregistré. La coque reste reconnaissable pendant ce trajet. C’est le contenu du document central qui change.

Cette extension du système graphique Forge s’applique au Studio auteur. La charte globale documente notamment le bleu nuit de la coque de preuve Gate 0. Le Studio auteur emploie déjà une surface ivoire, de l’or et la pile Segoe UI. La proposition conserve cet héritage, réserve le bleu aux interactions et donne aux ressources du module une place permanente. Le projet de jeu conserve sa propre identité pour son launcher. [Charte globale](DESIGN_SYSTEME.md) · [Feuille de style actuelle du Studio auteur](../../apps/forge_studio/src/authoring_gold.css) · [Plan de refonte](PLAN_REFONTE_STUDIO_20261212.md) · [Planches de conception](PLANCHES_REFONTE_STUDIO_20261212.pdf)

## 1. Composer la fenêtre de travail

| Région | Contenu et rôle | Comportement |
|---|---|---|
| Barre de commandes | Nom du projet, Enregistrer, Annuler, Rétablir, Jouer, Exporter | Place stable pendant l’édition. Le menu Exporter nomme les sorties « Jeu avec son launcher » et « Module réutilisable » (.orpmod). Jouer ouvre le test du travail courant. L’état d’enregistrement reste lisible près du document. |
| Projet, à gauche | Arbre des modules, cartes et ressources d’auteur, recherche locale | Chaque entrée porte son nom et un pictogramme de type. Ouvrir une ressource la place dans la bande d’onglets. Un objet placé appartient à la liste de la carte. Depuis cet objet, « Ouvrir le modèle » donne accès à la ressource liée lorsque ce lien existe. |
| Document, au centre | Onglets nommés, carte 3D, dialogue, quête ou script | La carte est l’espace de travail initial lorsqu’elle est active. Un dialogue utilise toute la largeur du document. Le retour à la carte restaure caméra, outil, sélection et position de la palette. |
| Propriétés, à droite | Nom de la cible, portée « Cette instance » ou « Modèle », champs métier | La propriété courante est au-dessus des options avancées. Un lien de référence ouvre son document. L’inspecteur résume les conséquences d’une modification partagée avant son application. |
| Modèles, en bas | Palette de placement avec recherche, catégorie, source et état de disponibilité | Tiroir redimensionnable qui réserve sa propre hauteur. Chaque vignette porte un nom et un type. « Placer dans la zone » et le glisser-déposer préparent le même aperçu. La fiche du Vault garde la provenance, les droits et la qualification. |
| Bas de fenêtre | État bref et accès aux problèmes, à l’historique et aux tâches longues | Le détail du journal s’ouvre sur demande. Une erreur d’enregistrement reste visible dans la barre et dans le document affecté. Une erreur de champ reste près du champ. |

**Gabarits de travail**, en pixels CSS de la zone cliente. Les largeurs proposées représentent un point de départ pour les planches et les essais.

La [matrice commune de validation](../tooling/UX_UI_SYSTEM.md#résolutions-de-test-du-projet)
couvre le 1080p, le 1440p et la 4K UHD. À 1080p, garder accessibles
le retour à la carte, le premier choix du dialogue et la validation. À partir du 1080p,
attribuer en priorité la largeur supplémentaire à la scène. En 1440p et en 4K, contrôler
la longueur des lignes de texte et l’alignement des repères sur les personnages.
Les gabarits CSS ci-dessous décrivent la mise en page, notamment après zoom. La résolution physique minimale de test est 1920 × 1080.

| Surface | Projet / document / Propriétés | Hauteur utile et adaptation |
|---|---|---|
| 1600 × 900 | 252 / environ 1010 / 328 px, plus deux séparateurs | Barre 48 px, onglets 36 px, outils de carte 40 px, état 28 px. Palette de 172 à 216 px lorsqu’elle est ouverte. À 184 px, la vue centrale garde environ 564 px de hauteur. |
| 1366 × 768 | 216 / environ 846 / 296 px, plus séparateurs | Palette repliée après placement sur demande de l’auteur. Regrouper les réglages rares dans le menu du panneau. Enregistrer et Jouer gardent leurs libellés. |
| 1100 × 600, minimum natif actuel | 196 / environ 626 / 268 px, plus séparateurs | Palette initialement réduite à sa poignée nommée. Replier Projet ou Propriétés agrandit la carte. Les formulaires défilent dans leur panneau et la ligne de validation reste accessible. |
| Fort zoom et faible largeur CSS | Sous 900 px utiles, un seul panneau auxiliaire ouvert à la fois. Sous 700 px, Projet et Propriétés deviennent des vues appelées par des boutons nommés. | Restituer le focus au bouton de retour en fermant la vue. La barre passe sur deux lignes si nécessaire. Au zoom 200 %, l’auteur peut atteindre, lire et valider chaque champ. La carte et le graphe conservent leurs propres déplacements 2D. |

Les séparateurs visuels ont un trait de 1 px et une poignée clavier dotée d’un nom. Proposer des positions préréglées et « Rétablir la disposition ». Au second écran, la sélection, la cible de l’aperçu et sa révision restent partagées. Au débranchement, rapatrier le panneau dans la fenêtre principale et rendre le focus à la ressource active. Réserver les superpositions temporaires de la carte aux gestes en cours et à l’aide brève. [Configuration de la fenêtre native actuelle](../../apps/forge_studio/tauri.conf.json) · [Protocole des fenêtres d’atelier](ATELIER_WINDOW_PROTOCOL.md)

## 2. Couleurs et contrastes

Le fond ivoire appartient à l’outil. Les modèles et le jeu conservent leurs propres couleurs. Employer des aplats opaques derrière les libellés, notamment lorsque la scène contient du feuillage dense, de la neige ou une pièce sombre.

| Jeton CSS proposé | Couleur | Emploi |
|---|---|---|
| `--studio-surface` | `#F5F1E8` | Fond des panneaux, base de lecture |
| `--studio-paper` | `#FFFCF5` | Champs éditables et feuille narrative |
| `--studio-ink` | `#252B2B` | Texte courant, titres, pictogrammes |
| `--studio-ink-secondary` | `#515955` | Unités, chemin de ressource et texte secondaire |
| `--studio-action` | `#245572` | Action principale, repère de sélection, focus |
| `--studio-selection-fill` | `#DCEAF0` | Fond de ligne sélectionnée, accompagné d’un repère bleu |
| `--studio-bronze` | `#805A30` | Identité Forge et aperçu en attente, chacun avec son propre signe |
| `--studio-success` | `#276047` | Confirmation associée à une coche et à un libellé |
| `--studio-play` | `#276047` | Bouton Jouer dans la barre permanente. Son verbe distingue le lancement du jeu d’une confirmation d’enregistrement. |
| `--studio-error` | `#9D3932` | Erreur ou action destructive, avec libellé explicite |
| `--studio-boundary` | `#777E78` | Limite de champ, poignées et traits de graphe porteurs d’information |
| `--studio-divider` | `#D8D4CA` | Séparation décorative entre régions |
| `--studio-viewport-backdrop` | `#13232B` | Fond du viewport, cartouche opaque d’un repère superposé |

**Ratios calculés pour les aplats de la proposition.** Calcul sRGB avec linéarisation des canaux et luminance relative. Le rapport est `(L_claire + 0,05) / (L_sombre + 0,05)`. Les valeurs ci-dessous sont arrondies pour lecture. L’acceptation utilise la valeur non arrondie.

| Premier plan | Fond | Ratio | Usage vérifié sur cette paire |
|---|---|---:|---|
| Encre | Ivoire | 12,77∶1 | Texte principal |
| Encre secondaire | Ivoire | 6,40∶1 | Libellés secondaires, unités |
| Bleu | Ivoire | 7,12∶1 | Liens, focus et sélection |
| Blanc `#FFFFFF` | Bleu | 8,02∶1 | Libellé sur bouton principal |
| Bleu | Fond de sélection | 6,52∶1 | Trait latéral et texte d’une ligne sélectionnée |
| Bronze | Ivoire | 5,44∶1 | Texte d’aperçu en attente |
| Vert | Ivoire | 6,54∶1 | Texte de confirmation |
| Blanc `#FFFFFF` | Vert | 7,37∶1 | Libellé de la commande Jouer |
| Rouge | Ivoire | 6,08∶1 | Erreur explicite |
| Limite de champ | Ivoire / papier | 3,70∶1 / 4,07∶1 | Bord d’un champ ou poignée |
| Ivoire | Fond du viewport | 14,30∶1 | Légende sur cartouche opaque |

Le texte courant vise 4,5∶1 au minimum, le grand texte et les marques fonctionnelles 3∶1. La teinte claire de sélection ne contraste qu’à 1,09∶1 sur l’ivoire. Lui associer un trait bleu de 3 px et un changement de structure. Le séparateur décoratif contraste à 1,31∶1 sur l’ivoire et convient aux divisions visuelles. Utiliser la limite de champ pour une poignée ou une frontière indispensable. Les données de cette table portent sur les couleurs prescrites. Les états de la WebView, les cartes 3D et le contraste forcé font l’objet d’essais séparés. [W3C, contraste du texte](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html) · [W3C, contraste non textuel](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html)

## 3. Typographie, géométrie et icônes

| Élément | Spécification |
|---|---|
| Texte et contrôles | « Segoe UI Variable Text », « Segoe UI », system-ui, sans-serif. Corps 14/20 px. Libellé secondaire 12/18 px. Inscrire les textes longs à 16/24 px. Utiliser des unités relatives dans la mise en œuvre. |
| Titres | Document 20/28 px, sous-section 16/24 px, graisse 600. Appeler la ressource par son nom. Réserver Georgia ou Cambria au mot-symbole et à une ouverture éditoriale ponctuelle. |
| Mesures et script | Chiffres tabulaires pour X, Y, Z, degrés et durées. Utiliser Cascadia Mono, Consolas, monospace pour l’éditeur de script et le détail technique. Maintenir la taille de lecture du reste du document. |
| Espacement | Échelle 4, 8, 12, 16, 24 px. Espacer de 4 px un libellé de son champ, de 8 px les champs d’un groupe, de 16 px deux groupes. Tableau de propriétés avec colonne de valeurs alignée. |
| Cibles | Actions principales et mode tactile 44 px. Boutons ordinaires 40 px. Ligne d’arbre, rangée dense et outil secondaire 28–32 px, avec cible effective d’au moins 24 × 24 px et alternative clavier. |
| Formes | Angles de 4 px pour champs, boutons et sélections. Angles de 8 px pour panneaux flottants. Trait continu de 1 px pour les limites. Ombre légère réservée aux panneaux qui passent réellement devant le contenu. |
| Icônes | Famille linéaire cohérente, grille 20 × 20, trait environ 1,75 px. Les types combinent forme et nom, par exemple carte pliée, bulle de dialogue et page de quête. Les actions fréquentes gardent un verbe visible. Toute commande iconique possède un nom accessible. |

Pour les vignettes, présenter un aperçu du modèle quand il existe. À défaut, employer un pictogramme de catégorie accompagné du nom. Les icônes d’interface appartiennent à Forge. La silhouette d’un modèle, une capture de scène ou le logo d’un jeu gardent leur provenance.

## 4. Composants et états d’auteur

| Composant | Contrat de présentation et d’action |
|---|---|
| Onglet de document | Icône de type, nom, fermeture nommée. Onglet actif souligné. Signaler les modifications par un marqueur et le texte accessible « Modifications non enregistrées ». Deux noms identiques affichent leur module ou leur carte dans le chemin. |
| Arbre du projet | Branche repliée avec chevron. Le survol souligne la ligne, le clic sélectionne, Entrée ouvre ou active. Les flèches suivent les branches et la recherche conserve les ancêtres des résultats. Laisser un accès nommé à la liste des instances de la carte active. |
| Fiche de modèle | Aperçu, nom, source, compatibilité de placement. L’action « Placer dans la zone » est disponible sur une cible admissible. Pour une ressource documentaire, afficher la raison précise, par exemple « Modèle 3D requis pour le placement ». |
| Inspecteur | En-tête persistant avec cible et portée. Champs dimensionnés pour valeur et unité. L’avancé se déplie à la demande. Pour un choix multiple, distinguer « Plusieurs valeurs » d’un champ vide. Préserver les champs pendant une erreur ou une comparaison. |
| Document de dialogue | Ouvrir sur le plan lisible des répliques et choix. Proposer un graphe synchronisé. Chaque nœud indique locuteur et début éventuel. Les branches nomment le choix et la destination. Traits pleins pour progression, pointillés étiquetés pour conditions. Dans le plan, une action suit le lien et une action revient à la réplique précédente. |
| Quête, journal et script | Pour une quête, ordonner étapes, conditions et écritures du journal. Pour un script, afficher événement déclencheur, action et diagnostic rattaché à l’emplacement. Un lien « Ouvrir… » conduit à la porte, au personnage ou à la variable liée. |
| Assistant et revue | Le panneau rappelle la cible et la demande. Un diff présente avant/après, retouches préservées, objets ajoutés ou retirés et dépendances. Une proposition périmée offre une nouvelle revue. Les autorisations de partage et l’application sont deux décisions distinctes. |
| Export | En-tête « Jeu avec son launcher » ou « Module réutilisable ». Résumer le contenu et l’emplacement, les ressources manquantes et les droits à compléter. Chaque blocage mène à sa ressource. L’état terminé propose le résultat réellement produit. |

**Un clic de sélection n’engage aucune écriture.** Une édition passe de la saisie à l’aperçu, puis à l’application et à l’enregistrement. Distinguer visuellement la sélection persistante, l’outil actif et le focus clavier.

| Situation | Signal et formulation cible | Suite proposée |
|---|---|---|
| Vide | Une phrase liée à l’action, par exemple « Ce module ne contient aucune carte. » | « Créer une carte ». Une recherche vide propose « Effacer les filtres ». |
| Chargement | Nommer l’opération et le document. Afficher un pourcentage uniquement lorsqu’il est mesuré. | Laisser les autres espaces utilisables quand le service le permet. Annoncer la fin une fois. |
| Saisie locale | Point creux et « Brouillon » sur la ressource | Examiner les modifications. Au changement de document, conserver la saisie avec sa cible. |
| Aperçu | Contour discontinu, libellé « Aperçu », cible nommée et résumé | « Appliquer » ou « Abandonner l’aperçu ». Le changement de sélection conserve la cible de l’aperçu. |
| Appliqué | Point plein et « Modifications non enregistrées » | « Enregistrer ». Présenter la portée exacte de l’écriture. |
| Enregistré | Coche et « Enregistré » après confirmation de l’hôte | Garder le message bref. Distinguer les éventuels brouillons de l’état du fichier enregistré. |
| Conflit de révision | Icône de divergence et « La carte a changé depuis cet aperçu. » | Comparer avec la version courante. Garder la saisie et permettre de refaire l’aperçu. |
| Échec de sauvegarde | Pictogramme d’alerte, rouge, cible et cause traduite lorsque connue | « Réessayer ». Protéger la saisie. L’état reste « Non enregistré ». Au besoin ouvrir le diagnostic détaillé. |
| Action indisponible | État désactivé et cause accessible près de l’action | Expliquer le préalable, par exemple « Enregistrez le projet avant l’export ». Prévoir l’accès à l’explication au clavier. |

## 5. Carte 3D et manipulation

La zone de travail garde la priorité pendant la manipulation. Une seule indication temporaire précise le geste en cours, par exemple « Cliquer pour poser · Échap pour abandonner ». Placer le nom, les mesures et la conséquence d’une action sur un fond opaque. L’état technique du moteur reste dans Diagnostics.

- **Sélection.** Contour bicolore clair/sombre autour de la silhouette, ligne active dans l’arbre et nom dans Propriétés. Le focus clavier reste un anneau distinct autour du contrôle qui recevra la touche suivante.
- **Déplacement, rotation, échelle.** Axes X, Y, Z lettrés dans la vue, flèches pour la translation, arcs pour la rotation, poignées carrées pour l’échelle. Une légende indique le repère monde/local. Les champs numériques en mètres, degrés et facteur rendent l’opération disponible sans glisser.
- **Placement.** Fantôme et repère de contact au sol. Une pose possible affiche un repère plein et « Placer ici ». Une pose interdite affiche une croix, une trame et la cause. La palette fournit aussi « Placer dans la zone » suivi du choix de position et d’un aperçu. La rotation et la grille restent réglables avant d’appliquer.
- **Terrain et eau.** Dessiner le périmètre de la brosse, la taille et la couche active. Une spline distingue extrémités, point sélectionné et sens du tracé. Fournir l’édition des points par liste et coordonnées. Le panneau peut se réduire pendant le trait.
- **Test du jeu.** Geler les mutations incompatibles pendant le test natif, rappeler le nom de la carte essayée et restituer caméra, sélection, brouillon et focus au retour. Vérifier ce comportement avec une carte contenant des retouches appliquées et un modèle sélectionné.

## 6. Clavier, mouvement et langue

Le parcours clavier suit barre de commandes, projet, onglets, document, propriétés, palette et état. Des raccourcis d’évitement mènent au document et aux propriétés. Une modale place le focus sur l’action sûre, le conserve dans la modale et le restitue au déclencheur. Échap ferme d’abord le menu ou la modale au premier plan. La perte d’un brouillon ou l’abandon d’un aperçu reçoit une formulation explicite.

- Employer un focus de 2 px avec espace de 2 px sur les surfaces claires. Sur un élément bleu ou dans la carte, intercaler un liseré ivoire et une bordure foncée. En contraste forcé, adopter les couleurs système et conserver le motif ou le texte qui porte le sens.
- Conserver Ctrl+S pour enregistrer, Ctrl+Entrée pour appliquer un aperçu, Ctrl+Z et Ctrl+Y pour l’historique applicable. Dans un module, montrer la revue demandée par la commande d’annulation. Un champ de saisie conserve son histoire locale et ses raccourcis de saisie. Les flèches agissent sur la caméra seulement lorsque la carte détient le focus.
- Limiter les transitions à 100–160 ms pour l’ouverture d’un panneau. Avec la réduction des animations, changer d’état immédiatement. Les déplacements de caméra obligatoires et les clignotements cessent. La confirmation d’une action reste lisible sous forme de texte.
- Rédiger en français, à l’infinitif pour les actions. Employer « Enregistrer » pour l’écriture, « Appliquer » pour la retouche examinée, « Jouer » pour le test et « Exporter » pour produire une livraison. Conserver les noms choisis par l’auteur. Formater selon la langue affichée les mesures et les pluriels, par exemple « 1 modèle », « 2 modèles », « 1,25 m ». Tester les chaînes étendues de 30 % et les noms de ressources homonymes.

## 7. Recette de la charte

| Essai à mener lors de l’implémentation | Acceptation |
|---|---|
| Ouvrir une carte réelle aux trois tailles, puis zoomer à 125 %, 150 % et 200 % | Le document, Enregistrer, Jouer et les erreurs restent atteignables. Les panneaux se réorganisent avant qu’un texte d’action soit rogné. Capturer la taille effective du viewport. |
| Placer un objet, changer de sélection, appliquer, enregistrer et rouvrir | Même cible annoncée au moment de l’application. Valeur relue identique après réouverture. Confirmer l’existence d’une voie clavier et éprouver le positionnement sur terrain très clair et très sombre. |
| Ouvrir le dialogue d’un personnage, suivre un choix, retoucher puis retourner à la carte | Même réplique active entre plan et graphe. Brouillon et focus retrouvés. Le plan reste exploitable au clavier et avec un lecteur d’écran. |
| Déclencher un conflit d’édition, une sauvegarde refusée et un export bloqué sur données d’essai | L’interface désigne la ressource et la correction, conserve la saisie et annonce l’échec une seule fois. La fermeture expose les données à reprendre. |
| Inspecter souris, clavier et contraste forcé sous WebView2 | Focus entièrement visible, nom accessible des commandes, sélection distincte du focus, marqueurs lisibles sur chaque fond réel. Recalculer les paires des états survolés, actifs et superposés. |
| Ouvrir puis fermer le jeu natif et déplacer les propriétés sur le second écran | L’auteur retrouve sa carte, sa sélection et ses commandes. L’écran secondaire agit sur la même révision. Fermer et reconnecter l’écran vérifie le rapatriement du focus. |

La recette visuelle produit des captures du Studio réel et du résultat en jeu, associées à la taille, à l’échelle Windows et à la révision testées. La validation propriétaire porte sur les parcours d’auteur. Les valeurs de contraste de cette charte ont été calculées le 12 décembre 2026. La réalisation et la qualification des écrans proposés relèvent des lots du [plan de refonte](PLAN_REFONTE_STUDIO_20261212.md).
