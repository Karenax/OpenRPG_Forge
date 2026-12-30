# Niveau 1 · Vision de travail d’OpenRPG Forge

**Édition du 12 décembre 2026** · [Niveau 2 — Plan stratégique](STRATEGIE_FORGE.md) · [Contexte canonique](../../PROJECT_CONTEXT.md) · [Feuille de route et critères historiques](MIGRATION_ROADMAP.md)

Ce document traduit les décisions du propriétaire en résultats attendus pour chaque public. Il sert à arbitrer les priorités. Le contexte canonique reste l’autorité sur le produit. Aucune capacité future n’est déclarée acquise ici.

## La promesse

Un auteur sans expérience de programmation crée un RPG 3D original, le corrige jusque dans les détails et le confie à des joueurs qui peuvent le conserver. L’auteur peut travailler seul, demander de l’aide à une IA ou reprendre à la main ce qu’elle lui propose. Le jeu reste jouable hors ligne en solo et la coopération privée ne requiert aucun modèle.

**Deux interfaces produit** portent cette promesse. Le Studio rassemble la création et la préparation de la livraison. Chaque jeu exporté possède son lanceur et sa propre identité. Le moteur, le serveur, les outils de contrôle et les services de livraison sont communs. L’hôte doit aussi pouvoir faire fonctionner un serveur sans lancer une partie locale. Aucun Hub général n’est nécessaire.

## Quatre parcours de référence

### C · Créer dans le Studio

**Destination.** De la première idée à une aventure que l’on peut encore modifier.

**Parcours.** Ouvrir un projet, dessiner le gué, placer Mara, relier sa réponse à la quête et essayer le jeu. Au retour, retrouver la réplique et la vue de départ.

**Signe d’échec.** L’auteur doit encore demander à un développeur de modifier un fichier pour terminer l’aventure.

