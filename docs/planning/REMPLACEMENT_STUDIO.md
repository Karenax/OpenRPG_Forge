# Remplacer l’éditeur actuel sans perdre de fonction

**Plan N25 à N41 · 31 décembre 2026 · Atelier par défaut dans le kit Windows privé · Présentation classique disponible en secours**

[N41 et les 34 interfaces](#n41) · [Bilan du kit Windows 1.2.14](#kit-windows-1214) · [Parcours à préserver](#parcours) · [Étapes et dépendances](#etapes) · [Édition des interfaces](#interfaces) · [34 écrans](#ecrans) · [Contrôles techniques](#contrats) · [Décision de bascule](#bascule)

## Résultat attendu

Un auteur ouvre son projet existant, déplace une maison, modifie le dialogue de son propriétaire, ajuste le journal et le menu principal, essaie sa quête, sauvegarde puis exporte son jeu. Il conserve son travail entre ces opérations sans rouvrir l’ancienne présentation ni transférer de fichier. Il peut reprendre le même projet le lendemain avec WebGPU.

**Remplacer la présentation de l’éditeur et son mode de travail 3D en conservant le Studio et ses services.** Les outils de projet, d’interface, de jeu et d’export doivent rester accessibles pendant la migration. On remplace chaque accès uniquement quand sa relève fonctionne. Le lanceur propre à chaque jeu conserve son rôle.

### Point de départ

Branche `Rust`, base `d4db01d6` avec modifications locales concurrentes. Le périmètre de référence est le Studio Rust utilisable, y compris les fonctions conditionnelles, les travaux locaux et les ajouts de l’équipe interface jusqu’au jour de la bascule. Les plans futurs et les anciennes fonctions C#/Godot ne sont pas déclarés livrés.

- Le [Studio actuel](../../apps/forge_studio/src/authoring_controls.rs) fournit huit onglets d’édition, des outils transversaux et des accès selon le projet, le profil et la sélection. Un inventaire des onglets seuls oublierait les menus contextuels, les fenêtres détachées, les commandes clavier et les parcours de récupération.
- [N24](GATE10_PREPARATION.md) ouvre une vue enfant depuis une carte active. Dans N24, la page principale était masquée pendant la session. Le [retour](../../apps/forge_studio/src/native_vulkan/snapshot.rs) remplace les corrections de la zone en une opération après vérification de la base et de la révision. L’organisation locale, les définitions de préfabriqués et certaines finitions ne reviennent pas dans le projet. Seule Visual Valley a servi au contrôle N24. Voir N27 pour le parcours Tauri.
- L’[éditeur des interfaces](../../apps/forge_studio/src/authoring_gameplay/editor/creator_controls/interface.rs) existe déjà. Le conserver dès N26. N35 vérifie sa couverture complète. Le [bilan des 34 écrans](RESPONSABILITES_TIDEWATER.md#avancement-studio) distingue les capacités disponibles et les limites des essais.
- Ce plan complète la [feuille de route](MIGRATION_ROADMAP.md#gate-10). N25–N40 ne remplacent ni les jalons J0–J7 ni leurs preuves. Aucune ouverture de gate, reprise de travaux suspendus, suppression, publication ou modification du format n’en découle.

### Architecture proposée

Conserver Tauri, Leptos, les commandes Forge, Bevy et wgpu selon [ADR-0005](../ADR/ADR-0005-studio-web-confirmed-gate0.md) et l’[expérimentation Windows](../ADR/ADR-0100-studio-vulkan.md). Installer Vulkan dans la zone centrale réservée à la 3D. Le cadre commun garde la main sur les outils, l’historique et les documents. Prévoir un retour immédiat à WebGPU et garder le dernier choix compatible. Proposer Vulkan par défaut sur Windows seulement après validation.

- Un seul hôte de documents. Le moteur reçoit des projections de la révision active. Les commandes de l’éditeur, de l’IA, du CLI et du MCP utilisent les mêmes validations. Les identifiants de document restent stables quand la vue change.
- Les panneaux de projet, de scène et de propriétés restent disponibles. Ouvrir un document 2D libère la surface native si nécessaire. Au retour, retrouver caméra, sélection, outil, filtre, défilement, brouillons et focus. Un changement de panneau ne doit ni régénérer le terrain ni reconstruire le catalogue.
- Réutiliser les composants de l’autre chantier. Un seul responsable modifie à la fois la barre de commandes, les routes et les contrats partagés. Relever les évolutions du checkout avant chaque lot. Aucun second frontend, dépôt, cache ou éditeur indépendant.

<a id="parcours"></a>
## N25 · Registre initial des parcours à préserver

Le [registre des actions](ACTIONS_FORGE.md) contient 202 références réparties en 16 familles. Il couvre aussi le moteur, le joueur et la livraison. Ces 202 références ne mesurent pas le nombre de fonctions de l’éditeur. Les 34 écrans ont leur propre liste ci-dessous. Conserver les reports historiques et distinguer un défaut préexistant d’une régression.

| Référence et volume | Destination proposée | Exemple de contrôle de sortie |
|---|---|---|
| [STU](ACTIONS_FORGE.md#stu) · 13 | Projet, documents liés, historique · N28–29 | Rattacher un projet déplacé, reprendre le brouillon récent, suivre personnage → dialogue → quête → porte puis revenir à la sélection. |
| [UX](ACTIONS_FORGE.md#ux) · 11 | Cadre commun · N26 | Ouvrir chaque outil depuis son profil, au clavier et à la souris. Détacher puis rapatrier l’atelier, restaurer panneaux et raccourcis, résoudre un conflit de touches. |
| [MON](ACTIONS_FORGE.md#mon) · 12 | Monde · N31 | Reprendre croquis, terrain importé, bâtiments, entrées et étages. Régénérer une parcelle en préservant les exceptions locales et la zone voisine. |
| [BIB](ACTIONS_FORGE.md#bib) · 15 | Bibliothèque et atelier · N30 | Chercher, filtrer, importer, inspecter modèle, physique et particules, remplacer une variante, retrouver ses usages, sa licence et ses attestations. |
| [IA](ACTIONS_FORGE.md#ia) · 18 | Assistant et revue · N36 | Créer sans IA, puis revoir une proposition ciblée avec profil local. Refuser une action périmée sans perdre une correction manuelle. |
| [RPG](ACTIONS_FORGE.md#rpg) · 13 | Règles, acteurs et objets · N32/34 | Modifier modèle, exception, rencontre, équipement, prix et conséquences. Retrouver les valeurs dans le jeu et respecter un refus. |
| [REC](ACTIONS_FORGE.md#rec) · 14 | Dialogue, scripts et chronologie · N33 | Relier choix, variables, quête, scène, horaire et habitant. Retrouver les conséquences après reprise. Distinguer les travaux encore à l’étude. |
| [MOT](ACTIONS_FORGE.md#mot) · 11 | Vue 3D et profils · N27/38 | Ouvrir le même cadrage en Vulkan, WebGPU et jeu. Contrôler les objets visibles, les ombres, les niveaux de détail et les ralentissements. |
| [ART](ACTIONS_FORGE.md#art) · 10 | Ambiance, matériaux, animation et son · N30–33 | Retrouver textures, éclairage, vent, animation, contact et déclenchement audio dans l’export. |
| [SIM](ACTIONS_FORGE.md#sim) · 10 | Physique et navigation · N31/37 | Modifier une collision, tester la traversée et le suivi par un compagnon. Distinguer démonstration guidée et contrôle libre. |
| [SAV](ACTIONS_FORGE.md#sav) · 11 | Historique, reprise, sauvegardes · N28/37 | Récupérer une écriture interrompue sans remplacer silencieusement le document ni confondre partie, essai et projet. |
| [RES](ACTIONS_FORGE.md#res) · 19 | Paramètres de session et essais · N37 | Préserver les réglages disponibles, les droits et les refus. Reprendre les réserves réseau dans leur périmètre d’origine. |
| [LIV](ACTIONS_FORGE.md#liv) · 12 | Exporter et installer · N37 | Produire module et jeu, annuler un export, installer une mise à jour privée, démarrer et reprendre sans le checkout. |
| [SOC](ACTIONS_FORGE.md#soc) · 11 | Documents, passerelles et extensions · N28/29/36 | Ouvrir les versions acceptées, contrôler la migration explicite, isoler une extension indisponible et conserver l’original. |
| [QUA](ACTIONS_FORGE.md#qua) · 12 | Diagnostic et récupération · N38/39 | Vérifier les messages, le refus d’un fichier invalide, les permissions et la reproductibilité sur une révision identifiée. |
| [REF](ACTIONS_FORGE.md#ref) · 10 | Projets de référence · N39 | Rejouer les fonctions sur Tidewater et un module indépendant sans imposer l’identité ou les ressources de Tidewater. |

### Comment fermer l’inventaire

**N25 · Relevé statique réalisé le 30 décembre 2026.** L’[inventaire par parcours](INVENTAIRE_STUDIO_N25.md) et le [registre filtrable](INVENTAIRE_STUDIO_N25.csv) regroupent les accès, les commandes, les sources et les destinations proposées. Les 3 279 repères incluent les 34 écrans et les références du registre Forge. Pour fermer les écarts, reprendre [STU-11 et les responsabilités](RESPONSABILITES_STUDIO.md) et vérifier par profil les deux sens **commande → accès** et **accès → effet**. Les conditions dynamiques et la parité en usage restent à vérifier.

Chaque ligne suit le format suivant. Les lignes ci-dessous illustrent des vérifications à faire.

| ID stable | Ancien accès et condition | Accès cible et effet attendu | Preuve requise | État |
|---|---|---|---|---|
| IF-02-G | Objets → Interface en jeu → 02, carte ouverte | Interfaces → Inventaire → Groupe. Déplacer ensemble illustration et texte sans changer leur taille individuelle. | Rouvrir puis dissocier, annuler et vérifier le sac rempli dans l’export. | À vérifier |
| IF-15-M | Carte de départ → Interface en jeu → 15 | Interfaces → Menu principal. Préserver la présentation du projet et les états Jouer/Reprendre. | Démarrer le lanceur avec puis sans sauvegarde réelle. | À vérifier |
| MON-REL | Terrain → relief, interface déjà personnalisée | Monde → relief. Seuls les échantillons visés changent. | Comparer aussi les clés et valeurs des 34 écrans après sauvegarde. | À vérifier |

Ajouter pour chaque ligne le profil, le raccourci, les fichiers et versions concernés, l’effet interdit, le lot responsable, la révision contrôlée, le résultat et le lien vers la preuve utile. États proposés **à inventorier → identifié → accessible → vérifié → accepté**. Un écart reste **bloquant** jusqu’à correction ou constat documenté d’une limite préexistante. Une fonction supprimée ne peut pas être déclarée équivalente.

<a id="etapes"></a>
## N25 à N40 · Ordre de réalisation

Les numéros indiquent les responsabilités. Les lots qui partagent un contrat se synchronisent avant toute modification. Le premier parcours complet associe **Inventaire 02 + terrain + menu 15** dès N26–N28. Il doit révéler tôt tout risque de perte de données ou de focus entre 2D et 3D.

| Lot | Prérequis | Travail et condition de sortie |
|---|---|---|
| N25 · Référence | Checkout partagé | Compléter le registre par profil et type de projet. Rapprocher les changements de l’autre chantier et les limites connues. Aucune entrée accessible sans destination. |
| N26 · Cadre commun | N25 | Conserver les huit onglets Modules, Terrain, Nature, Chemins, Eau, Objets, Construire et Départ & suivi jusqu’à validation de leurs accès de remplacement. Ajouter un accès direct à **Interfaces** qui ouvre le composant existant. Vérifier navigation, fermeture, saisie, redimensionnement, focus et restauration des panneaux. |
| N27 · Vue native | N26 | Intégrer le rendu dans la zone centrale. Vérifier redimensionnement, échelle Windows, menus superposés, saisie, clics et perte du périphérique. Rendre les sources N24 et dépendances nécessaires reproductibles dans le build commun après inventaire des usages. Lancer sans dossier de preuves ni bibliothèques liées à un poste. |
| N28 · Document unique | N25–26, contrôle avec N27 | Relier la manipulation aux commandes par opération, avec aperçu, différence, révision, inverse, audit et sauvegarde atomique. Conserver les champs inconnus compatibles ou refuser avant écriture. Vérifier les deux ordres d’édition carte/interface décrits ci-dessous. |
| N29 · Projets | N28 | Créer, ouvrir, importer, déplacer, retrouver, récupérer, migrer et compacter sur décision explicite. Reprendre modules, ressources, profils de règles, cartes, liens, outils de résolution de conflits et historique du module. |
| N30 · Bibliothèque | N28–29 | Réutiliser catalogue et atelier, filtres, vignettes, révisions, ressources dérivées, substitutions et contrôles de provenance. Tester un modèle manquant et une substitution annulée. Préserver les données du Vault. |
| N31 · Monde | N27–30 | Reprendre toutes les brosses, masques, espèces, exclusions, objets promus, bâtiments, routes, rivières, plans d’eau, ponts, collisions et éclairage. Conserver aussi les outils N1–N24, notamment les manipulateurs, la sélection multiple, l’aimantation, les séries et les préfabriqués. Vérifier un terrain importé et une carte sans les ouvrages de Visual Valley. |
| N32 · Acteurs | N28–30 | Rebrancher personnages, apparence, capacités, progression, PNJ, groupes, factions, rencontres et paramètres de combat. Vérifier modèle partagé et surcharge d’une occurrence. |
| N33 · Récit | N32 | Relier dialogue, variable, branchement, objectif, récompense, déclencheur, script, scène, son et horaire. Tester le retour à l’objet source et la réparation locale d’une quête. |
| N34 · Objets et économie | N32 | Retrouver inventaire, équipement, contenants, butin, recettes, commerce et prix par module. Contrôler une transaction acceptée et une refusée. |
| N35 · Interfaces | Commence en N26, clôture après N31–34 et contrôle N37 | Fermer la matrice des 34 écrans et de leurs commandes, incluant la comparaison avec le moteur, le jeu et le lanceur. Aucun éditeur parallèle des interfaces. |
| N36 · Assistance | N28–30 | Restaurer profils, tâches, recherche, aperçu des différences, permissions MCP, refus, annulation et retour à l’édition manuelle. Tester avec le service absent. |
| N37 · Essai et livraison | N29–34, fonctions N35 disponibles | Départ configuré ou point choisi, sources gelées, retour sans perte. Vérifier sauvegarde, reprise, export de module et de jeu, lanceur, mise à jour privée, permissions et indépendance du poste. Contrôler la session partagée selon le périmètre autorisé. |
| N38 · Stabilité | Mesures dès N25, consolidation après N37 | Comparer ancien et nouveau à paramètres constants. Corriger erreurs de périphérique, fuites, lenteurs et pertes de saisie. Vérifier l’installation avec le composant Vulkan disponible et son absence. |
| N39 · Parité | N25–38 | Refaire le relevé des commandes et des accès sur la dernière version commune. Fermer chaque différence. Faire essayer les parcours de référence sans utiliser les anciens panneaux de secours. |
| N40 · Bascule | N39 et décision explicite du propriétaire | Activer la nouvelle présentation, conserver WebGPU et vérifier le retour arrière. N’envisager le retrait des anciens accès qu’après contrôle des usages et accord spécifique. |

## N26 · Cadre de création

Le [nouveau panneau Projet](../../apps/forge_studio/src/creation_compass.rs) reprend les cinq destinations du sélecteur « Créer et raconter » et ajoute un accès direct à **Interfaces**. Le [style du cadre](../../apps/forge_studio/src/creation_compass.css) est chargé après les styles métier. Le document, les éditeurs et les brouillons restent montés.

- **Rechercher un outil** filtre les six destinations et les huit onglets, avec des mots usuels comme « forêt », « relief » ou « HUD ». La recherche ignore la casse et les accents français courants. Entrée ouvre le premier résultat s’il est disponible. Échap efface la recherche. La recherche d’un personnage ou d’un objet par nom reste distincte.
- **Interfaces** rejoint le document de jeu et déplie l’éditeur existant de la carte. Les 34 écrans, leurs propriétés et la gestion des brouillons conservent leur chemin d’origine. La configuration exige une carte avec règles de jeu actives.
- **Pleine carte** écarte les panneaux et la bibliothèque tout en gardant les actions et le journal. **Afficher les outils** restitue la disposition. Changer d’onglet ou de document quitte ce mode. Les raccourcis Ctrl+Maj+1 à 8 et Ctrl+Maj+0 restent disponibles.
- Le [relevé N25](INVENTAIRE_STUDIO_N25.md) reste le point de comparaison antérieur. Les parcours C02 à C06 et I01 à I10 sont concernés. La parité complète reste à vérifier en N39. La bascule du rendu et le rapprochement des documents restent respectivement en N27 et N28.

### Contrôle local du 30 décembre 2026

Branche Rust à `d4db01d6` avec modifications locales. Une session du Studio Windows de développement, carte Tidewater island existante en révision 3, vue WebGPU et WebView2 sur RX 7800 XT. Recherche « foret » puis Entrée vers Nature, absence de résultat puis Échap, retour aux six raccourcis, masquage et restauration des panneaux, ouverture du document Interface en jeu avec focus sur le titre, sélecteur de 34 écrans et retour au terrain. Fermeture sans enregistrer. Captures inspectées aux formats 1920 × 1080, 2560 × 1440 et 3840 × 2160 émulés dans WebView2. Aucun débordement horizontal constaté sur les panneaux mesurés. À 1080p, la largeur de la vue passe de 1 227 à 1 920 pixels en pleine carte.

Le premier contrôle a révélé une collision entre la boussole et les nouveaux raccourcis. Le panneau a retrouvé sa place dans la colonne Projet et la boussole occupe le coin gauche de la carte. Les captures utiles sont locales sous `Preuves-et-analyses/gate10/N26/` (atelier, pleine, ui). Le WASM chargé avait pour SHA-256 `433de1b802323dcd8f01205cdbd404b7b76c51dbe362d865f1a5ba9ea700b1b4`. La CSS a été rechargée sur cette session. La priorité aux noms d’outils, le masquage de Pleine carte sans document, l’ordre des composants dans le code et le renommage de la classe du panneau ont été vérifiés par compilation de contrôle WASM sans second lancement. Le paquet installé n’a pas été modifié. Les 34 écrans n’ont pas été rejoués individuellement. Les parcours à deux écrans, les conflits de saisie et la parité complète restent à vérifier.

### Protection des projets et des brouillons

1. **Classer avant de transférer.** Projet et zone contiennent les données partagées. Poste et profil conservent caméra, disposition et raccourcis. Le joueur conserve ses préférences et ses parties. Les effets de simulation restent temporaires tant qu’aucune commande prévue ne les applique.
2. **Reprendre l’existant.** Recenser `N24/travail`, les brouillons par empreinte, dossiers, définitions de préfabriqués, instances et finitions. Présenter les éléments transférables et les conflits. Conserver les originaux. Une donnée sans représentation réversible bloque le retrait de son accès. Toute extension nécessaire exige une décision de format, un lecteur compatible et une migration testée.
3. **Protéger les champs non touchés.** Comparer avant/après les 22 champs de correction listés plus bas, les références du module et les ressources intégrées. Tester sans modification, puis avec deux opérations indépendantes. Vérifier que deux annulations successives restituent les états intermédiaire et initial. Contrôler aussi le rétablissement après réouverture selon les garanties du format.
4. **Sur conflit ou panne**, refuser une écriture périmée, préserver les deux intentions, afficher la différence et permettre de reprendre le brouillon. Une fermeture ou un échec du rendu ne doit jamais valider automatiquement une proposition. Tester annulation du geste, fermeture avec brouillon, incident pendant la sauvegarde et reprise d’une archive antérieure.

## N27 · Surface Vulkan dans le cadre de création

Le [composant Windows](../../apps/forge_studio/src/native_vulkan/README.md) réutilise la carte active. Dans **Vue Vulkan**, le cadre du Studio reste affiché. La géométrie suit le canevas et le rapport de pixels mesuré dans WebView2. Les documents masquant la carte, les dialogues et les menus détectés peuvent libérer le cadre. Le retour **WebGPU** conserve la page. **Examiner dans le Studio** transmet les corrections pour vérification avant toute application.

Les couches du prototype sont rassemblées sous [vulkan](../../apps/forge_studio/vulkan/viewport.rs). N2 assure la composition, N3 à N7 les outils et le catalogue, N8 à N16 les modifications du terrain, les ouvrages et la simulation, N24 les finitions. Cargo résout Bevy, bevy_ecs, Rapier, Wry, base64 et petgraph à partir du verrou commun. Les documents de référence inclus viennent de `examples/visual_valley`. Les fichiers de contrôle du prototype restent utilisables séparément.

Pendant la session, les opérations concurrentes soumises au verrou de l’hôte restent indisponibles. L’unification des commandes par opération relève de N28. Le choix de Vulkan reste explicite. Le passage par défaut, le conditionnement, la reprise automatique du dernier choix et la parité complète ne sont pas validés.

### Contrôle local N27 du 30 décembre 2026

Branche Rust à `d4db01d6` avec modifications locales. Compilation des deux cibles Windows hors ligne avec le verrou commun, puis recompilation incrémentale de la cible Vulkan après correction de la fenêtre masquée. Le frontend de contrôle réutilise le WASM indiqué en N26 et les styles de travail. Avertissements de cache incrémental et de durées de vie dans rstar. Les processus d’essai sont fermés, sans sauvegarde du projet.

- Tidewater island, révision 3, RX 7800 XT, Windows 96 DPI. Le premier lancement a détecté le profil graphique du projet de référence, puis le générateur limité à 512 m. Le [lecteur de relief importé](../../apps/forge_studio/vulkan/N2/sampled.rs) utilise désormais le terrain effectif de la zone et les 16 Mio d’échantillons fournis par l’hôte. Le moteur commun affiche le relief de 2 048 m et ses couches de matière. L’exploration est seule disponible en Vulkan pour cette carte. La présentation du module, l’océan, les objets, la végétation et l’édition de ce relief restent dans WebGPU.
- Dimensions observées de la surface enfant dans trois fenêtres clientes de 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160, respectivement 1 227 × 741, 1 796 × 1 101 et 3 076 × 1 821. Hauteur de 619 pixels avec les diagnostics et 487 avec la bibliothèque à 1080p. Saisie « arbre », recentrage et retour WebGPU contrôlés. Captures inspectées sous `Preuves-et-analyses/gate10/N27`.
- Une boîte modale de contrôle a révélé une suspension de la boucle Bevy après masquage Win32. La correction déplace temporairement la surface hors du cadre client. Son retour à la même position et le clic de retour à WebGPU ont été vérifiés. La scène du module est réapparue sans rouvrir le projet.
- Restent à qualifier le changement réel d’échelle Windows, la perte du périphérique graphique, les autres superpositions, le parcours d’édition N24 complet sous le nouveau cadre et le lancement sur une installation vierge. L’échec observé au démarrage confirme la reprise de l’hôte pour cette erreur uniquement. La phase reste partiellement validée.

## N28 · Un document et des commandes communes

Le Studio reste propriétaire du document. La [vue Vulkan](../../apps/forge_studio/src/native_vulkan/README.md) travaille sur une révision vérifiée. Le retour N24 en bloc est remplacé par le rejeu de la suite de commandes de zone. Le Studio refuse une base différente, une divergence de l’historique, un changement direct des données de jeu par une retouche 3D ou une révision périmée. Une retouche acceptée produit son propre reçu, avec inverse et audit. L’aperçu suivant attend l’acceptation du précédent. Abandonner l’aperçu arrête la série. La sauvegarde reste celle du Studio.

Un seul `TerrainDocument` porte la carte. Sa source de hauteur peut être calculée ou importée. Les deux utilisent le [même atelier](../../apps/forge_studio/vulkan/N3/editor.html), le pointeur du moteur, le [traitement du tracé](../../apps/forge_studio/vulkan/N3/editor.rs) et les commandes de terrain. Le chargement par cellules d’une grille garde sa projection adaptée et retourne à l’aperçu après un tracé. Le panneau de relief permet d’élever, creuser, lisser et aplanir. Le panneau de matières permet de peindre ou effacer. Les panneaux et les fonctions d’interface existantes restent dans la page commune.

### Vérification des données du 30 décembre 2026

Branche Rust à `d4db01d6` avec modifications locales. Le [test ciblé](../../apps/forge_studio/tests/vulkan_documents.rs) relit la scène sauvegardée N24 sans opération et travaille sur les données exportées de Tidewater dans un dossier temporaire. Il modifie le groupe Vie et une image PNG du sac 02, prépare deux sculptures distinctes, applique les deux, les annule séparément et rétablit la première. La modification du menu 15 conserve ensuite le relief. Après les deux sauvegardes et réouvertures, égalité des documents typés et des empreintes. Refus d’une révision obsolète et d’un champ inconnu dans l’en-tête du document. Le test porte sur les commandes et les données, indépendamment du rendu des écrans.

### Contrôle du Studio Windows

Sur RX 7800 XT, la carte sauvegardée Tidewater island en révision 3 s’ouvre avec les outils de terrain partagés. En mode Pleine carte, un clic sur le relief dans Vulkan a produit un aperçu WebGPU avec Appliquer et Abandonner l’aperçu. Abandon contrôlé, retour à « Carte sauvegardée », fermeture sans enregistrer. Captures inspectées à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. La surface native remplit la largeur. Dans les deux grands formats, la capture du bandeau de l’hôte pendant le chargement présente une zone noire à droite. Ces deux bandeaux restent à requalifier. Les vues utiles à 1080p sont sous `Preuves-et-analyses/gate10/N28`. Empreinte SHA-256 du composant d’interface chargé dans WebView2, `0c3c7b708ab008c4d9ce0d0da938b2e4ac41053b318b69bc3f2328e32c846f5d`.

Le test de données valide les deux ordres. La manipulation visuelle des écrans 02 et 15, les séries de plusieurs aperçus dans la fenêtre et la totalité des outils restent à qualifier. À ce stade du premier contrôle, seule la vue WebGPU affichait le module complet.

### N28 · Rendu du module et atelier flottant

Le [composant Vulkan](../../apps/forge_studio/vulkan/N2/sampled.rs) prend la carte active, son point de départ et les ressources vérifiées du module. Le terrain déjà chargé reste la référence pour les cellules, les objets, la végétation et l’océan. L’[adaptateur de scène](../../apps/forge_runtime/src/module_game/studio.rs) installe les composants du jeu dans la vue de travail. La caméra de réfraction est exclue du cadrage et du pointage. La fenêtre entière est disponible pour la carte. La [barre et les panneaux](../../apps/forge_studio/src/native_vulkan/return.html) permettent de filtrer et cadrer les placements, naviguer, sculpter ou peindre. Les autres ateliers restent disponibles au retour dans le Studio.

Contrôle local du 30 décembre 2026 sur la carte sauvegardée Tidewater island, Radeon RX 7800 XT, échelle Windows 100 %. Après correction du blocage de la caméra en présence de la réfraction, cadrage sur une chaumière, panneau Relief, retour au départ, rotation vers la côte et retour au Studio sans sauvegarde. Surfaces natives et hôtes de mêmes dimensions à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Captures inspectées dans `Preuves-et-analyses/gate10/N28`, fichiers `shore.png`, `qhd.png` et `uhd.png`. La scène liste 21 placements. Le moteur signale 18 649 entités de végétation, six placements de surface synchronisés et la présence de l’eau. Les six placements sont une famille du rendu. Le contrôle visuel porte sur les maisons, les arbres et le rivage, sans comptage individuel ni mesure de performance.

Le premier processus Vulkan bloqué a été arrêté pour remplacer le composant. Le message d’erreur de cet arrêt est resté affiché dans la session WebGPU après le retour suivant sans retouche. Le second processus est sorti sans nouvel échec signalé. La vérification ne couvre ni l’édition individuelle des 21 placements dans la vue native ni une parité visuelle exhaustive entre pilotes.

Le verrou sur les mutations simultanées reste actif pendant la session native. Les préférences et finitions locales sans commande de zone ne deviennent pas des données du projet. Les opérations approuvées sont indépendantes. La reprise automatique d’une série interrompue après approbation partielle reste à traiter.

## N29 · Projets dans le Studio

La [navigation Projet](../../apps/forge_studio/src/creation_compass.rs) garde la vue 3D épurée pour le travail sur la scène. Dans le Studio complet, **Actions du projet** et **Rechercher un outil** rejoignent les composants existants. Un raccourci déplie les rubriques et déplace le focus sans appliquer de commande. Les commandes liées à la carte nécessitent une carte ouverte. Les règles du module continuent de déterminer les outils disponibles.

| Besoin | Parcours et limites |
|---|---|
| Créer, retrouver ou rattacher un projet déplacé | Ouvrir **Projets récents**, examiner le nouveau dossier puis l’associer. Le Studio ne déplace aucun fichier à cette occasion. **Créer un projet ou une carte** rejoint la création de l’espace, du projet, du module et de la carte. |
| Ouvrir et importer | Choisir le module puis sa carte. Le chargement reprend les ressources du module. **Importer un module** rejoint l’import de paquet et son examen. Les sélecteurs spécialisés restent en place. |
| Carte indépendante | Fermer la carte active. Dans [Cartes indépendantes](../../apps/forge_studio/src/authoring_catalog.rs), actualiser la liste, ouvrir la carte ou choisir un module du même projet. Le [rattachement](../../apps/forge_studio/src/workspace_controls/adoption.rs) présente une proposition liée à l’empreinte de l’archive. Confirmer ou abandonner dans **Projet et jeu**. La source est conservée. |
| Reprise et conflits | Pour une carte indépendante, examiner la sauvegarde interrompue dans sa fiche. Pour le projet, fermer la carte, terminer les propositions, sauvegarder les changements puis fermer l’espace dans **Projet et jeu**. Examiner les versions dans **Récupérer une sauvegarde**. Une récupération réussie recharge la liste. **Rouvrir l’espace de travail** permet de revenir sans choisir de version. Les conflits de brouillon restent dans le document concerné. |
| Liens, règles et historique | **Passages entre cartes** rejoint les destinations du module. **Capacités du module** rejoint les surfaces, l’annulation et le rétablissement du module. **Profil de règles** rejoint la fiche de jeu. L’historique du projet et celui des retouches restent séparés. |
| Migration et réduction du journal | Ouvrir la carte et examiner la migration ou la réduction. L’examen, la conversion et l’enregistrement restent des décisions distinctes. |

Au retour de Vulkan sans retouche, le [journal des actions](../../apps/forge_studio/src/vulkan_controls.rs) enregistre la réussite. Le dernier échec quitte le bandeau courant mais reste consultable. Une alerte de sauvegarde indépendante conserve la priorité. Le retour avec retouches reste soumis à la revue N28.

### Contrôle N29 du 30 décembre 2026

Branche Rust à `d4db01d6` avec modifications locales. Compilation incrémentale de l’interface WASM, empreinte SHA-256 après préparation pour WebView2 `a06b12e6612afb9c2fb3f15ec9a7a1082b561a2e2a16aa56379059fd7ec3cfd6`. Exécutables Windows N28 réutilisés. Session unique sur la RX 7800 XT, échelle Windows 100 %. Inspection de l’interface à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Les 14 destinations du menu ont rejoint la rubrique attendue. Les cinq qui nécessitent une carte étaient indisponibles avant ouverture. Actualisation de la liste des cartes indépendantes, fermeture puis réouverture de l’espace, module Tidewater de nouveau proposé.

Sur Tidewater island sauvegardée, un refus simulé d’ouverture a produit l’alerte attendue. Après rétablissement du pont réel, ouverture de Vulkan à 1 920 × 1 080, 21 placements dans la hiérarchie. Retour sans retouche, disparition de l’alerte, inscription du succès et conservation de l’erreur dans le journal. WebGPU a confirmé l’affichage du terrain. Fermeture sans enregistrement.

Cette vérification porte sur les accès et le retour. Elle ne qualifie pas les écritures de création, de rattachement, d’import, de récupération, de migration ou de réduction du journal, ni la résolution de tous les conflits. Le déplacement physique du projet reste externe. Aucun changement de format ou de pilote par défaut.

## N30 · Bibliothèque et catalogue dans l’atelier

Le [volet Objets](../../apps/forge_studio/vulkan/N4/catalog.html) reste fermé à l’ouverture. Sur le terrain importé, la scène et la sélection restent visibles pendant la recherche. Le [catalogue](../../apps/forge_studio/vulkan/N4/catalog.rs) utilise les services du Studio pour les filtres, les vignettes, la lecture à révision fixe, les licences et les attestations des textures dérivées. La fiche indique les usages manuels de la référence sur la carte. Les réponses périmées ne remplacent pas la fiche sélectionnée.

La pose et la substitution utilisent les commandes de placement et le circuit de revue N28. Le [guide de l’atelier](../../apps/forge_studio/src/native_vulkan/README.md) détaille les parcours. La bibliothèque complète, l’import et les réglages avancés restent dans le Studio. Le jeu installé conserve ses contrôles de paquet, sans accès supplémentaire au Vault.

Contrôle local du 30 décembre 2026 sur Tidewater island sauvegardée, Radeon RX 7800 XT, même session à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Inspection du volet aux trois tailles, 21 placements, 14 138 références dont 10 112 modèles 3D. La recherche « arbre » donne 164 résultats. Fiche de provenance ouverte, annulation du remplacement de la chaumière 9, retour au Studio avec aperçu de « Tonneau 01 », abandon de l’aperçu et retour à « Carte sauvegardée ». Fermeture sans enregistrement. Capture locale conservée dans `Preuves-et-analyses/gate10/N30/bibliotheque.png`. Test ciblé du catalogue existant `missing_model_outside_page_does_not_block_index_or_valid_page` réussi avec le binaire du 28 décembre.

Limites observées. « Arbre EuropeanBeech L 02 — LOD0 » requiert `OPENRPG_source_fragment_program`, extension refusée par le chargeur. Le diagnostic technique est désormais réservé au journal et l’auteur est invité à choisir une variante. Ce dernier libellé n’a pas été rejoué. Aucun contournement du matériau, aucune conversion ni écriture du Vault. La substitution confirmée, la réouverture après application, les textures dérivées non vides et l’export ne sont pas qualifiés par ce contrôle. La parité complète BIB reste à vérifier.

## N31 · Objets et tracés sur le terrain importé

Le [guide du Studio](../../apps/forge_studio/src/native_vulkan/README.md) décrit les commandes de sélection, déplacement, duplication, ajustement, verrouillage et suppression. **Tracés** réutilise les éditeurs N9 et N10 pour les routes, les rivières, les plans d’eau et les ponts. Les points suivent la hauteur de la carte ouverte et la caméra principale. Les caméras de réflexion ne pilotent pas l’inspecteur. Les modifications restent des propositions jusqu’à confirmation dans le Studio.

Le [traitement partagé du feuillage](../../apps/forge_studio/src/authoring_assets/foliage.rs) fournit un aperçu texturé pour les modèles S_Foliage du profil privé v13 refusés en N30. Il conserve la référence originale et ne reproduit ni les programmes DX12, ni le vent, ni les ombres des matériaux découpés. Les trois matériaux du hêtre essayé déclarent la découpe alpha, écorce comprise.

Contrôle ciblé du 30 décembre 2026, Tidewater island sauvegardée, Radeon RX 7800 XT. Sélection de la chaumière 9, route temporaire de trois points sur 81,7 m puis annulation. Inspection du hêtre EuropeanBeech L 02 LOD0 dans la scène à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Après correction de la caméra, des ombres opaques et du chargement GLB dans WebGPU, proposition de 21 à 22 objets, dont 21 inchangés. Le journal confirme le terrain affiché sans erreur. La vue WebGPU est éloignée, sans contrôle rapproché de l’arbre. Abandon de la proposition, carte sauvegardée et fermeture sans enregistrement. Captures locales dans `Preuves-et-analyses/gate10/N31` (route.png et tree.png).

Le périmètre Monde complet du tableau N31 reste ouvert. Ce contrôle ne qualifie ni l’ensemble des opérations sur les objets et ouvrages, ni la persistance après réouverture, les collisions ou l’export.

## N32 · Acteurs, vent et ombres

Dans le [document des acteurs](../../apps/forge_studio/src/authoring_gameplay/editor/actor_desk.rs), choisir un personnage pour consulter son modèle, sa version et les exceptions locales. Les raccourcis ouvrent les sections disponibles du document existant et conservent la sélection. La vue 3D garde ses panneaux contextuels. Le [guide Vulkan](../../apps/forge_studio/src/native_vulkan/README.md) décrit le vent temporaire et les ombres des feuillages S_Foliage v13.

Contrôle ciblé du 30 décembre 2026 sur la branche Rust, base 8000656b modifiée, Tidewater island sauvegardée, Radeon RX 7800 XT. Les 13 destinations ont reçu le focus. Le Gardien de la forêt, sans modèle lié, est resté sélectionné dans sa fiche et dans les modèles. Le test ciblé existant `blueprint_revision_preserves_instance_overrides_identity_and_spatial_authoring` a réussi sur le binaire local réutilisé. La modification d’un modèle et de ses exceptions n’a pas été rejouée dans l’interface.

Compilations Studio WASM et Vulkan réussies. Inspection de la fiche et de l’aperçu Vulkan en 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Le hêtre EuropeanBeech L 02 LOD0 bouge sous une brise de 6 m/s. Sur le sable, à caméra fixe, l’ombre du tronc disparaît à l’annulation. Le nombre de maillages opaques de la passe d’ombres évolue de 368 à 371 puis revient à 368. Les trois silhouettes utilisent un échantillonnage du masque alpha. Le détail de chaque feuille reste approximatif. Retour au Studio sans erreur signalée, pose abandonnée. Captures locales dans `Preuves-et-analyses/gate10/N32` (actors.png, shadow.png et gone.png).

La parité visuelle WebGPU, la réouverture après modification et le comportement dans le jeu exporté restent à qualifier.

## N33 · Récit

La barre [Récit](../../apps/forge_studio/src/authoring_gameplay/editor/story_desk.rs) relie les documents de jeu, dialogues, quêtes et scripts. Elle ouvre les choix, variables, objectifs, solutions, récompenses, création de quête, déclencheurs de rencontre, scripts, cinématiques, sons et horaires selon les outils disponibles. La vue 3D reste inchangée.

Dans **Quêtes**, sélectionner une quête puis ouvrir **Répliques liées**. Chaque entrée vient des conditions ou des effets d’un choix enregistré. Elle ramène au dialogue, à la réplique et au choix. Le donneur est sélectionné seulement si son dialogue correspond. Dans le dialogue, **Ouvrir la quête** permet le trajet inverse. Pour une correction locale, utiliser **Réglages et récompense** puis **Examiner les réglages de la quête**. Les modifications de solutions et du journal disposent de leur propre aperçu.

Contrôle ciblé du 30 décembre 2026 sur Rust, base 8000656b modifiée, frontal WASM compilé et hôte de développement réutilisé. Sur Tidewater island sauvegardée, Radeon RX 7800 XT, vérification des dix destinations et inspection du document en 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Deux choix retrouvés pour « Rapporter le Sceau ». Aller-retour avec « Voici l’objet demandé. » de l’Intendant du village. Renommage en aperçu, abandon, restitution du nom et retour à « Carte sauvegardée ». Capture locale dans `Preuves-et-analyses/gate10/N33/quest33.png`.

Trois tests du binaire local du 28 décembre réussis pour les conditions imbriquées, le retour à l’acteur et la préservation des solutions lors d’une correction. Ces tests portent sur les fonctions existantes. L’application durable, la reprise des conséquences en jeu et l’export restent à qualifier. Les déclencheurs accessibles ici sont ceux des rencontres sur événement du calendrier.

## N34 · Objets et économie

Dans le panneau Projet, **Économie** ouvre la [fiche des objets](../../apps/forge_studio/src/authoring_gameplay/editor/economy_desk.rs) du document de jeu. Sa sélection est commune au catalogue d’inventaire. La fiche résume les valeurs enregistrées pour la pile, l’équipement et le prix d’échange. Elle recense les ramassages, contenus et clés de coffres, dépouilles, objectifs simples, récompenses, offres et recettes de la carte ouverte. Elle ne parcourt pas les autres cartes du module.

**Équipement** permet de choisir l’emplacement, le bonus et la compétence requise. **Butin** ouvre l’association entre un conteneur et un personnage dont le décès doit être confirmé. **Prix d’échange** règle le paiement pour l’objet dans le document actif. **Marchands** gère séparément les prix de vente et de reprise. Reprendre une offre recharge ses valeurs, dont le stock, la trésorerie et la capacité du vendeur, avant examen. **Simuler un échange** utilise les offres déjà enregistrées. **Artisanat** et **Alchimie** ouvrent les commandes existantes.

Contrôle ciblé du 30 décembre 2026 sur la branche Rust, base 8000656b modifiée, frontal WASM compilé et hôte de développement réutilisé. Inspection sur Radeon RX 7800 XT en 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Sur Tidewater island, les dix raccourcis ont donné le focus aux contrôles attendus. La fiche du Sceau indique une pile de 24, un ramassage et un objectif. Aperçu d’équipement accepté, abandonné et champ restauré. Retour à « Carte sauvegardée ». Capture locale dans `Preuves-et-analyses/gate10/N34/economy34.png`.

Deux tests du binaire local `container_contract-81ad24c7e35b8abc` ont réussi. L’achat est refusé sans débit pour un sac trop petit, accepté avec la capacité suffisante, puis l’ancien devis est refusé et la reprise acceptée. La réservation d’atelier, la reprise, l’annulation et la production unique ont également été vérifiées. La carte ne contient aucune offre marchande. Seul l’état vide du simulateur a été contrôlé dans le Studio. Le chargement d’une offre existante, la persistance des modifications et l’export restent à qualifier.

## N35–N40 · État de la version de travail du 30 décembre 2026

**N35 · Interfaces.** Dans Projet, rechercher un nom ou « écran 02 » ouvre directement le plan de travail de l’interface. Le sélecteur et la recherche utilisent la même liste et le même état. Sur Tidewater island, les 34 recherches ont ouvert le bon écran. Les 2 188 éléments affichés sur les pages initiales ont les mêmes identifiants en présentation classique, sans doublon par écran. Les sept pages des réglages ont été ouvertes. L’inventaire a été inspecté à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. Capture locale conservée dans `Preuves-et-analyses/gate10/N40/atelier40.png`. Les actions du jeu et du lanceur restent à qualifier ligne par ligne.

**N36 · Assistance.** Actions du projet donne accès aux profils, à la recherche et aux permissions MCP. Sur un service local absent, le Studio signale la connexion impossible et permet de revenir à l’édition manuelle. Fermer le panneau conserve la demande, son annulation reste explicite. Aucun envoi de carte, aucune génération distante. Le test existant du client MCP et de l’approbation exacte a été rejoué sur le binaire en cache.

**N37 · Essai et livraison.** Le volet Essai et livraison rejoint le départ de zone et les deux exports existants. L’essai des cartes importées avec `forge-module` prépare un paquet privé dans la session, vérifie la révision du module avant le démarrage et sépare les parties du cache. Sur Tidewater island, le jeu a atteint l’état prêt et enregistré une partie par F5. Après F9, la première relance a confirmé la reprise mais a été fermée à l’image 142 avant la fin de la préparation de l’environnement. Au contrôle suivant sur la même sauvegarde, le rendu était prêt de l’image 157 à 480, la simulation prête et la reprise confirmée sans erreur. Le Studio a récupéré la carte sauvegardée et retiré le paquet temporaire et son cache à la fermeture. Le journal signale un double enregistrement du chargeur GLB et des lectures GPU tardives à la fermeture. Les contrôles existants d’annulation de paquet et de retour arrière d’installation ont été rejoués sur les binaires en cache.

**N38 · Stabilité.** En ouvrant la vue Vulkan depuis le document d’interface, le Studio retrouve la carte sans panneau supplémentaire dans la vue 3D. Sur Tidewater, la vue a signalé 18 649 instances de végétation, 6 objets de surface et de l’eau. Le retour au terrain WebGPU sans retouche a réussi sans erreur au journal.

Pour un paquet Studio Windows privé, `scripts/delivery/build_delivery.py` accepte ensemble `--studio-vulkan`, `--studio-vulkan-proof` et `--studio-vulkan-proof-sha256`. Le profil release, la commande Cargo, la provenance et le fichier sont contrôlés. Sans ces options le paquet reste compatible WebGPU. Deux tests de livraison sur fichiers de contrôle couvrent la présence, l’absence et le rejet des entrées invalides. Aucun installateur produit. Sur la RX 7800 XT en développement, 20 alternances des écrans 02 et 15 par présentation, avec deux rafraîchissements par mesure, ont donné 116 ms en moyenne et 177 ms au p95 dans l’atelier, 145 ms et 254 ms en classique. Cette mesure courte sur le même binaire ne qualifie ni le rendu 3D ni un gain de performance.

**N39 · Parité.** `python scripts/Check-StudioReplacement.py` rapproche les sources courantes du relevé N25. Il contrôle les points d’entrée, les commandes, les composants et les écrans. Le relevé des 3 279 lignes de N25 (191 sources, 227 composants, 312 montages) ne signale aucun manque selon ce contrôle, avec deux déplacements pris en compte et six composants supplémentaires. Les totaux statiques ne prouvent pas le comportement des commandes. Compilation de développement native et WASM réussie dans le checkout Rust partagé avec modifications locales et fichiers non suivis, HEAD observé `8b3865bb` pendant les essais. Aucun verdict de livraison sur ce commit seul.

**N40 · Retour arrière.** Projet → Présentation classique, puis Revenir à l’atelier, sans changer de document ni de moteur graphique. Le brouillon « Sac de voyage » de l’écran 02 a survécu aux deux changements et a été abandonné sans écriture sur la carte. La bascule définitive reste suspendue aux critères ci-dessous, dont les parcours sur un second module, l’installation hors checkout, la session partagée autorisée, les budgets graphiques et la décision du propriétaire. Aucun ancien accès retiré.

<a id="interfaces"></a>
## Interfaces de jeu · Conditions de conservation

**Accès à maintenir** depuis Objets → Personnages, objets et objectifs → Interface en jeu, puis depuis l’espace **Interfaces**. Les deux accès partagent le même état, la même sélection et le même historique. Conserver les documents de zone, les clés stables et les contrats [ADR-0098](../ADR/ADR-0098-interfaces-jeu-et-projections.md) et [ADR-0099](../ADR/ADR-0099-style-elements-interface.md). Une décoration ne peut pas accorder une action au joueur.

Le [guide de l’auteur](../design/tidewater/README.md#modifier-les-écrans-dans-le-studio) et le [domaine commun](../../crates/forge_gameplay/src/creator/game_interface.rs) servent de références. Le relevé historique de 2 366 sélections puis 2 368 après deux ajouts dépend du projet. Comparer les ensembles de clés et leurs propriétés à données identiques, y compris les pages secondaires. Un total égal peut masquer la disparition d’une commande.

| Domaine | Comportement minimal à préserver |
|---|---|
| Navigation | Les 34 écrans, leurs pages et séries, la recherche, la sélection par liste, plan ou rendu, y compris les éléments recouverts ou conditionnels. Préserver les sept vues de réglages. |
| Disposition | Déplacement à la souris, Échap, flèches et Maj, décalages en millièmes, dimensions indépendantes de 25 à 300 %, superposition de −20 à +20, rotation et opacité. Vérifier les cibles après redimensionnement. |
| Style | Titre, largeur générale de 75 à 125 %, palette, ornements, angles et côtés, police, corps, ombre, libellé et icône. Copier taille ou teinte entre écrans, respecter l’héritage et les valeurs dynamiques. |
| Création | Texte ou image PNG/JPEG/WebP, remplacement, duplication décorative, masquage, suppression, groupes et dissociation sans saut de position. Contrôler les bornes actuelles de 64 ajouts et 512 éléments personnalisés par écran, 512 px et 256 Kio par image. |
| Présentation | Survol, respiration, flottement, balancement, durée et amplitude. Portraits 3D sur 02, 03, 16, 17, 19, 20, 21 avec angle, inclinaison, zoom, lumière et rotation. Ne pas déplacer la caméra du monde. |
| Aperçus | Plan de travail, rendu moteur du brouillon, vue joueur, fond d’essai temporaire, navigation dans les 12 vues animées, pause et reprise. Le rendu fixe de référence en 1080p ne valide pas les états réels du jeu. |
| Réversibilité | Réinitialiser une propriété, un élément, un écran ou l’ensemble avec revue. Rouvrir les éléments v1, v2 et v3, préserver les valeurs par défaut et les images embarquées. Vérifier l’historique, l’export, puis l’application hors du checkout. |

**Premier scénario transversal.** Sur une carte existante, modifier le groupe Vie et une image du sac 02, appliquer, puis sculpter une petite zone en Vulkan. Annuler la sculpture seule. Vérifier que le sac garde ses retouches. Rétablir, sauvegarder, rouvrir en WebGPU et comparer données et rendu. Refaire dans l’ordre inverse en modifiant le menu 15. Enfin, conserver un brouillon non appliqué puis changer de vue. Le Studio doit proposer sa reprise ou empêcher la transition en expliquant comment le conserver. Injecter une révision concurrente et vérifier le refus.

<a id="ecrans"></a>
### Matrice des 34 écrans

L’accès aux 34 écrans a été vérifié sur Tidewater. Chaque ligne reste **à qualifier en situation** pour le remplacement. Les noms suivent le sélecteur Rust. Pour chacune, relever la condition d’accès, une propriété réellement modifiable, la conservation après réouverture, l’action réelle et le cas indisponible ou refusé. Ne jamais fabriquer de droit ou de contenu pour rendre une ligne verte. Qualifier les variantes partagées quand leur contexte est autorisé.

| ID | Écran | Contrôle distinctif en plus du contrôle commun |
|---|---|---|
| 01 | Exploration | Bandeau, jauges et raccourcis sans masquer la scène. |
| 02 | Inventaire et équipement | Sac vide puis rempli, case 25, texte long, survol et commande d’objet. |
| 03 | Personnage | Valeur et maximum séparés, contour, remplissage et cadrage du portrait. |
| 04 | Techniques | Conserver l’affectation des techniques et leurs indisponibilités. |
| 05 | Grimoire | Déplacer le livre et une illustration séparément, feuilleter et vérifier les sorts préparés. |
| 06 | Journal | Feuilleter, suivre la quête du Sceau et vérifier la reprise après obtention de l’objet. |
| 07 | Carte locale | Garder les repères découverts et les informations encore cachées. |
| 08 | Dialogue | Conserver le cadrage d’exploration, les réponses longues et les conditions de choix. |
| 09 | Commerce | Prix, stock, quantité, devis et fonds insuffisants. |
| 10 | Artisanat | Recette connue, ingrédients présents puis manquants. |
| 11 | Alchimie | Conserver le choix des composants et le résultat autorisé par la recette. |
| 12 | Pause | Retrouver le focus en revenant au jeu et respecter les règles de session. |
| 13 | Sauvegardes | Présenter les emplacements vides et occupés, reprendre la bonne partie. |
| 14 | Préférences | Parcourir les sept vues, conserver les préférences locales et le retour clavier. |
| 15 | Menu principal | Comparer Jouer et Reprendre dans le vrai lanceur avec la présentation de la carte de départ. |
| 16 | Identité et caractéristiques | Ajuster le portrait et vérifier les caractéristiques pendant la création. |
| 17 | Compétences initiales | Répartir les points initiaux et respecter le budget. |
| 18 | Catalogue des compétences | Retrouver une compétence et lire sa description longue. |
| 19 | Talent initial | Préserver la sélection et les conditions d’accès au talent de départ. |
| 20 | Apparence | Ajuster la caméra du modèle sans modifier le personnage ni sa position en jeu. |
| 21 | Finalisation | Relire les choix, revenir en arrière et vérifier la création effective. |
| 22 | Catalogue des talents | Distinguer talents accessibles et prérequis manquants. |
| 23 | Progression | Conserver les choix de progression acceptés après reprise. |
| 24 | Groupe | Sélectionner le bon compagnon après réorganisation du groupe. |
| 25 | Ordres | Vérifier le destinataire de l’ordre et le refus sans autorité. |
| 26 | Relations | Préserver la relation du compagnon sélectionné et les valeurs non révélées. |
| 27 | Combat | Distinguer cible valide et cible hors portée, vérifier les raccourcis. |
| 28 | Fouille | Identifier la bonne dépouille et gérer une fouille vide. |
| 29 | Coffre | Vérifier la quantité restante après transfert et la capacité du sac. |
| 30 | Proposer un échange | Vérifier l’identité du destinataire, le contenu offert et l’annulation. |
| 31 | Recevoir une offre | Accepter ou refuser une offre, rejeter une proposition devenue obsolète. |
| 32 | Campement | Présenter le repos autorisé et le motif d’interdiction. |
| 33 | Secours | Vérifier les actions selon l’état du personnage et les droits de secours. |
| 34 | Factions | Séparer réputation connue, inconnue et faction suivie. |

<a id="contrats"></a>
## Contrôles techniques de couverture

Référence relevée dans les sources du checkout. Ces listes permettent de détecter les oublis lors d’un changement de commande. Elles ne suffisent pas à démontrer l’accès depuis le Studio. Un renommage exige une correspondance documentée. Réexaminer toute nouvelle entrée avant N39.

| Source | Lots concernés | Identifiants à rapprocher des parcours |
|---|---|---|
| [Commandes Tauri](../../apps/forge_studio/src/main.rs) · 24, dont Vulkan | N36 · Assistance | `search_assistant_assets`, `execute_mcp`, `execute_assistant`, `manage_assistant_profiles` |
| Tauri | N28–30 · Édition et import | `execute_studio_command`, `read_module_resources`, `execute_asset_import`, `import_module_package` |
| Tauri | N35/37 · Livraison et aperçu | `export_module`, `export_game`, `preview_interface`, `cancel_export` |
| Tauri | N29–30 · Import et bibliothèque | `run_aurora_gameplay`, `read_asset_library`, `read_asset_model`, `read_asset_physics`, `read_asset_particles`, `read_asset_attestations`, `read_asset_saved_attestations` |
| Tauri | N27/37 · Vues et lancement | `edit_vulkan`, `launch_native_game`, `launch_exported_module`, `native_game_running`, `native_game_diagnostics` |
| [StudioCommand](../../apps/forge_studio/src/lib.rs) · 15 familles | N28–30/33/36 · Ressources et reprise | `ReviewAssetSubstitution`, `LocalQuestRepair`, `RecentProjects`, `DraftRecovery`, `ModuleResources` |
| StudioCommand | N26–31 · Sources et atelier | `ReadVegetationSource`, `ReadTerrainSource`, `Atelier`, `CloseWindow`, `Reconciliation`, `Workspace` |
| StudioCommand | N28/31/37 · Session et sélection | `Authoring`, `GameSave`, `SelectEntity`, `SceneSummary` |
| [AuthoringRequest](../../crates/forge_project/src/authoring.rs) · 27 opérations | N29/37 · Ouverture et préparation | `CreateZone`, `Create`, `Open`, `OpenManaged`, `Inspect`, `PreparePlaytest`, `ListZones` |
| AuthoringRequest | N28 · Reprise et révision | `ReadHistory`, `InspectRecovery`, `Recover`, `Preview`, `Apply` |
| AuthoringRequest | N28–29 · Migration et édition | `PrepareZoneMigration`, `BeginZoneMigration`, `PreviewZone`, `ApplyZone` |
| AuthoringRequest | N28–29 · Module et historique | `PreviewModuleCreator`, `ApplyModuleCreator`, `PreviewModuleHistory`, `ApplyModuleHistory` |
| AuthoringRequest | N28/37 · Archivage et essai | `ReviewZoneCompaction`, `CompactZoneArchive`, `Save`, `Close`, `StartPlaytest`, `StartPlaytestAt`, `StopPlaytest` |
| [ZoneCorrections](../../crates/forge_project/src/zone_authoring.rs) · 22 champs | N31–35 · Scène et jeu | `scene_look`, `wind`, `gameplay_visuals`, `physics`, `source_object_edits`, `gameplay` |
| ZoneCorrections | N31 · Végétation | `imported_plant_placements`, `imported_plant_offsets`, `vegetation_exclusions`, `promotions`, `species` |
| ZoneCorrections | N29/31/37 · Identité, départ et sol | `start`, `name`, `base_elevation_m`, `height_deltas`, `material_overrides`, `density` |
| ZoneCorrections | N30–31 · Objets et tracés | `placements`, `derived_texture_pins`, `paths`, `rivers`, `buildings` |

Pour N28, comparer la structure typée et les empreintes des contenus inchangés. Descendre dans `gameplay` jusqu’aux clés d’interface, aux relations et aux références des ressources. Vérifier séparément l’identité de base et les révisions. Une simple différence d’écriture décimale du JSON n’établit pas une perte. Un changement inattendu de valeur, d’identifiant ou de comportement bloque la suite du parcours.

### Validation ciblée

- **Pendant les travaux**, sélectionner le parcours modifié et ses dépendances. Utiliser les cartes sauvegardées existantes en lecture ou par brouillon réversible. Pour la 3D, reprendre `Preuves-et-analyses/gate10/N24/reprise.json` sans reconstruire les ouvrages. Conserver cette source intacte. Utiliser un vrai projet configuré pour les contrôles d’interface.
- **Avant la bascule**, compléter les preuves manquantes sur Visual Valley, Tidewater et un second module indépendant. Inclure une carte importée, un projet antérieur compatible, un lancement sans IA et un retour à WebGPU après indisponibilité de Vulkan. Contrôler les surfaces touchées à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160, au clavier et à la souris.
- **Performances**, utiliser la RX 7800 XT vérifiée pour chaque processus. Fixer scène, caméra, trajet, réglages, profil de compilation et conditions de chauffe. Mesurer ouverture, changement d’outil, latence des retouches, mémoire, moyenne, p95 et 1 % bas. Distinguer ouverture froide et reprise. Fixer les budgets d’après la référence avant comparaison. Ne pas utiliser les deux mesures N24 non appariées comme seuil de parité.
- **Preuves**, relever la révision, les entrées modifiées et non suivies, les versions, le statut par parcours et les limites. Réutiliser les résultats dont les entrées restent valides. Une compilation, un menu visible ou un appel direct au moteur ne valide pas un parcours d’auteur. Ne pas dupliquer les builds et les captures intermédiaires.

## Vérifications de remplacement du 30 décembre 2026

**État initial du 30 décembre.** Les blocages de livraison relevés ici ont fait l’objet du [rejeu du 31 décembre](#livraison-n40). Les projets d’origine et les accès classiques sont conservés.

| Parcours | Résultat observé | Limite |
|---|---|---|
| Projet antérieur | Ouverture sans IA de « Camp et cour - Seuil RES-11 », carte « Essai temporaire MON-11 ». Un dossier de brouillons Vulkan volontairement inaccessible laisse le terrain WebGPU visible. Après rétablissement, le même projet s’ouvre en Vulkan. Retour au Studio avec aperçu de relief de 29 points, abandon et état sauvegardé. Empreinte du fichier de projet inchangée. | Le message de refus contient encore le détail technique Windows. Les règles de jeu sont désactivées sur cette carte. |
| Visual Valley | Le composant du Studio a ouvert les six commandes de la sauvegarde N24 dans une fenêtre hôte de contrôle. Sortie sur terrain sec après contournement de 6,54 m, contrôle de l’aperçu, application, conflit, sauvegarde, réouverture et annulation. Retour identique après décodage et comparaison du contenu, empreinte `d6485258723de03e12a78e2fe0e01c79aab80bd9606917bf6535de3fe9116663`. | Ce contrôle intégré à la sonde ne remplace pas un parcours utilisateur complet. |
| Performance du Studio | Même terrain, canevas WebGPU de 1 227 × 708, 30 rafraîchissements de chauffe puis 300 avec activité du pointeur simulée. Classique puis atelier, respectivement 26,72 et 26,89 ms de moyenne, 33,4 ms au p95 pour les deux, 29,94 et 29,67 rafraîchissements/s pour le 1 % bas. Les séries sans activité sont exclues car le mode repos espace les rappels de 500 ms. | Cadence des rappels de la WebView, compilation concurrente, aucune mesure de présentation GPU. |
| Performance Vulkan | Sur la RX 7800 XT en développement, 2 161 trames sur la reprise N24 à 1 920 × 1 080, moyenne 32,30 ms, p95 40,48 ms, 1 % bas 4,0 images/s. | La sonde inclut les attentes de capture et les changements de scène après les cinq premières secondes. Il manque une mesure appariée de référence hors captures. Les nuages expérimentaux et la pression sur le nombre de textures restent signalés. |
| Installation | Contrôle d’intégrité du compagnon après mise à niveau, refus d’un fichier altéré, retour à la version WebGPU seule avec conservation du projet. | Paquets inertes. Le dernier Studio release local date du 28 décembre et précède la refonte. |

| Interfaces Tidewater | Le Studio a obtenu 39 images non uniformes sur la Radeon avec le moteur du kit, une pour chacun des 33 écrans concernés et six pages supplémentaires de préférences. Pour le menu 15, le changement de variante Jouer/Reprendre a été contrôlé dans le plan de travail. Les 34 titres modifiés ont été relus en ordre inverse puis soumis à l’examen en une opération et abandonnés sans application. | Plusieurs vues utilisent des exemples ou l’état initial. Les actions conditionnelles et partagées, le rendu final du lanceur et la sauvegarde de ces titres depuis l’interface restent à démontrer. |
| Export et exécution | Refus attendu pour Camp et cour, deux cartes sélectionnées sur trois. Export privé du projet « Jeu de qualification » depuis le Studio. Installation par Forge Delivery sous D:/temp avec profil séparé, vérification, exécution directe avec les paramètres du plan de module et le profil Radeon. Projection prête des trames 65 à 1 121, 69 pipelines sans échec, simulation prête et fermeture normale à 1 058 ticks. Désinstallation terminée. | Le jeu a été exécuté séparément du lanceur. Le plan générique de lancement refuse légitimement le produit autonome sans verrou. Aucun essai joueur sur une machine vierge. |

### Défauts et conditions de reprise

- L’hôte de développement doit utiliser `apps/forge_studio/tauri.shared.conf.json` avec le frontend commun. Le manifeste de `dist` du 28 décembre ne correspondait pas au kit du 30. Après recompilation de l’hôte en configuration partagée, les 445 fichiers déclarés correspondent aux empreintes. Huit fichiers de licences supplémentaires du dossier de développement ne figurent pas dans ce manifeste.
- Le lanceur du paquet installé échoue à `--verify-distributable`, `--verify-solo-roundtrip` et `--verify-solo-passages`. Le lanceur autonome reconstruit avec le frontend généré par `build-aube.mjs` et la configuration relative de `game_kit.standalone_tauri_config` réussit les trois sondes et la vérification de livraison. Son empreinte est `b74e4eaa3d84781c821aa2ac8acfc79b65ad4688ad48c6504c64312a0e150560`. Il reste distinct du kit utilisé par les autres travaux.
- Le contrôle optionnel de [Check-StudioReplacement.py](../../scripts/Check-StudioReplacement.py) avec `--windows-kit-sha256` et l’empreinte approuvée du manifeste Windows de développement vérifie les empreintes des deux exécutables et de l’index, exécute la sonde d’interface du lanceur et compare les dépendances résolues hors ligne. Sur `beceb05a64edb5c26fb2f2eb5394352250ca91b2889a5523301bec2f38f587bf`, échec confirmé. L’index du moteur compte 505 identifiants pour 529 actuels, 41 absents et 17 anciens. Le lanceur en compte 298 dans les deux cas, avec 11 remplacements. Ces écarts incluent des chemins locaux et des changements de version. Les derniers justificatifs locaux retrouvés du 28 décembre ne permettent pas de valider la composition actuelle.
- Refaire les notices et les preuves de compilation release du lanceur, du moteur et du Studio sur les mêmes entrées stables. Réassembler le kit privé selon la [procédure de livraison](../../scripts/delivery/README.md), puis contrôler le candidat installé, les lancements par Jouer et Reprendre sous [ADR-0094](../ADR/ADR-0094-qualification-radeon-privee.md), les budgets de rendu et les parcours d’auteur en situation. Ne pas remplacer un exécutable isolément dans le kit.
- Une fermeture automatisée après les 39 rendus a échoué avec `failed to send message to the webview`. Le processus d’essai seul a été arrêté après abandon du brouillon. Les deux fermetures suivantes, ciblées sur la fenêtre principale, ont réussi. L’origine de cet incident reste à isoler.

### Portée des preuves

Branches de travail Rust à `8b3865bb` puis `643337c8`. Relevé intermédiaire du manifeste partagé sur la seconde révision, 8 250 chemins suivis, 185 modifiés, 110 non suivis, 3 869 entrées de compilation. Les binaires testés ne constituent pas un lot release homogène. Captures locales dans `Preuves-et-analyses/gate10/N40`, fichiers `apercu-camp.png` et `valley-retour.png`.

94 tests ciblés projet et monde, 11 suites de règles de jeu, 8 tests du module, 28 de validation de la projection et 12 d’installation réussis. Format et Clippy ciblés sur les tests de livraison conformes. 106 tests Python de livraison réussis, trois ignorés. Sur binaires de test en cache, 97 tests du moteur natif et 13 du lanceur réussis. Un autre scénario natif exige une route de rejeu épinglée et reste ignoré. Le comptage N25 signale zéro différence structurelle sur les 3 279 lignes. La qualification des usages demeure distincte.

<a id="livraison-n40"></a>
## N40 · Rejeu du 31 décembre 2026

**Le Studio installé peut exporter un jeu privé, le lancer, sauvegarder et reprendre.** La présentation classique reste accessible. Le lot Windows de qualification inclut une option Radeon réservée aux essais locaux. Il est exclu de la redistribution.

Les premiers reçus ont été refusés lors de modifications simultanées du moteur et des outils. Le dernier lot a passé les six étapes sur le même inventaire du checkout partagé, avec modifications locales. Sa référence est `1bcbd87c`, son manifeste de sources est `1d7123afc341c70d8cfdb376d51e79c35cad1e2e6fa4242e39f3cc69a17643a0`. La référence Git seule ne reproduit pas ces entrées.

| Épreuve | Observation |
|---|---|
| Notices | 751 identités distinctes couvertes. Les six ensembles se recoupent. Jeu 529, lanceur 298, Studio Windows 450, interface WebGPU 507, vue Vulkan 662 et outil de livraison 84. Vérification des textes, des références et des empreintes. Cinq manifestes Forge diffèrent des justificatifs historiques. Le reçu décrit les écarts sans renouveler les autorisations. |
| Kit final | 451 fichiers, 186 680 681 octets. L’inventaire complet du kit de développement correspond à celui du paquet. Les anciens fichiers supplémentaires ont été conservés avec le précédent kit dans le point de retour. Les trois sondes du lanceur installé ont réussi, y compris les passages solo. |
| Installation | Installation et vérification par le service de livraison dans un dossier temporaire hors dépôt. Le contrôle `launch-plan editor` refuse correctement le démarrage sans verrou. Pour sélectionner la Radeon, lancement direct du binaire installé dans son répertoire, avec le projet existant de qualification et son interface embarquée, sans serveur de développement. La commande de lancement standard sous verrou reste à vérifier avec un profil graphique compatible. |
| Carte | Depuis la carte sauvegardée, ouverture du composant Vulkan installé, retour par le bouton de la vue vers WebGPU, état sauvegardé sans erreur affichée. Fermeture normale de la fenêtre principale. |
| Export | Export depuis le Studio installé. Le candidat contient le manifeste attendu et le lanceur corrigé. Installation et vérification du jeu et du module dans un profil temporaire distinct sous `.build/tmp`, condition de l’ADR-0094. |
| Jeu | Bouton Jouer, sauvegarde F5 au premier lancement, fermeture, bouton Reprendre. L’intention de reprise contient le SHA-256 exact de la sauvegarde. Les deux rapports indiquent un jeu prêt et une sortie réussie sans erreur de simulation. Le second confirme la reprise. Les installations de contrôle ont été désinstallées. |
| Graphisme | ANGLE sur la RX 7800 XT dans le Studio. Les deux journaux du jeu confirment Vulkan sur AMD 1002:747e. Les compteurs du jeu et de la vue native montrent aussi une activité sur la Quadro P2200 qui pilote l’écran principal. Aucune activité 3D de ces processus relevée sur la RTX 4080 aux instants mesurés. L’exclusivité GPU et les budgets ne sont pas établis. |

### Reproduction et contrôle des entrées

Les reçus locaux sont sous `Preuves-et-analyses/gate10/N40/installation`. Le script [refresh_game_notices.py](../../scripts/delivery/refresh_game_notices.py) réutilise un dossier précédent authentifié, son manifeste de sources et les suppléments d’un kit épinglé. Il attend un dossier de preuves contenant `source-inputs.json`, sans bundle préexistant. Il refuse un changement du graphe du jeu ou du lanceur qui exige une nouvelle collecte. L’assemblage utilise ensuite le bundle, le reçu candidat, le graphe et l’audit Studio de ce dossier. Le contrôle [Check-StudioReplacement.py](../../scripts/Check-StudioReplacement.py) avec `--windows-kit-sha256` vérifie le kit partagé. Les 3 279 lignes de l’inventaire N25 concordent toujours avec les déclarations.

| Entrée du lot privé | SHA-256 |
|---|---|
| Manifeste du kit | `268165844a650e5cdb7dc4b4895a4fc84da5830736bf5329beff1a2615c7d752` |
| Lanceur installé | `391c15c13adcb72d3835634816d605c2ddef605fdcf43dbd116f47316406d071` |
| Paquet Studio | `b35db82e40801ce3633396a23517706d17462412beb2d33b861830abbad301cb` |
| Jeu exporté | `e3e1061e053128c22020814b161659899755d9986706df945122173425c4be7f` |

**Décision en attente.** Le résultat lève le défaut de livraison privée du 30 décembre. Il reste à démontrer les usages des 34 écrans dans leurs états réels, la conservation croisée des retouches sur un second module, les parcours partagés autorisés, le démarrage standard et les budgets comparables. L’auteur doit ensuite statuer sur la bascule. Aucun retrait d’accès classique ni passage de gate.

### Contrôle du 31 décembre 2026 sur le Studio installé

Paquet Windows privé `1.2.13-n40-private`, SHA-256 `b35db82e40801ce3633396a23517706d17462412beb2d33b861830abbad301cb`. Le relevé du checkout partagé à l’ouverture du contrôle sur `089524e8` compte 8 268 fichiers suivis, 189 modifiés et 106 non suivis. Parmi les 3 870 entrées de compilation, seul `tools/forge_delivery/src/launch.rs` différait du manifeste du lot, par une sonde temporaire de test. Les travaux parallèles ultérieurs ne sont pas qualifiés ici.

**Installation et ouverture.** Installation neuve vérifiée, espace auteur temporaire alimenté avec les documents existants du jeu de qualification. Le contrôle a utilisé `start_with` pour l’entrée `editor`, sous verrou, avec vérification du chemin auteur et du nettoyage des variables WebView2. La sonde de test a ensuite fixé le profil isolé, le LUID Radeon et le diagnostic local avant de lancer le véritable exécutable. WebView2 et Bevy ont confirmé la RX 7800 XT. Cette preuve couvre l’admission et la session installée. Le manifeste standard retire `WEBVIEW2_*` et ne transmet donc pas la sélection Radeon du poste. Le lancement public sans instrumentation reste à qualifier sur un poste compatible. Ne pas assouplir le nettoyage.

**Édition des écrans 01 à 34.** Sur le module indépendant `9985f65d-87d1-5125-b127-8297f559afdf`, carte `fa201c1c-f2a2-5957-9efc-524d083b27a7`, changement du titre et de sa couleur pour chaque écran, vérification de l’aperçu du titre et du sélecteur d’éléments, examen, application et sauvegarde. Relecture conforme dans les deux présentations, puis dans l’atelier après les retouches suivantes. Aucun échec sur les 34 titres et couleurs. Les manipulations automatisées dans la WebView ne couvrent ni le clavier physique ni les conditions de jeu du tableau ci-dessus.

| Révisions | Vérification |
|---|---|
| 3 → 4 | Après les 34 personnalisations, sculpture en Vulkan puis examen côté Studio, application, annulation et rétablissement. Seul `height_deltas` diffère sur les corrections, avec 38 points. Base identique. Le module privé exporté contient les 45 435 octets exacts de l’archive de révision 4. |
| 4 → 5 | Sur le sac 02, déplacement horizontal du groupe Vie de 6 unités, ajout de l’icône du Studio et décalage de 11 unités. L’aperçu en attente bloque Vulkan avec consigne d’appliquer ou d’abandonner. Seul `gameplay` change. |
| 5 → 6 | Deuxième sculpture, annulation puis rétablissement. Les deux décalages et l’image restent présents après réouverture. Seul le relief change, avec 75 points au total. |
| 6 → 7 | Modification du titre du menu 15 après la sculpture. Seul `gameplay` change. Relecture des 34 écrans, des 154 entrées du sac dont l’image ajoutée et des deux décalages. |

**Cadence en activité.** Même carte et même taille de canevas entre présentations, 30 rappels de chauffe puis 300 avec mouvement de pointeur simulé. Chaque cellule donne la moyenne et le p95 en ms, puis le 1 % bas en rappels/s. Le 4K est une taille cliente virtuelle. Ces rappels ne mesurent pas la présentation GPU.

| Fenêtre | Canevas WebGPU | Classique | Atelier |
|---|---|---|---|
| 1 920 × 1 080 | 1 227 × 741 | 25,61 / 33,4 / 29,94 | 25,72 / 33,4 / 29,88 |
| 2 560 × 1 440 | 1 796 × 1 101 | 25,28 / 33,4 / 29,94 | 25,94 / 33,4 / 29,94 |
| 3 840 × 2 160 | 3 076 × 1 821 | 24,89 / 33,3 / 29,94 | 24,44 / 33,3 / 29,94 |

**Vulkan installé.** Deux parcours de la scène locale `Preuves-et-analyses/gate10/N24/reprise.json` à 1 920 × 1 080, après cinq secondes de chauffe, sans capture ni attente de capture. Même carte, parcours automatisé et binaire installé. Bevy confirme AMD 1002:747e. Les deux passages vérifient la sortie de l’eau, le pont aller-retour, la restauration du contenu, puis le conflit de révision, la sauvegarde, la reprise et l’annulation par l’hôte Studio. Le premier processus a atteint 1,63 Go de mémoire résidente au relevé, hors enfants.

| Passage | Trames | Moyenne | p95 | 1 % bas |
|---|---:|---:|---:|---:|
| 1 | 2 597 | 26,47 ms | 31,86 ms | 3,8 i/s |
| 2 | 2 675 | 25,93 ms | 29,37 ms | 3,7 i/s |

Les fortes pauses se reproduisent sans capture. La mesure inclut les transitions et la simulation. Elle ne localise pas le coût. La charge du poste partagé varie. Aucun budget de parité validé. La vue native indique aussi « Visual Valley » sur la carte indépendante malgré l’ouverture du bon document.

**Réactivité à 1 920 × 1 080.** Quatre cycles de chauffe puis vingt mesures dans chaque présentation, sans relance artificielle du pointeur. Alternance 02/09 et modification temporaire du titre, avec contrôle du texte après deux rappels d’affichage. Moyenne et p95 en ms. L’atelier a été mesuré en premier. La temporisation au repos est incluse, ce qui empêche d’isoler le temps de calcul d’une commande.

| Présentation | Changement d’écran | Aperçu de titre |
|---|---:|---:|
| Atelier | 192,2 / 313,9 | 180,9 / 506,2 |
| Classique | 534,8 / 708,1 | 999,0 / 1 567,2 |

**Contrôles complémentaires.** Les exécutables de test en cache ont donné 19 succès sur la présentation native, 32 sur les échanges et le combat de groupe, 36 sur le client de commerce, les actions du groupe, les préférences, la narration et le solo. Deux relectures solo sont restées ignorées par défaut et demandent des descripteurs de parties exportées. Ces binaires locaux antérieurs ne qualifient pas le paquet. Le contrôle distinct de lancement sous verrou a réussi jusqu’à la fermeture normale avec avertissement de brouillon. Désinstallation de l’essai privé.

**Bascule suspendue.** Les 34 propriétés de titre et de couleur sont vérifiées dans l’éditeur. Restent les actions réelles et refus par état de jeu, dont les parcours partagés autorisés, la carte importée, le clavier, les mesures de démarrage à froid et en reprise, les budgets de fluidité et le lancement standard sans sonde. Corriger aussi l’intitulé de carte de la vue native. Conserver les deux présentations et WebGPU en attendant ces preuves et la décision du propriétaire.

### N40 · Contrôle en jeu du 31 décembre 2026

**34 écrans observés** sur la Radeon RX 7800 XT, dont 31 en solo, deux en coopération sur boucle locale et un dans le lanceur. Ces observations complètent les 34 relectures de titres et de couleurs du Studio. Elles portent sur plusieurs modules et versions. La matrice des variantes ci-dessus reste la référence pour la parité complète.

| Écrans | Observation en situation |
|---|---|
| 01–08 | Sur l’export Tidewater puis sur la carte de qualification, exploration, sac vide puis rempli, portrait et jauges, technique de soin, sort de protection, journal vide puis quête du Sceau active après réponse à l’intendant, carte et position du joueur. |
| 09–14 | Quantités 1 et 2 chez le marchand, recettes d’atelier et lancement d’une potion, pause, sauvegarde vide puis occupée. Au clavier, préférences F3, profils F2 et cinq pages avancées. Après défilement dans les actions, le cadre reste fixe et la page suivante repart en haut. Contrôle du titre Artisanat à 1 920 × 1 080, 2 560 × 1 440 et 3 840 × 2 160. |
| 15 | Lanceur du kit installé avec le titre personnalisé « Les feux du port ». Jouer, F5, fermeture, Reprendre. Les deux rapports indiquent une partie prête, une sortie réussie et aucune erreur de simulation. Le second confirme « Sauvegarde reprise ». |
| 16–23 | Identité, répartition de 40 points, compétences principales et secondaires, catalogue, talent, apparence, retour depuis le récapitulatif et progression au niveau 2. Refus d’une création incomplète puis d’un talent sans prérequis. La silhouette de base limite le contrôle de caméra. |
| 24–29 | Groupe seul puis avec l’Éclaireuse, suivi, affinité visible de 22, attaque du garde au contact, fouille puis dépouille vide. Transfert du coffre vers le sac et disponibilité du dépôt. |
| 30–31 | Deux clients admis par le serveur local sur le terrain importé de Camp. « Troc au camp » en turquoise et « Offres du camp » en orange. Choix du joueur 2, offre d’un jeton, confirmation par le destinataire, inventaire de 0 à 1. Offre inverse annulée sans transfert. Liste des offres relue aux trois résolutions. |
| 32–34 | Refus de camper près d’un ennemi. Reprise d’une sauvegarde préparée par une commande de combat avec contact fourni par la sonde, stabilisation puis relèvement effectifs de l’Éclaireuse au clavier. Faction inconnue puis Guilde connue, sélection et suivi. |

La sauvegarde isolée du sac a été préparée par 25 transferts depuis un coffre. Le jeu affichait 25/64, la première case de la quatrième rangée et une description longue sur deux lignes. La campagne locale de Camp a enregistré trois propositions, une acceptation et une annulation. La dernière offre ouverte a servi au contrôle des résolutions. Les deux clients ont utilisé la RX 7800 XT. Il s’agit d’un essai local, sans validation du transport Internet.

Le refus de camper exposait le diagnostic technique à l’écran. La présentation fournit désormais une consigne en français et en anglais, tout en préservant le reçu. Les 20 tests de présentation native passent après cette correction, dont le contrôle bilingue. Le libellé corrigé reste à revoir dans le prochain kit. Les installations temporaires du Studio et du jeu ont été désinstallées.

**Sources et corrections.** Le relevé du moteur sur `089524e8` compte 8 268 chemins suivis, 203 modifiés, 106 non suivis et 3 870 entrées de compilation. Le kit privé décrit plus haut précède les correctifs. Les variantes temporaires utilisent la carte sauvegardée et les commandes de projet, sans modifier les sources auteur. La correction des clés numériques de progression permet une réouverture de l’archive complète avec historique, tête `658bd5cf3e9494092c42ad78d616b41c10c389df82b6f2e5857cca2e0344c352`. Le moteur de développement corrige le défilement et lit les titres et accents 30 et 31. Le module coopératif de contrôle provient de la zone Camp `651d5f09-dce7-5121-a36e-98438f537a55`. Le candidat privé du menu 15 utilise le kit `26816584…d752` et l’application `4506c5aef4296ed33c0c225f161710d0e862a5c1b8f89884e708f990d0c68560`.

**Démarrage.** Deux ouvertures du Studio installé via l’entrée editor du CLI privé selon [ADR-0094](../ADR/ADR-0094-qualification-radeon-privee.md), sans sonde WebView. L’atelier apparaît par défaut. La seconde ouverture prend 27,7 s jusqu’à la fenêtre, vérification du paquet comprise. Aller-retour de la carte sauvegardée entre WebGPU et Vulkan. Vérification distincte du binaire Vulkan corrigé aux trois résolutions, avec « Carte de qualification » dans le bandeau et dans le titre de fenêtre. Les cinq tests du service standard passent avec l’environnement normal, dont la migration du catalogue, le verrou et le refus d’un paquet altéré. Le profil temporaire explicite inhibe volontairement cette migration. Trois LUID invalides et une racine hors périmètre ont été refusés par la commande privée. Cinq tests de création de personnage et 32 contrôles des règles de groupe et d’échange réussissent.

**Décision en attente.** Le propriétaire affecte les saccades Vulkan à la [Gate 10](GATE10_PERFORMANCES_3D.md). Restent à qualifier ensemble un kit intégrant les corrections, le démarrage public sans option Radeon sur un poste compatible, et les variantes de la matrice non observées, notamment le survol de la case 25, la caméra d’un modèle habillé, les droits restreints, l’offre périmée et les valeurs de réputation. Le manifeste v3 efface les paramètres WebView hérités. Sur ce poste partagé, une ouverture sans sélection explicite ne garantit pas la Radeon. La présentation classique reste accessible pour le retour arrière et WebGPU reste disponible.

<a id="kit-windows-1214"></a>
### N40 · Intégration du kit 1.2.14 et démarrage standard du 31 décembre

Le Studio installé ouvre l’atelier par défaut. La vue Vulkan conserve les commandes flottantes et revient à la carte WebGPU. Le bouton « Présentation classique » permet de revenir à l’ancienne disposition dans la même session. Le report des saccades Vulkan en [Gate 10](GATE10_PERFORMANCES_3D.md) reste distinct de la vérification fonctionnelle.

**Lot vérifié.** Sur `089524e8`, le manifeste de travail partagé compte 8 268 chemins suivis, 214 modifiés, 106 non suivis et 3 870 entrées de compilation. Les six étapes de construction ont abouti avec les mêmes entrées. Le lot inclut des modifications parallèles qui restent hors du commit Studio. Les reçus locaux figurent sous `Preuves-et-analyses/gate10/N40/integration-31c`.

| Entrée | SHA-256 |
|---|---|
| Manifeste des sources | `780fe849cf24f8c2cff1d0cc738ee6e76ff0ada6ab1a584f73590f74a69d574f` |
| Manifeste du kit de jeu | `192c73db474244a5170af771594fdaaf7e9979a89c3995a21fb8f670f219a7de` |
| Paquet forge-studio.forgepack | `7913249b13b336d6bb718fdf9b12dff7e347ec87d6b87e96ee52d0f1b5193974` |
| Moteur forge-module.exe | `d813a828d0a444499323759eab786e7b5ab11e46ac1ee59b3b61cee589d556f5` |

Le kit de développement et le kit installé partagent le même inventaire de 451 fichiers. Le contrôle N25 retrouve 3 279 lignes, 227 composants de référence et 312 montages sans écart. Six composants supplémentaires sont recensés. Les notices couvrent les 529 dépendances du moteur et les 298 du lanceur. Le contrôle de structure ne démontre pas à lui seul l’utilisation de chaque commande.

**Ouverture et retour.** La commande `forge-delivery.exe launch ROOT editor` du paquet a ouvert l’atelier en 5,9 puis 6,2 secondes sur l’espace existant et en 6,3 secondes sur une installation hors dépôt, sous D:/temp, avec un espace auteur vide. Les mesures vont jusqu’à la fenêtre, vérification comprise. Le CLI standard a fonctionné sans argument de qualification, avec le profil WebView2 temporaire et le sélecteur numérique décrits dans [ADR-0094](../ADR/ADR-0094-qualification-radeon-privee.md). Les trois tests du profil et du sélecteur passent. Sur « Carte de qualification », contrôle de l’intitulé en Vulkan, retour WebGPU, présentation classique puis atelier sur la même carte, sans problème dans le journal. Bevy indique la RX 7800 XT. Les compteurs Windows montrent aussi une activité de la Quadro P2200. Aucune activité 3D de la RTX 4080 relevée sur la vue native.

**Compléments aux 34 observations en jeu.** Les contrôles suivants ont été rejoués avec le moteur du lot. Les autres écrans restent couverts par les observations précédentes sur plusieurs versions.

| Écrans | Résultat |
|---|---|
| 02, 32, 34 | Reprise après 25 transferts. Survol de la dernière case, cadre turquoise et texte long lisible. Refus de campement près d’un ennemi avec consigne en français. Guilde suivie avec les valeurs +42, +0, −5 et deux valeurs inconnues. |
| 15 | Export par le service natif avec le kit installé, installation du jeu privé, titre « Les feux du port », Jouer, F5, fermeture, Reprendre. Deux rapports prêts, sorties réussies, « Sauvegarde reprise », aucune erreur de simulation. |
| 16–22 | Sur le module Tidewater habillé, passage d’Identité à Apparence, rotation de face à profil puis retour de face, décor fixe. |
| 25, 33 | Trois commandes refusées par le domaine sur la partie de contrôle, avec sauvegarde identique après chaque refus. Un tiers tente de commander un compagnon puis de le secourir. Le joueur tente de se relever lui-même. Les 13 contrôles des menus coopératifs et les 32 contrôles de groupe, de combat et d’échange passent. |
| 30–31 | Deux clients locaux sur la Radeon. Annulation par l’expéditeur pendant la confirmation du destinataire. La confirmation disparaît et le serveur conserve une proposition, une annulation et aucun transfert. |

**Portée.** Le profil de test dirige explicitement la WebView vers la Radeon. Le choix automatique sur un poste vierge reste à observer. Le jeu et son lanceur ont été installés dans le périmètre privé imposé par ADR-0094. Le parcours d’export a appelé le service natif. Une recette auteur intégrale sur un seul lot et l’exécution du lanceur de distribution hors dépôt restent distinctes de ces essais. Les installations temporaires ont été désinstallées.

<a id="n41"></a>
## N41 · Vérification des interfaces après réinstallation du pilote

**Périmètre du 31 décembre 2026.** Branche `Rust`, base `6b0a91ab`, avec les changements locaux concurrents. Deux documents existants, sans modification des originaux. Les essais utilisent la Radeon RX 7800 XT, pilote Windows 32.0.32031.5009. Le kit privé 1.2.14 sert au contrôle des paquets et du lanceur. Les corrections ci-dessous sont dans le code de développement.

### Retouches et exports

Le [test du Studio](../../apps/forge_studio/tests/vulkan_documents.rs) modifie les 34 écrans dans une commande par document. Il change le titre, la couleur et la largeur, puis ajoute un texte avec position, taille, rotation, opacité, ordre et ombre. Il vérifie la prévisualisation sans écriture, le résultat de la commande, le refus d’une révision périmée sans mutation, l’annulation, la réouverture, le rétablissement et la seconde réouverture. Une largeur de 126 % est refusée.

Les deux documents passent le test. Après export privé par le service natif, les octets de `_forge-export/zone.json` correspondent à ceux de chaque archive rouverte. Le contrôle `module-check` du kit accepte les deux paquets. Pour Tidewater, la sonde a dû fournir les sources des modèles et les justificatifs de licence du catalogue en plus des ressources de rendu.

| Document | Zone | SHA-256 du paquet temporaire |
|---|---|---|
| Indépendant | `fa201c1c-f2a2-5957-9efc-524d083b27a7` | `c5d2d917a01d21550beebeb64c9da42f0f73f09333a2c74a50ddeeb650e5fea6` |
| Tidewater | `e620dd19-ead9-5913-a6d6-0f93109148c0` | `cd0f57c1158d8f9b3688c2993f5f96895d6536b415a793fd1e4bc36bced57e7e` |

### Rendu et corrections

Le moteur a produit les 117 vues attendues à partir de la zone Tidewater sauvegardée. Les 33 écrans natifs donnent 39 vues par résolution avec les sept pages de préférences. Les planches de contrôle ont été inspectées en 1920 × 1080, 2560 × 1440 et 3840 × 2160. Chaque vue contient au moins six éléments éditables. Aucun des 4 254 éléments remontés par le moteur n’est entièrement hors cadre. Le contrôle géométrique ne détecte pas à lui seul un texte tronqué ou un chevauchement partiel.

La suite de règles de jeu passe, ainsi que 100 tests de présentation native, 60 contrôles ciblés du jeu et deux exécutions du test d’archive du Studio. Les contrôles ignorés par défaut qui nécessitent les modules de passage et un itinéraire privé sont hors de ce décompte. Le rapprochement du kit privé retrouve les 34 écrans, 529 entrées du moteur et 298 du lanceur sans écart. La matrice initiale précède la distinction des titres des échanges. Les six bandeaux corrigés ont été rendus et inspectés à nouveau.

- Après réinstallation du pilote, la première lecture de l’écran 01 a donné une image uniforme. Dans les aperçus fixes et animés, le moteur redemande une image dans la limite d’attente existante si la texture est uniforme ou entièrement transparente. Une expiration reste une erreur.
- Les écrans 30 et 31 partagent la page des échanges. Le bandeau sans titre personnalisé distingue désormais « Proposer un échange » et « Offres reçues ». Le client coopératif applique la largeur du Studio à la largeur relative et au maximum en pixels. Les deux panneaux vides, sans destinataire et sans offre, mesurent respectivement 570 et 950 pixels à 75 et 125 % aux trois résolutions. Les contrôles restent visibles. Le test supplémentaire à 95 % passe en 1080p.
- L’écran 15 a été inspecté séparément dans le lanceur installé du jeu privé. « Les feux du port », Jouer, Charger une partie, Paramètres et Quitter apparaissent aux trois tailles. Les deux grandes tailles utilisent une surface WebView2 virtuelle capturée par portions au-delà du bureau physique. Le jeu temporaire a été désinstallé. Le parcours Jouer, F5 et Reprendre est celui documenté en N40.

### Échanges et reconnexion

Le serveur ne recalculait pas toujours une page demandée si la révision de la campagne restait inchangée. Le changement de page déclenche désormais une nouvelle projection pour le seul client concerné, sans modifier la campagne.

Deux [scénarios QUIC locaux](../../apps/forge_runtime/src/module_game/cooperative/server/tests.rs) passent. Le parcours de référence vérifie la notification quand le panneau est fermé, la confirmation après sauvegarde et la protection contre une double exécution. Le second ouvre deux offres pour la dernière unité, déconnecte le destinataire et le reconnecte au même siège. Les deux identifiants sont retrouvés. La page suivante est vide, le retour à la première page restaure les deux offres à révision identique. Une seule acceptation aboutit. La seconde est refusée puis l’expéditeur annule l’offre restante. Bilan vérifié sur le serveur, zéro unité chez l’expéditeur, une chez le destinataire et aucune offre ouverte.

### Rejouer les contrôles

Dans PowerShell, définir `$env:FORGE_INTERFACE_ZONE` sur le `zone.json` exporté, et `$env:FORGE_PREVIEW_ASSETS` sur la racine des ressources de prévisualisation contenant `avatars`. Utiliser le chemin du binaire de test indiqué par Cargo pour `$testRuntime`. Le [contrôle de rendu](../../scripts/Check-InterfaceFrames.py) attend la fin des exécutions de `forge-module.exe` et vérifie le nom de la carte retourné par le moteur. Il lit le document sans charger de partie.

```powershell
cargo test --locked --offline -p forge_studio --test vulkan_documents --features tauri/custom-protocol -- all_interface_edits_survive_history_and_reopening --ignored --exact
cargo test --locked --offline -p forge_runtime --features qualification --lib -- module_game::cooperative::server::tests::party_trade
python -B scripts/Check-InterfaceFrames.py $testRuntime $env:FORGE_INTERFACE_ZONE
python -B scripts/Check-InterfaceFrames.py $testRuntime $env:FORGE_INTERFACE_ZONE --cooperative
```

**Portée.** Les tests de commandes et les aperçus hors écran complètent les observations en jeu de N40. Ils ne constituent pas une nouvelle partie complète, un essai avec deux joueurs distants ou la vérification de chaque variante de la [matrice](#ecrans) dans un même kit. La présentation de secours et WebGPU restent disponibles.

<a id="bascule"></a>
## N39–N40 · Autorisation de remplacement et retour arrière

L’atelier est la présentation principale du kit privé. Le retrait irréversible des anciens accès reste soumis aux contrôles suivants.

- [ ] Le rapprochement final ne laisse aucune fonction disponible auparavant sans accès utilisable. Chaque différence a une justification et une preuve, y compris les ajouts de l’autre chantier.
- [x] Les 34 écrans ont été retouchés et relus dans le Studio, puis observés en situation sur plusieurs modules et versions. Les réserves de la Gate 8 bis restent visibles.
- [ ] Terminer la vérification de toutes les actions et restrictions sur un même lot avant de retirer les anciens accès.
- [ ] Les projets, réglages, retouches, ressources, brouillons et parties compatibles restent utilisables. Le parcours croisé 2D/3D, les conflits, l’annulation et la récupération ont été vérifiés.
- [x] Le Studio s’installe et démarre hors dépôt avec la commande standard. Le retour WebGPU et la présentation de secours fonctionnent sur la même carte.
- [ ] Vérifier le jeu et son lanceur de distribution hors dépôt et le démarrage sans profil de test. Suivre les saccades Vulkan en Gate 10.
- [ ] L’auteur peut réaliser le parcours complet avec la nouvelle présentation seule. Le retour à la présentation précédente a été essayé sur les mêmes données. Le propriétaire statue sur la bascule et ses réserves éventuelles.

**Si un contrôle échoue**, suspendre le retrait concerné. Dans la même version de développement, restaurer l’accès antérieur et le rendu compatible, préserver les documents et reprendre la dernière révision lisible si nécessaire. Vérifier la réouverture et l’export avant de réactiver le changement. Ne jamais rétrograder un fichier en supprimant des champs. Si la compatibilité n’est pas garantie, conserver l’original et différer la migration.

**Après stabilisation**, inventorier les derniers usages des anciens panneaux, raccourcis et scripts. Retirer seulement les doublons dont le remplacement est prouvé et le retrait autorisé. Conserver les lecteurs nécessaires, les services communs, les données d’auteur et WebGPU. Le retrait des anciens panneaux et la publication restent deux décisions distinctes.
