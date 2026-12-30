# Niveau 2 · Plan stratégique d’OpenRPG Forge

**Revue du 12 décembre 2026** · [Vision et parcours](VISION_FORGE.md) · [Contexte canonique](../../PROJECT_CONTEXT.md) · [Reprise des engagements](#reprise) · [Pilotage](#pilotage)

Lecture du checkout partagé Rust, base 821c47c2, changements locaux inclus. Les constats ci-dessous s’appuient sur des rapports datés, dont certains restent privés. Ils ne constituent pas une nouvelle campagne de qualification. Les stratégies sont des orientations de travail. Aucun lot technique, lancement de développement, changement de gate ou décision de diffusion n’est implicite.

## Ordre de décision

| Axe | Résultat recherché | Condition de décision |
| --- | --- | --- |
| Coopération | Faire vivre une partie privée à plusieurs sur le jeu exporté. | Résoudre en priorité les désaccords d’état, les pertes de progression et les blocages de connexion. Gate 8 close sur dérogation le 29 décembre 2026. Quatre contrôles reportés, dont les essais Internet entre amis quand le jeu sera prêt. |
| Continuité | Préserver le travail d’un auteur du projet à la livraison. | Protéger les parcours touchés par le jalon actif. Étendre le travail transversal selon les autorisations propres à chaque chantier. |
| Extension | Réutiliser les acquis dans d’autres jeux et enrichir la création. | Sur décision distincte, prouver la reproductibilité et comparer les gains avant d’étendre le périmètre. |

Les axes indiquent le rattachement principal d’un domaine. Ils ne placent pas toutes ses ambitions dans le jalon actif. La colonne des domaines liés exprime des interactions, parfois réciproques. Les conditions de passage ci-dessous indiquent l’ordre des **preuves**.

## Les quatre chaînes de dépendances

| Parcours | Enchaînement déterminant | Décision en cas d’écart |
| --- | --- | --- |
| Créer | Contrats et sauvegarde → sélection et références → zone praticable → quête manuelle → variante assistée | Si l’auteur doit éditer des fichiers, terminer d’abord le parcours manuel concerné. |
| Jouer | Règles et scène → perception et interactions → conséquence → sauvegarde → reprise | Si l’état est correct mais invisible, examiner la présentation. En cas de divergence des états, revenir aux règles et à la persistance. |
| Livrer | Ressources et droits → export autonome → installation → mise à jour → récupération | Un droit incertain limite la diffusion. Une copie privée reste identifiée comme telle. |
| Héberger | Jeu installé et versionné → simulation commune → admission et présence → actions concurrentes → coupure et reprise → mesure sur réseaux réels | Une divergence durable bloque la qualification même si les mesures de latence sont satisfaisantes. |

## Carte des domaines

| Entrée | Axe | Domaines liés |
| --- | --- | --- |
| [STU · Studio et projets](#stu) | Continuité | UX MON SAV SOC |
| [UX · Ergonomie et accessibilité](#ux) | Continuité | STU LIV RES QUA |
| [MON · Terrains, bâtiments et zones](#mon) | Continuité | BIB MOT SIM SAV |
| [BIB · Création des assets et bibliothèque](#bib) | Continuité | ART SIM LIV SOC |
| [IA · Création assistée par IA](#ia) | Extension | STU MON REC SOC QUA |
| [RPG · Personnages, règles et progression](#rpg) | Coopération | REC SIM SAV RES |
| [REC · Dialogues, quêtes et mondes vivants](#rec) | Continuité | RPG SAV IA STU |
| [MOT · Rendu et performance](#mot) | Continuité | MON ART BIB QUA |
| [ART · Direction artistique, animation et son](#art) | Extension | BIB MOT UX REC |
| [SIM · Physique, navigation et comportements](#sim) | Coopération | MON RPG RES MOT |
| [SAV · Sauvegardes et campagnes](#sav) | Coopération | RES SOC LIV REC |
| [RES · Coopération et serveur](#res) | Coopération | SAV RPG SIM LIV QUA |
| [LIV · Export, lanceur et mises à jour](#liv) | Coopération | BIB SAV RES SOC |
| [SOC · Architecture, formats et extensions](#soc) | Continuité | SAV LIV REF QUA |
| [QUA · Qualité, sécurité et performances](#qua) | Coopération | SOC RES UX LIV |
| [REF · Jeux de référence et indépendance](#ref) | Extension | STU SOC LIV MOT QUA |

## Décisions par domaine

<a id="stu"></a>
### STU · Studio et projets

**Axe** · Continuité

**Point de départ** · Une réplique modifiée a été retrouvée après redémarrage du Studio dans Les Trois Cairns.

**Enjeu** · Étendre cette continuité aux liens entre zones, modèles partagés, quêtes et exports.

1. Organiser le projet par usages et références, avec une sélection commune à l’arbre et à la vue 3D.
2. Distinguer le modèle, ses occurrences et leurs exceptions avant toute modification groupée.
3. Conserver brouillons et historique en passant de l’édition au jeu séparé, puis revenir à la cause d’un défaut.

**Résultat à démontrer** · Modifier un modèle utilisé deux fois, préserver une exception locale, jouer, rouvrir et retrouver les deux valeurs sans retoucher les fichiers.

**Indicateurs** · Temps de retour à la sélection, brouillons perdus et modifications hors sélection.

**Simplification** · Retirer les anciens accès seulement après couverture de leurs commandes, raccourcis et conditions d’accès.

**Liens** · [UX](#ux) · [MON](#mon) · [SAV](#sav) · [SOC](#soc) · [Référence — Studio](../../Preuves-et-analyses/rapports/REFONTE_STUDIO_20261212.md)

<a id="ux"></a>
### UX · Ergonomie et accessibilité

**Axe** · Continuité

**Point de départ** · Les repères de trois personnages proches ont été testés lors de réductions de la fenêtre vers 720p.

**Enjeu** · Vérifier la lisibilité et la navigation dans les projets denses, le lanceur et les outils de l’hôte.

1. Conserver un vocabulaire commun, des unités explicites et des actions principales stables du Studio au lanceur.
2. Préserver le focus, les raccourcis, le contraste, le redimensionnement et une lecture indépendante de la couleur.
3. Préparer la traduction des textes, les sous-titres, les réglages de confort et les retours d’erreur utiles.

**Résultat à démontrer** · Terminer au clavier le parcours de création et de reprise, corriger une erreur provoquée sans perte, puis vérifier les trois résolutions.

**Indicateurs** · Réussite sans aide, retours en arrière, chevauchements, temps jusqu’à la correction.

**Simplification** · Déplacer les détails techniques dans les diagnostics sans cacher un échec ni son remède.

**Liens** · [STU](#stu) · [LIV](#liv) · [RES](#res) · [QUA](#qua) · [Référence — Repères](../../Preuves-et-analyses/rapports/REFONTE_STUDIO_REPERES_RECHERCHE_20261212.md)

<a id="mon"></a>
### MON · Terrains, bâtiments et zones

**Axe** · Continuité

**Point de départ** · Des essais locaux couvrent le terrain et les placements. Une variante assistée a préservé une porte et une réplique.

**Enjeu** · Relier relief, biomes, voies, bâtiments et accès dans une même recette modifiable.

1. Passer d’un croquis à une géographie métrique avec chemins, eau, pentes et densités cohérentes.
2. Faire correspondre ouvertures, étages, intérieurs, transitions et cheminements aux dimensions des personnages.
3. Reconstruire uniquement les parties touchées, avec graines, identités stables, masques, exclusions et verrous.

**Résultat à démontrer** · Régénérer une rive, comparer les zones intactes, annuler, rouvrir et traverser le gué puis le bâtiment dans le jeu exporté.

**Indicateurs** · Durée de reconstruction, emprise modifiée, passages bloqués et retouches perdues.

**Simplification** · Éviter de figer une région générée en un seul maillage impossible à reprendre.

**Liens** · [BIB](#bib) · [MOT](#mot) · [SIM](#sim) · [SAV](#sav) · [Référence — Monde](../ADR/ADR-0014-authoring-regeneration-overrides.md)

<a id="bib"></a>
### BIB · Création des assets et bibliothèque

**Axe** · Continuité

**Point de départ** · La recherche a couvert 14 138 fiches le 8 décembre. Une fiche peut décrire une source ou un modèle, avec plusieurs variantes par objet.

**Enjeu** · Démontrer l’usage réel de chaque famille dans le Studio et le jeu, au-delà de la création des fichiers.

1. Recréer les modèles en préservant géométrie, échelle, pivots, matériaux, niveaux de détail et collisions nécessaires.
2. Relier la recherche sémantique aux usages, dimensions, dépendances, licences et versions historiques.
3. Vérifier l’index du catalogue actif entier après publication et conserver une traçabilité suffisante sans multiplier les copies.

**Résultat à démontrer** · Retrouver un objet, le poser, sauvegarder, rouvrir, exporter et comparer la scène installée. Une ancienne scène conserve sa version après révision.

**Indicateurs** · Séparer tâches réalisées, objets couverts, objets jouables, fiches indexées et volume résiduel.

**Simplification** · Mutualiser uniquement après comparaison des contenus, des références et de la capacité de restauration. Garder les sources requises.

**Liens** · [ART](#art) · [SIM](#sim) · [LIV](#liv) · [SOC](#soc) · [Référence — Assets](../ASSET_STORAGE_POLICY.md)

<a id="ia"></a>
### IA · Création assistée par IA

**Axe** · Extension

**Point de départ** · Une quête à deux solutions a été créée avec assistance, retouchée et jouée sans modèle après réouverture.

**Enjeu** · Étendre la modification des relations existantes et mesurer le gain de temps sur le parcours entier.

1. Configurer et tester un fournisseur facultatif. Sélectionner les dépendances utiles et distinguer consultation et droit de modification.
2. Présenter l’effet, les données partagées et le budget. Exiger une revue distincte avant application. Après coupure, empêcher les doubles envois.
3. Relier les échecs du jeu à une correction locale proposée. Garder les mêmes commandes pour la main, l’assistant et les intégrations externes.

**Résultat à démontrer** · Ajouter une branche sans dupliquer le personnage, refuser une proposition périmée, reprendre après interruption et rejouer les anciennes issues.

**Indicateurs** · Temps actif et écoulé, attente, coût par aventure réussie, corrections et pertes de retouches. Aucun gain général établi.

**Simplification** · Éviter une seconde mémoire canonique. Remplacer les identifiants inventés par le modèle après couverture des reprises historiques.

**Liens** · [STU](#stu) · [MON](#mon) · [REC](#rec) · [SOC](#soc) · [QUA](#qua) · [Référence — IA](../evidence/gate6/GATE6_COMPARISON_20261023.md)

<a id="rpg"></a>
### RPG · Personnages, règles et progression

**Axe** · Coopération

**Point de départ** · Des profils distincts ont été exercés avec acteurs, inventaire, capacités, effets, rencontres et récompenses. En essai de prise concurrente, un seul inventaire a changé.

**Enjeu** · Préserver l’équilibre et l’unicité des effets quand plusieurs joueurs agissent au même instant.

1. Lier progression, caractéristiques, équipements et capacités à des profils éditables, sans hypothèse sur un univers particulier.
2. Articuler exploration, interactions avec le décor, groupe, factions et rythme des rencontres. Garder la pause tactique comme option à étudier.
3. Rendre les coûts, butins, échanges et conditions d’échec prévisibles, y compris après interruption.

**Résultat à démontrer** · Deux joueurs tentent de prendre le même objet. Un seul le reçoit et les quantités restent exactes après reprise, y compris sur une seconde règle de jeu.

**Indicateurs** · Écarts d’inventaire, effets répétés, progression impossible et diversité des solutions viables.

**Simplification** · Retirer les valeurs dépendant d’un jeu du moteur une fois le réglage disponible dans le Studio et les anciens projets relus.

**Liens** · [REC](#rec) · [SIM](#sim) · [SAV](#sav) · [RES](#res) · [Référence — RPG](../evidence/gate5/GATE5_CLOSURE_20261022.md)

<a id="rec"></a>
### REC · Dialogues, quêtes et mondes vivants

**Axe** · Continuité

**Point de départ** · Des dialogues conditionnels, un journal et plusieurs voies vers une même récompense ont été joués localement.

**Enjeu** · Relier plusieurs quêtes et rendre leurs dépendances compréhensibles avant toute simulation narrative ouverte.

1. Suivre les liens entre conditions, réponses, objectifs, journal et conséquences sur les lieux dans les deux sens.
2. Rendre les scènes, scripts bornés, événements temporels et réactions de faction observables et interrompables.
3. Étudier ensuite mémoire des habitants, métiers, économie et événements émergents sur un village borné, avec repli déterministe.

**Résultat à démontrer** · Une décision modifie une quête ultérieure dans une autre zone. Un refus laisse une voie viable. Après reprise, le journal et le décor concordent.

**Indicateurs** · Branches jouables, contradictions, états sans sortie, temps de diagnostic et effets attribués deux fois.

**Simplification** · Écarter les conséquences persistantes écrites directement par un modèle et les récits impossibles à rejouer.

**Liens** · [RPG](#rpg) · [SAV](#sav) · [IA](#ia) · [STU](#stu) · [Référence — RPG](../evidence/gate5/GATE5_CLOSURE_20261022.md)

<a id="mot"></a>
### MOT · Rendu et performance

**Axe** · Continuité

**Point de départ** · Le chargement progressif, les niveaux de détail groupés et quatre profils graphiques ont été exercés sur des parcours Windows.

**Enjeu** · Établir la fidélité entre rendu web et natif, y compris eau, végétation, ombres et effets temporels.

1. Partager les descriptions de scène, ressources et réglages de rendu entre les vues, avec replis visibles et préchauffage.
2. Tenir les budgets CPU, GPU et mémoire lors du déplacement, du chargement des zones et du retour aux détails proches.
3. Comparer les profils sur des caméras fixes puis en mouvement, en distinguant qualité visuelle et régularité des images.

**Résultat à démontrer** · Parcourir la même scène dans les deux vues, comparer les captures, répéter à froid et à chaud et faire examiner les défauts visibles.

**Indicateurs** · Temps CPU et GPU, moyenne, p95, 1 % low, mémoire de pointe et variations au changement de zone.

**Simplification** · Retirer un chemin de rendu spécifique seulement après équivalence visuelle et mesure comparable sur les consommateurs réels.

**Liens** · [MON](#mon) · [ART](#art) · [BIB](#bib) · [QUA](#qua) · [Référence — Livraison](../evidence/gate7/GATE7_CLOSURE_20261118.md)

<a id="art"></a>
### ART · Direction artistique, animation et son

**Axe** · Extension

**Point de départ** · Les modules transportent des ressources visuelles et audio. Une direction artistique complète et sa continuité sonore restent à démontrer.

**Enjeu** · Associer ambiances, éclairage, gestes, sons et transitions à des réglages d’auteur réutilisables.

1. Décrire palettes, matériaux, météo, lumière et ambiance par lieu sans imposer l’identité d’un jeu de référence.
2. Relier les animations à la locomotion et aux interactions, contrôler les contacts et les transitions à différentes distances.
3. Prévoir voix, sons spatialisés, musique, mixage et sous-titres avec gestion des absences et des droits.

**Résultat à démontrer** · Traverser un extérieur et un intérieur, déclencher un événement puis reprendre en cours de scène sans répétition ni désynchronisation gênante.

**Indicateurs** · Écarts image et son, glissements, coupures, lisibilité sans audio et appréciation humaine sur l’export.

**Simplification** · Écarter les effets purement démonstratifs qui ne tiennent pas les budgets ou restent inaccessibles à l’auteur.

**Liens** · [BIB](#bib) · [MOT](#mot) · [UX](#ux) · [REC](#rec) · [Référence — Modules](../evidence/gate4/GATE4_CLOSURE_20261016.md)

<a id="sim"></a>
### SIM · Physique, navigation et comportements

**Axe** · Coopération

**Point de départ** · Les parcours locaux ont exercé des interactions physiques et des passages vers un intérieur. Tous les décors recréés ne sont pas qualifiés.

**Enjeu** · Maintenir l’accord entre formes visibles, collisions, chemins et décisions du serveur.

1. Distinguer géométrie de rendu, volumes de collision et surfaces praticables. Actualiser les données dérivées après édition.
2. Coordonner locomotion, perception, interactions, obstacles temporaires et comportements de groupe en gardant un repli explicable.
3. Faire arbitrer les interactions concurrentes par la simulation commune et restituer leurs résultats aux clients.

**Résultat à démontrer** · Sur une zone retouchée, confronter le trajet du joueur et celui d’un compagnon, puis ouvrir et refermer un passage en coopération et reprendre.

**Indicateurs** · Temps pour rejoindre la cible, blocages, divergences de position et coût du recalcul local.

**Simplification** · Exploiter les solutions existantes. Toute alternative de navigation demande un besoin et une comparaison mesurée.

**Liens** · [MON](#mon) · [RPG](#rpg) · [RES](#res) · [MOT](#mot) · [Référence — Jeu](../evidence/gate3/GATE3_CLOSURE_20261015.md)

<a id="sav"></a>
### SAV · Sauvegardes et campagnes

**Axe** · Coopération

**Point de départ** · Les essais locaux couvrent des sauvegardes multi-zones et la reprise de campagne après arrêt du serveur sur des cas ciblés.

**Enjeu** · Éprouver les interruptions en cours d’écriture et les changements de version dans le même jeu installé.

1. Séparer état de l’auteur, session de test et campagne durable. Conserver les références et la révision du contenu attendu.
2. Garantir une confirmation durable, une reprise unique et une migration explicite avec sauvegarde récupérable en cas de refus.
3. Distinguer retour du joueur, restauration par l’hôte et retour de version du jeu. Documenter les incompatibilités avant écriture.

**Résultat à démontrer** · Interrompre une transition et une récompense, redémarrer, reconnecter puis comparer le dernier état confirmé. Refuser un module incompatible sans altération.

**Indicateurs** · Zéro perte ou duplication d’effet confirmé. Suivre durée, taille et taux de reprise par couple de versions.

**Décision du 28 décembre 2026** · [SAV-34](ACTIONS_FORGE.md#cloture-154) limite la garantie aux formats de parties courants. Plusieurs versions sont encore écrites selon le contenu. Conserver leurs lecteurs et distinguer les archives de projets et de zones.

**Simplification** · Ne retirer un lecteur historique qu’après décision de compatibilité et essai de migration sur copie préservée.

**Liens** · [RES](#res) · [SOC](#soc) · [LIV](#liv) · [REC](#rec) · [Référence — Campagne](../evidence/gate8/GATE8_PROGRESS_20261118.md)

<a id="res"></a>
### RES · Coopération et serveur

**Axe** · Coopération

**Point de départ** · Deux clients installés sur un même ordinateur ont partagé une partie locale. Les essais ont aussi porté sur la reconnexion et les transferts entre zones.

**Enjeu** · Mesurer la réactivité sur des machines et réseaux distincts et vérifier la reprise après incidents.

1. Pour deux à quatre joueurs, confier l’état au serveur et anticiper le mouvement à l’écran. Huit joueurs relèvent d’un essai de capacité distinct.
2. Donner à l’hôte le contrôle des places, invitations, versions, révocations et reprises. Afficher les ressources et expliquer les refus aux invités.
3. Comparer hôte joueur et hôte dédié, fenêtre ouverte ou fermée, puis dégrader le réseau et simuler l’indisponibilité d’un service IA.

**Résultat à démontrer** · Deux invités séparés parcourent le jeu exporté, changent de zone, se reconnectent et reprennent après arrêt. Observer aussi une partie sur deux accès Internet réels.

**Indicateurs** · Latence visible, corrections, coût du pas de simulation, trafic, mémoire et effets perdus. Appliquer le protocole de coopération.

**Simplification** · Ne pas étendre à un service public ni placer un appel IA dans le chemin critique de la simulation.

**Liens** · [SAV](#sav) · [RPG](#rpg) · [SIM](#sim) · [LIV](#liv) · [QUA](#qua) · [Référence — Réseau](GATE8_IMPLEMENTATION_PLAN.md)

<a id="liv"></a>
### LIV · Export, lanceur et mises à jour

**Axe** · Coopération

**Point de départ** · Le Grand Plateau a été exporté, installé, repris et désinstallé sur le poste de développement. Un autre candidat a été testé sur Windows propre.

**Enjeu** · Rejouer les environnements différés et vérifier ensemble mise à jour, sauvegardes et compatibilité réseau.

1. Distinguer module réutilisable et jeu installable. Le projet fournit identité, contenus, réglages et licences.
2. Rendre visibles version, espace nécessaire, état du téléchargement, réparation et retour arrière. Préserver les données de l’utilisateur.
3. Traiter les jeux privés, partagés et les extensions déclaratives selon leurs droits. Garder la distribution publique sous décision distincte.

**Résultat à démontrer** · Installer sans outils de création, jouer hors ligne, mettre à jour puis revenir en arrière. Vérifier fichiers, identité et sauvegardes sur la plateforme visée.

**Indicateurs** · Échecs par environnement, taille installée, temps avant première partie et restaurations réussies.

**Simplification** · Le Hub autonome est déjà retiré. Ne pas réintroduire de portail obligatoire ni de lanceur dépendant d’un jeu témoin.

**Liens** · [BIB](#bib) · [SAV](#sav) · [RES](#res) · [SOC](#soc) · [Référence — Livraison](../evidence/gate7/GATE7_CLOSURE_20261118.md)

<a id="soc"></a>
### SOC · Architecture, formats et extensions

**Axe** · Continuité

**Point de départ** · Le projet sépare documents, commandes et rendu. Une passerelle de compatibilité a fait l’objet d’essais partiels.

**Enjeu** · Prouver l’indépendance de chaque capacité sur un second jeu et conserver des voies de migration vérifiables.

1. Conserver des documents versionnés et des commandes typées, avec aperçu, inverse, audit et identités stables pour toutes les interfaces.
2. Limiter les extensions aux capacités déclarées et aux formats vérifiés. Isoler les importeurs historiques du fonctionnement normal.
3. Arbitrer toute nouvelle dépendance sur ses droits, sa maintenance, sa taille, sa compatibilité et ses consommateurs réels.

**Résultat à démontrer** · Ouvrir un ancien projet, le migrer, l’exporter sans données témoins et refuser un format inconnu sans écriture partielle.

**Indicateurs** · Références spécifiques restantes, versions réellement relues et dépendances obligatoires de l’installation.

**Simplification** · Éliminer les doublons après inventaire des usages et équivalence prouvée. Garder les attributions et les lecteurs encore nécessaires.

**Liens** · [SAV](#sav) · [LIV](#liv) · [REF](#ref) · [QUA](#qua) · [Référence — Architecture](../ADR/ADR-0026-strict-engine-map-separation.md)

<a id="qua"></a>
### QUA · Qualité, sécurité et performances

**Axe** · Coopération

**Point de départ** · Des essais locaux couvrent plusieurs parcours complets. Les résultats restent attachés à leur version, leur scène et leur environnement.

**Enjeu** · Réunir les preuves d’interface, de comportement, de performance et de reprise sur un candidat identifiable.

1. Relier chaque promesse à un scénario, à ses données et au jugement humain quand la qualité visuelle ou le confort sont concernés.
2. Vérifier les permissions, les données partagées, les entrées invalides et la restauration. Séparer preuves internes et communication publique.
3. Comparer sur la même machine les résultats avant et après, les incidents et les corrections. Suivre la capacité disque et la reproductibilité.

**Résultat à démontrer** · Un second vérificateur rejoue le parcours positif et les cas de refus sur la même version. Tout échec conserve son diagnostic et sa portée.

**Indicateurs** · Taux de réussite par scénario, écarts de cadence, incidents reproductibles, risques acceptés et réserves non levées.

**Simplification** · Retirer un contrôle redondant seulement si un autre détecte effectivement les mêmes régressions. Aucun verdict global déduit d’un seul essai.

**Liens** · [SOC](#soc) · [RES](#res) · [UX](#ux) · [LIV](#liv) · [Référence — Qualité](../tooling/UX_UI_SYSTEM.md)

<a id="ref"></a>
### REF · Jeux de référence et indépendance

**Axe** · Extension

**Point de départ** · Des parcours ont été vérifiés avec plusieurs projets. La reproduction complète de Tidewater depuis le Studio reste à établir.

**Enjeu** · Inventorier chaque capacité réutilisable et la retrouver chez un autre auteur, depuis la création jusqu’à la reprise.

1. Distinguer les contenus propres au jeu des capacités du moteur et des outils qui doivent être disponibles dans le Studio.
2. Reconstituer Tidewater, modifier ses éléments et vérifier l’équivalence sur les parcours, images, performances et sauvegardes concernés.
3. Concevoir un second jeu contrasté, avec d’autres contenus autorisés, puis retirer le premier jeu de l’environnement de validation.

**Résultat à démontrer** · Installer les deux exports séparément, rejouer leurs scénarios et montrer qu’aucun ne dépend du nom, des fichiers ou du dépôt de l’autre.

**Indicateurs** · Capacités reproduites dans les deux jeux, interventions hors Studio, écarts de rendu et dépendances cachées.

**Simplification** · Retirer les chemins historiques par capacité après transfert prouvé. Préserver les contenus privés et les droits des tiers.

**Liens** · [STU](#stu) · [SOC](#soc) · [LIV](#liv) · [MOT](#mot) · [QUA](#qua) · [Référence — Référence](MIGRATION_ROADMAP.md)

<a id="reprise"></a>
## Reprise des engagements et réserves

Le tableau assure le passage des anciennes catégories aux domaines. Le [niveau 3](ACTIONS_FORGE.md) organise la reprise des exigences et leur vérification individuelle. Conserver les preuves d’origine, les exceptions et le candidat concerné. Le suivi par domaine ne clôture pas automatiquement une exigence.

| Référence et portée | Domaine porteur | Acquis à conserver et obligations de suivi |
| --- | --- | --- |
| [D, C, 0 et 1](MIGRATION_ROADMAP.md) | SOC, MOT, ART, QUA | Conserver les décisions documentaires, la référence Cadle isolée et les dérogations datées. Comparer les rendus sur le même matériel. Ne reprendre aucune ressource exclue. Les résultats WebGPU ne garantissent pas la parité complète. |
| [2, décision propriétaire](../ADR/ADR-0018-gate2-owner-validation-gate3-tidewater.md) et [3, aventure](../evidence/gate3/GATE3_CLOSURE_20261015.md) | STU, UX, MON, SIM, RPG | Préserver l’édition directe, la régénération, le jeu séparé et la reprise. Rejouer les parcours touchés par une modification du Studio. Le relevé du 23 septembre reste partiel malgré la décision du 1er octobre. |
| [4, modules](../evidence/gate4/GATE4_CLOSURE_20261016.md) et [5, règles](../evidence/gate5/GATE5_CLOSURE_20261022.md) | BIB, LIV, RPG, REC | Maintenir dépendances, provenance, profils, comportements et journal. Vérifier les règles à travers plusieurs modules et dans les deux sens de migration prévus. |
| [6, assistance](../evidence/gate6/GATE6_CLOSURE_20261023.md) | IA, STU, SAV | Conserver les deux approches, la reprise et la distinction entre essais synthétiques et fournisseur réel. La comparaison historique ne démontre ni productivité ni qualité artistique générale. |
| [7, monde et livraison](../evidence/gate7/GATE7_CLOSURE_20261118.md) | MOT, SAV, LIV, QUA | 01–03 chargement, détails et zones. 04–06 paquet, profils et lanceur. 07–10 compilations, licences, installateur et poste propre. Conserver les preuves Windows du 060 séparées du 063. Linux et le rejeu du 063 sur Windows propre restent reportés. |
| [8, coopération ouverte](GATE8_IMPLEMENTATION_PLAN.md) | RES, SAV, RPG, SIM, LIV, QUA | Suivre la matrice ci-dessous avec les [observations datées](../evidence/gate8/GATE8_PROGRESS_20261118.md). Aucun résultat Internet ni verdict global ne découle du seul essai à deux clients sur une machine. |
| [9, planifiée et non ouverte](MIGRATION_ROADMAP.md) | REF, SOC, STU, QUA | R9-01 inventaire et consommateurs, 02 moteur commun, 03 édition commune, 04 reproduction de Tidewater, 05 jeu indépendant, 06 preuves par capacité. Un transfert ne retire aucun ancien chemin avant équivalence établie. |
| [Passerelle Aurora](../ADR/ADR-0063-aurora-bridge-import.md) et [état ultérieur](../../PROJECT_CONTEXT.md) | SOC, RPG, SAV | Conserver l’isolement de la compatibilité et le périmètre partiel de M5. Un import ou une transition réussis ne garantissent pas une aventure complète. |
| [Bibliothèque](../ASSET_STORAGE_POLICY.md) et [révisions](../ADR/ADR-0067-consolidated-owner-model-revisions.md) | BIB, SOC | Contrôler l’intégrité avant mutualisation et l’index après modification. Distinguer une validation sur bibliothèque synthétique d’une publication réelle. |
| [Refonte proposée](../design/PLAN_REFONTE_STUDIO_20261212.md) et [audit de sécurité](../../Preuves-et-analyses/rapports/suivi-corrections-securite-20261202.md) | STU, UX, QUA | Couvrir accès, sélection, documents, modèles, lancement, export et accessibilité. H1 et H2 restent des risques acceptés le 2 décembre. Ne pas les déclarer corrigés ni réintroduire les travaux écartés. |

### Coopération · critères pour les essais reportés

| Décision à éclairer | Références | Preuve à réunir sur le jeu exporté |
| --- | --- | --- |
| La simulation reste-t-elle réactive ? | N01, N02, N03, N05 | Comparer solo, hôte et jeu distant, mesurer transport, affichage, corrections et pas serveur. Distinguer réseau simulé, postes séparés et deux accès Internet réels. |
| Qui peut rejoindre et revenir ? | N01, N02, N07, N09, N11 | Suivre admission, présence, versions, refus, révocation, retour du bon personnage et message utile côté lanceur. |
| Qui détient l’objet et la récompense ? | N03, N04, N05, N06 | Comparer les résultats d’un combat, les coûts, l’inventaire, les prises concurrentes, la quête et la répétition d’une demande interrompue. |
| Où reprend le groupe ? | N06, N07, N08, N10 | Répartir le groupe entre zones, interrompre un chargement ou une écriture et retrouver un seul état durable par joueur. |
| L’hôte peut-il exploiter la campagne ? | Matrice finale du plan 8 | Comparer serveur sans fenêtre de jeu, administration ouverte ou fermée, ressources, export et repli avec fournisseur simulé lent ou absent. Le bonus narratif reste distinct. |

**Points à revoir en priorité.** La matrice des lots du [suivi réseau](../evidence/gate8/GATE8_PROGRESS_20261118.md) relève une projection distante p95 de 157,85 ms sur un ancien essai à quatre fenêtres. Comparer à nouveau au budget proposé de 150 ms sur la même définition de mesure. Le ramassage concurrent a déjà produit un changement unique et un refus. Le rejouer sur le même candidat installé que la reprise et les changements de zone. L’essai réel sur accès indépendants reste une preuve distincte. Un joueur hôte et un invité ne couvrent pas à eux seuls la charge à quatre.

**Budgets à confirmer avant décision.** Le [protocole de référence](GATE8_IMPLEMENTATION_PLAN.md) propose notamment quatre joueurs, un délai local p95 de 33 ms au plus à 60 images/s, un temps de simulation p99 au plus égal à 75 % de la période et un surcoût p99 de l’administration de 5 % au plus. Conserver les autres mesures et les profils du protocole. Les seuils sont des objectifs à figer avant les essais, pas des résultats. Aucune perte ni duplication d’effet durable acquitté n’est acceptable.

<a id="pilotage"></a>
## Pilotage et révision

- **Mesurer une capacité à son niveau réel.** Distinguer existence dans le moteur, accessibilité dans le Studio, usage après réouverture, résultat dans l’export installé et reproduction sur un autre univers. Mentionner la dernière étape réellement observée et le prochain écart. Ne pas les additionner en un pourcentage global.
- **Comparer des campagnes homogènes.** Pour l’assistance, alterner l’ordre manuel et assisté sur deux aventures équivalentes. Relever médiane du temps actif, attente, abandons, corrections et qualité à l’aveugle. Le [pilote envisagé](../../Preuves-et-analyses/rapports/STRATEGIE_CREATION_RPG_IA_20261212.md) propose six auteurs et 30 % de gain actif à qualité et temps total préservés. Hypothèse à vérifier avant toute promesse.
- **Protéger l’expérience.** Pour un changement visuel, contrôler les trois résolutions de 1080p à 4K, clavier, focus, erreurs et avis humain requis. Pour les performances, conserver scène, réglages, versions, matériel et entrées identiques. Pour les données, tester réouverture, migration, cas invalide et interruption.
- **Compter les créations avec la bonne unité.** Le relevé du 12 décembre distingue 16 498 tâches réalisées sur 26 632, dont des correspondances historiques, et 2 152 objets ayant toutes leurs versions de maillage sur 4 639 objets recensés. Ces indicateurs ne donnent ni le nombre de placements jouables ni les droits de diffusion.
- **Actualiser à l’événement.** Le propriétaire arbitre la vision, les changements structurants, le retrait d’une capacité et les jalons. La coordination vérifie les sources et réexamine les domaines liés après une preuve, une régression ou une décision. L’agent réalisateur fournit ses résultats. Une autre personne ou un autre agent les vérifie avant intégration.
- **Éviter une double saisie.** Le niveau 1 porte la destination et l’expérience visée. Le niveau 2 porte les stratégies, limites et critères. Le plan d’action et les [fiches techniques](TRAVAUX_FORGE.md) utilisent les identifiants stables et les preuves, sans recopier la vision. Le site présentera seulement les champs publics relus et datés. Une publication reste une opération explicite.
- **Contrôler un retrait.** Recenser utilisateurs, données et commandes, prouver l’équivalent sur projet existant et neuf, préserver le retour arrière, obtenir les décisions requises et vérifier la reprise après retrait. En cas d’écart, conserver l’ancien accès et la réserve.

### Responsabilités et cas de désaccord

| Décision à prendre | Domaine qui porte le résultat | Contrôle indépendant |
| --- | --- | --- |
| La porte est visible mais impraticable | SIM compare l’ouverture et le volume physique avec MON | STU réexamine le placement et QUA rejoue le trajet installé. |
| Le journal et la récompense divergent | RPG fixe le résultat attendu avec REC | SAV et RES confrontent la reprise solo et partagée, sans recréer la quête. |
| Un remplacement de modèle altère un ancien jeu | BIB identifie la révision utilisée avec SOC | LIV réinstalle les deux versions et ART compare le résultat. |
| L’action proposée est correcte mais trop lente | IA distingue attente du modèle, correction et application | UX mesure le temps humain et MOT vérifie la cadence avec le modèle actif. |
| Une capacité n’existe que dans Tidewater | REF décrit le besoin commun et les données de jeu | STU reconstruit le cas dans un autre univers et LIV en vérifie l’autonomie. |

Les dépendances transversales ne donnent pas à plusieurs agents la responsabilité simultanée d’un contrat partagé. Au niveau 3, isoler d’abord le résultat commun et sa vérification, puis répartir les travaux indépendants. Les preuves et décisions techniques demeurent dans les documents spécialisés.

### Questions pour la prochaine revue

1. Une partie installée traverse-t-elle réellement deux accès distincts avec un délai acceptable pour les deux joueurs ?
2. Un nouvel auteur termine-t-il l’aventure et la reprend-il sans assistance extérieure, avec et sans modèle ?
3. Quelles familles de décors restent visuellement correctes mais physiquement inutilisables ?
4. Quels comportements de Tidewater exigent encore une intervention hors Studio ou dépendent de son identité ?
5. Une mise à jour laisse-t-elle la campagne jouable quand un modèle, une règle ou une ressource change de version ?