Entrée stratégique [STU](STRATEGIE_FORGE.md#stu).

### J · Jouer et reprendre

**Destination.** Faire compter les choix du joueur dans un monde cohérent.

**Parcours.** Explorer, parler, emprunter le sentier ou aider Mara, obtenir une seule récompense et reprendre dans le moulin avec les conséquences du choix.

**Signe d’échec.** Le journal annonce un succès alors que le chemin reste fermé, ou le chargement réinitialise une conséquence.

Entrée stratégique [RPG](STRATEGIE_FORGE.md#rpg).

### L · Installer et maintenir

**Destination.** Donner à chaque jeu son identité et préserver les parties au fil des versions.

**Parcours.** Installer le jeu sans environnement de développement, régler son affichage, reprendre une partie, mettre à jour et récupérer une version compatible.

**Signe d’échec.** Le joueur dépend du Studio, du projet de référence ou d’une installation cachée pour jouer ou restaurer sa progression.

Entrée stratégique [LIV](STRATEGIE_FORGE.md#liv).

### S · Héberger et rejoindre

**Destination.** Partager une aventure privée sans perdre le contrôle de la campagne.

**Parcours.** L’hôte ouvre une partie, deux invités arrivent, l’un change de zone et revient après une coupure. L’hôte récupère la campagne sur le jeu installé.

**Signe d’échec.** Deux joueurs obtiennent le même objet unique, une entrée refusée reste inexpliquée ou la reconnexion change le personnage.

Entrée stratégique [RES](STRATEGIE_FORGE.md#res).

## Un exemple qui traverse tout le produit

Le gué et le moulin reprennent la [proposition de refonte du Studio](../design/PLAN_REFONTE_STUDIO_20261212.md). L’exemple décrit une cible. Les Trois Cairns, le refuge de la campagne IA et le Grand Plateau ont chacun leurs propres résultats.

| Moment | Expérience à obtenir | Ce qui doit rester vrai |
| --- | --- | --- |
| Imaginer | Choisir le ton du jeu, ses règles et ses ressources. Créer une carte jouable sans fournisseur. | L’auteur maîtrise la provenance de son contenu. |
| Construire | Relier la berge, le gué, le sentier et le moulin. Placer Mara et une porte. | Le passage est praticable et les personnages sont atteignables. |
| Écrire | Le dialogue mène à une quête, avec une autre issue libre d’exploration. | Les conditions et conséquences sont lisibles dans les deux sens. |
| Varier | Protéger une porte et une réplique puis demander une autre rive, ou la refaire à la main. | Seule la zone choisie change. Un refus ne modifie rien. |
| Essayer | Jouer les deux voies, provoquer un problème, revenir à l’objet concerné et corriger. | La partie d’essai reste séparée des données d’auteur. |
| Partager | Exporter, installer et jouer sur une machine sans le projet. Un invité rejoint la campagne privée. | Le jeu fonctionne avec ses propres contenus et respecte les droits de diffusion. |
| Revenir | Reprendre après coupure et après mise à jour. Rouvrir aussi le projet pour le faire évoluer. | L’état confirmé et les retouches persistent, toute incompatibilité est explicite. |
| Reproduire | Réaliser un second univers avec d’autres règles, personnages et ressources. | Aucune identité ni ressource du jeu précédent n’est imposée. |

## Vision par domaine

Chaque ligne exprime une ambition et son effet concret. Les lettres indiquent les parcours principaux pour la lecture du plan. Les liens du niveau 2 couvrent aussi les dépendances indirectes. Les liens conduisent aux arbitrages et aux preuves du niveau 2.

| Domaine | Parcours | Ambition | Expérience observable |
| --- | --- | --- | --- |
| [STU · Studio et projets](STRATEGIE_FORGE.md#stu) | C | Créer une aventure complète sans programmer, retrouver chaque élément et reprendre exactement son travail. | Un auteur passe de la carte à un dialogue et revient sur le même personnage, caméra et brouillon conservés. |
| [UX · Ergonomie et accessibilité](STRATEGIE_FORGE.md#ux) | C L | Permettre à un débutant et à un auteur expérimenté de terminer les mêmes opérations, au clavier comme à la souris. | Une erreur de sauvegarde explique ce qui reste à faire et laisse la saisie récupérable. |
| [MON · Terrains, bâtiments et zones](STRATEGIE_FORGE.md#mon) | C | Composer un village habitable, ses intérieurs et sa forêt en gardant la main sur chaque détail. | Après régénération des berges, le gué reste franchissable et la porte retouchée garde sa position. |
| [BIB · Création des assets et bibliothèque](STRATEGIE_FORGE.md#bib) | C L | Trouver un objet adapté, connaître son origine et conserver une version exploitable dans les projets qui l’utilisent. | Un arbre choisi dans la bibliothèque garde ses matériaux et ses dimensions une fois installé dans le jeu. |
| [IA · Création assistée par IA](STRATEGIE_FORGE.md#ia) | C | Proposer et enrichir une aventure existante sans effacer les décisions de l’auteur ni imposer un fournisseur. | L’auteur ajoute une solution à une quête, protège une réplique et poursuit le travail à la main si le modèle devient indisponible. |
| [RPG · Personnages, règles et progression](STRATEGIE_FORGE.md#rpg) | J S | Construire des rôles et des règles propres au jeu, cohérents en solo et en groupe. | Deux personnages aux capacités différentes peuvent résoudre la même situation avec des conséquences cohérentes. |
| [REC · Dialogues, quêtes et mondes vivants](STRATEGIE_FORGE.md#rec) | C J | Écrire des choix dont le jeu garde les conséquences, du dialogue local à une campagne sur plusieurs zones. | Un témoin peut ouvrir une autre voie sans rendre la voie initiale impossible avant que le joueur ait choisi. |
| [MOT · Rendu et performance](STRATEGIE_FORGE.md#mot) | J | Montrer dans le Studio un monde fidèle au jeu exporté, à une cadence compatible avec l’exploration. | L’auteur reconnaît le même rivage sous les mêmes conditions de lumière dans l’éditeur et le jeu installé. |
| [ART · Direction artistique, animation et son](STRATEGIE_FORGE.md#art) | J | Donner à chaque jeu une identité reconnaissable et rendre les actions lisibles par le mouvement, l’image et le son. | Une porte qui se déverrouille reste compréhensible sans son, et son changement d’état est perceptible hors du centre de l’image. |
| [SIM · Physique, navigation et comportements](STRATEGIE_FORGE.md#sim) | J S | Faire réagir le décor et les personnages de façon compréhensible dans un espace modifiable. | Un compagnon rejoint le groupe par une porte ouverte et choisit un autre trajet quand l’accès est fermé. |
| [SAV · Sauvegardes et campagnes](STRATEGIE_FORGE.md#sav) | J S | Permettre de quitter, mettre à jour et reprendre sans perdre une décision confirmée ni mélanger projet et partie. | Une interruption entre deux zones ramène chaque joueur à son personnage, avec le bon inventaire et la bonne quête. |
| [RES · Coopération et serveur](STRATEGIE_FORGE.md#res) | S | Héberger une campagne privée réactive et administrable, avec le même monde partagé par tous les joueurs. | L’hôte lance la campagne et voit qui la rejoint. Un invité déconnecté reprend le bon personnage sans interrompre les autres. |
| [LIV · Export, lanceur et mises à jour](STRATEGIE_FORGE.md#liv) | L | Livrer à chaque jeu son propre lanceur et maintenir l’installation sans exiger le Studio chez le joueur. | Un joueur installe, règle, lance et reprend son jeu, puis revient à une version compatible si une mise à jour échoue. |
| [SOC · Architecture, formats et extensions](STRATEGIE_FORGE.md#soc) | L S | Faire évoluer les formats et les outils communs sans enfermer les jeux dans une carte, une plateforme ou un fournisseur. | Un module créé indépendamment conserve ses règles et ses ressources quand on retire les projets de démonstration. |
| [QUA · Qualité, sécurité et performances](STRATEGIE_FORGE.md#qua) | C J L S | Rendre chaque résultat vérifiable et chaque limite compréhensible avant diffusion. | Un auteur peut reproduire un défaut signalé par un joueur avec la bonne version du jeu et corriger la source concernée. |
| [REF · Jeux de référence et indépendance](STRATEGIE_FORGE.md#ref) | C L | Prouver que deux auteurs peuvent produire des jeux différents avec les mêmes outils et préserver leur identité. | Un second univers démarre avec son nom, ses règles, ses assets et son lanceur sur un poste sans Tidewater. |

## Règles d’arbitrage

1. **Préserver le travail et les parties.** Une amélioration qui perd une modification protégée ou un état confirmé ne peut pas être retenue en l’état.
2. **Finir un parcours.** Préférer une aventure courte que l’on crée, rejoue et livre à une multitude de fonctions isolées. La taille du catalogue ne mesure pas la qualité du jeu.
3. **Donner le contrôle à l’auteur.** Chaque nouvelle capacité de jeu doit être réglable, sauvegardée et retrouvée dans le jeu exporté. La création manuelle couvre le même besoin.
4. **Rendre le choix perceptible.** Les règles, le son, l’image et le journal racontent la même conséquence. Évaluer la lisibilité et la réactivité en mouvement.
5. **Servir plusieurs univers.** Un réglage propre à Mara appartient à son projet. Le principe d’une condition de quête appartient aux outils communs.
6. **Élargir sur preuve.** Le village vivant, les récits émergents et les grandes régions dépendent de la qualité obtenue sur une petite zone. Les améliorations d’IA se jugent à la qualité du résultat et au temps réellement gagné.

## Jusqu’où va l’engagement

| Décision | Conséquence pour les choix futurs |
| --- | --- |
| Nécessaire | Parcours manuel complet, retouches durables, jeu autonome, outils d’auteur accessibles, coopération privée fiable et diagnostic des erreurs. |
| À démontrer | Fidélité graphique sur les configurations visées, utilité de l’IA sur une aventure existante, maintien des parties lors d’une évolution et création d’un second jeu indépendant. |
| Horizon à arbitrer | Pause tactique, vie économique, mémoire des habitants, direction narrative, extensions de communauté et mondes plus vastes. Aucune date de diffusion n’en découle. |
| Hors engagement actuel | Place de marché, multijoueur public, code natif communautaire, remplacement du moteur ou de la coque, fournisseur obligatoire et import massif non qualifié. |

**Parties sauvegardées.** La reprise concerne les formats pris en charge par la version courante. La [décision SAV-34 du 28 décembre 2026](ACTIONS_FORGE.md#cloture-154) écarte la garantie sur les anciennes parties et préserve les données existantes.

**Décision en vigueur.** La Gate 8 est close sur dérogation de Fred depuis le 29 décembre 2026. Fred a clos la Gate 8 bis avec réserves et ouvert la [Gate 9](GATE9_TIDEWATER_PREPARATION.md#demarrage-g9) le 30 décembre 2026. Le développement de la Gate 9 reste en pause. Les réserves des validations précédentes demeurent visibles au [niveau 2](STRATEGIE_FORGE.md#reprise). Le [plan d’action](ACTIONS_FORGE.md) décline les thèmes par domaine. Les [fiches techniques du niveau 4](TRAVAUX_FORGE.md) couvrent les 16 domaines et distinguent le jalon actif, la suite et les décisions en attente. La présentation de ces quatre niveaux ne change ni les verdicts ni le périmètre des travaux autorisés.

