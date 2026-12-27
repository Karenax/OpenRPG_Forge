# Niveau 4 · Fiches techniques d’OpenRPG Forge

12 décembre 2026 · [Vision](VISION_FORGE.md) · [Stratégie](STRATEGIE_FORGE.md) · [Plan d’action](ACTIONS_FORGE.md) · [Protocole Gate 8](GATE8_IMPLEMENTATION_PLAN.md)

**202 fiches pour 202 actions**, réparties entre 16 domaines et 48 thèmes. L’index renvoie aux documents de mission. Les résultats, statuts et décisions restent au [niveau 3](ACTIONS_FORGE.md) et dans les preuves du domaine. Une fiche rédigée ne démontre ni l’implémentation ni la qualification.

| Périmètre | Fiches | Travail permis par le plan |
| --- | ---: | --- |
| [Jalon actif](#actif) | 48 | Coopération privée. Commencer par les deux points d’entrée, puis vérifier les prérequis individuels. |
| [Suite](#domaines) | 122 | Missions préparées pour la suite. Leur exécution dépend des priorités et des entrées confirmées. |
| [Décision](#arbitrages) | 32 | [Arbitrages validés le 26 décembre](ACTIONS_FORGE.md#arbitrages-32). Les limites datées priment sur les mentions d’attente initiales. |

[Domaines](#domaines) · [Décisions du 26 décembre 2026](#arbitrages) · [Fichiers partagés](#partages) · [Contrôles de cohérence](#revue)

## Par où commencer

- [QUA-11](travaux/QUA-11.md) fixe le candidat, les matrices et les seuils avant mesure. [UX-24](travaux/UX-24.md) peut préparer et examiner en parallèle le trajet de refus au clavier. Vérifier la concordance du candidat avant de retenir une preuve.
- Dès que le manifeste est vérifié, lancer séparément [RES-11](travaux/RES-11.md), [QUA-21](travaux/QUA-21.md) et [QUA-31](travaux/QUA-31.md). Réserver les deux accès Internet et les postes physiques pour [RES-32](travaux/RES-32.md). Prévoir deux séries d’endurance de deux heures pour [RES-33](travaux/RES-33.md).
- Les rangs indiquent la profondeur des dépendances. Dans le périmètre autorisé, une mission peut commencer dès validation de ses propres entrées sans attendre tout le rang précédent. Une mesure de performance doit disposer de la machine sans autre charge concurrente extérieure au protocole.
- Chaque agent reçoit le fichier de sa mission, l’accès au même dépôt, le manifeste et les reçus de ses prérequis. Il peut préparer son essai seul. La coordination réserve les fichiers avant correction et fournit des campagnes et sorties distinctes. Les suggestions de commandes ont été rapprochées des sources. Leur exécution et les essais installés restent à faire.
- Une fiche de vérification ne donne pas une autorisation générale d’implémentation. En cas de fonction absente, signaler le cas non couvert, la règle attendue et les dépendances. Ne pas ajouter de protocole réseau, de migration, de service ou de chemin spécifique au jeu par simple déduction du titre.
- Remettre au vérificateur indépendant le résultat, les limites, le diff éventuel et les preuves expurgées. Consigner la revue selon le [niveau 3](ACTIONS_FORGE.md). Seul le propriétaire décide du changement de jalon.

<a id="actif"></a>
## Jalon actif · ordre des 48 missions

| Rang | Fiche | Résultat visé | Après | Scénarios |
| --- | --- | --- | --- | --- |
| 1 | [QUA-11](travaux/QUA-11.md) | Fixer le candidat, les scénarios, les seuils et le périmètre des machines | — | N01–N11 |
| 1 | [UX-24](travaux/UX-24.md) | Vérifier les commandes de l’hôte et le retour au lanceur | — | N01 N09 N11 |
| 2 | [QUA-21](travaux/QUA-21.md) | Vérifier les permissions, les données partagées et les entrées invalides | QUA-11 | N05 N09 N11 |
| 2 | [QUA-31](travaux/QUA-31.md) | Prévoir l’espace des essais, les données communes et la conservation des résultats | QUA-11 | Endurance |
| 2 | [RES-11](travaux/RES-11.md) | Mesurer le parcours en solo et recenser les besoins du serveur | QUA-11 | N01 |
| 3 | [SAV-12](travaux/SAV-12.md) | Identifier campagne, joueur, zone et révision de chaque module | RES-11 | N07 N09 |
| 3 | [SIM-31](travaux/SIM-31.md) | Recenser les dépendances à la caméra, au rendu et à l’horloge locale | RES-11 | N01 |
| 4 | [RES-12](travaux/RES-12.md) | Comparer les transports avec un serveur et deux clients installés distincts | SIM-31 | N01 N03 |
| 4 | [SAV-13](travaux/SAV-13.md) | Empêcher deux ouvertures concurrentes de la même campagne | SAV-12 | N10 |
| 5 | [LIV-13](travaux/LIV-13.md) | Installer le jeu et les options d’hôte sur deux machines | RES-12 | N01 N02 |
| 5 | [REC-14](travaux/REC-14.md) | Vérifier choix simultanés et progression personnelle ou commune | RES-12 | N04 N06 N07 |
| 5 | [RES-13](travaux/RES-13.md) | Comparer anticipation locale, correction et interpolation à plusieurs cadences | RES-12 | N01 N03 |
| 5 | [RES-21](travaux/RES-21.md) | Vérifier identité du serveur, invitation, version et places disponibles | RES-12 | N01 N09 |
| 5 | [RPG-23](travaux/RPG-23.md) | Vérifier cible, menace, santé, interruption, mort et retour en groupe | RES-12 | N03 N05 N06 |
| 5 | [RPG-31](travaux/RPG-31.md) | Arbitrer le ramassage concurrent d’un objet unique | RES-12 | N04 N06 |
| 5 | [SAV-21](travaux/SAV-21.md) | Relier chaque confirmation à une écriture durable et dédupliquée | SAV-13 | N06 N10 |
| 5 | [SIM-32](travaux/SIM-32.md) | Contrôler déplacement, portée et contacts côté serveur | RES-12 | N05 |
| 6 | [LIV-14](travaux/LIV-14.md) | Expliquer les erreurs de connexion depuis le lanceur | LIV-13 | N02 N09 |
| 6 | [LIV-21](travaux/LIV-21.md) | Contrôler versions, espace requis et reprise de téléchargement | LIV-13 | Maintenance |
| 6 | [RES-14](travaux/RES-14.md) | Rejouer la charge à quatre joueurs avec rencontre et sauvegarde | RES-13 | N01 N03 N05 |
| 6 | [RES-22](travaux/RES-22.md) | Lier la reprise au joueur et au personnage autorisés | RES-21 | N07 N11 |
| 6 | [RES-24](travaux/RES-24.md) | Vérifier présence, expulsion, arrêt explicite et sauvegarde depuis la fenêtre hôte | RES-21 UX-24 | N07 N10 N11 |
| 6 | [RES-31](travaux/RES-31.md) | Rejouer réseau local, Internet simulé et réseau dégradé | RES-13 | N03 N06 N07 |
| 6 | [RPG-24](travaux/RPG-24.md) | Rejouer les règles de groupe et le partage d’expérience | RPG-23 | N05 N06 N07 |
| 6 | [RPG-32](travaux/RPG-32.md) | Vérifier consommation, échange, capacité et coûts en cas de refus | RPG-31 | N04 N06 |
| 6 | [SAV-22](travaux/SAV-22.md) | Reprendre après espace insuffisant, écriture interrompue ou copie corrompue | SAV-21 | N06 N10 |
| 6 | [SAV-24](travaux/SAV-24.md) | Préparer la destination puis confirmer une seule arrivée | SAV-21 | N06 N08 |
| 6 | [SIM-33](travaux/SIM-33.md) | Arbitrer deux commandes opposées sur une ouverture | SIM-32 | N05 N08 N10 |
| 7 | [LIV-22](travaux/LIV-22.md) | Vérifier le paquet puis réparer ou restaurer la version précédente | LIV-21 | Maintenance N10 |
| 7 | [RES-15](travaux/RES-15.md) | Mesurer séparément la capacité à huit joueurs | RES-14 | N01 N11 |
| 7 | [RES-16](travaux/RES-16.md) | Comparer joueurs simulés et graphiques concentrés puis dispersés | RES-14 | N01 N03 N08 |
| 7 | [RES-23](travaux/RES-23.md) | Tester les limites de débit, de taille et les droits des invités | RES-22 QUA-21 | N09 N11 |
| 7 | [RES-25](travaux/RES-25.md) | Confronter les compteurs d’hébergement aux mesures du système | RES-24 | N01 N10 |
| 7 | [RES-26](travaux/RES-26.md) | Rejouer invitations courtes, codes choisis et anciennes adresses | RES-22 | N01 N09 N11 |
| 7 | [RES-34](travaux/RES-34.md) | Simuler un fournisseur lent, absent ou en concurrence avec le jeu | RES-14 | N03 N06 |
| 7 | [RPG-33](travaux/RPG-33.md) | Contrôler récompense et échec de quête après reconnexion | RPG-32 SAV-21 | N06 N10 |
| 7 | [SAV-23](travaux/SAV-23.md) | Migrer une ancienne campagne sur une copie isolée | SAV-22 | N08 N10 |
| 7 | [SAV-31](travaux/SAV-31.md) | Réconcilier un invité avec une copie locale ancienne | SAV-24 RES-22 | N07 N08 |
| 7 | [SAV-32](travaux/SAV-32.md) | Organiser la restauration réservée à l’hôte | SAV-22 | N10 N11 |
| 7 | [SIM-34](travaux/SIM-34.md) | Comparer les trajectoires dans les angles et sur les pentes | SIM-33 RES-13 | N01 N03 N05 |
| 8 | [RES-32](travaux/RES-32.md) | Tester la coopération sur deux accès Internet indépendants | RES-23 RES-31 LIV-13 | N02 N07 N09 |
| 8 | [RES-33](travaux/RES-33.md) | Comparer hôte joueur et serveur dédié avec et sans administration | RES-25 RES-14 LIV-13 | N01 N10 |
| 8 | [SAV-33](travaux/SAV-33.md) | Tester le retour à une version compatible du jeu | SAV-23 LIV-22 | N09 N10 |
| 9 | [QUA-32](travaux/QUA-32.md) | Comparer mesures avant et après correction sur le même trajet | QUA-31 RES-33 | N01 N03 |
| 9 | [RES-35](travaux/RES-35.md) | Rejouer le parcours complet sur une version installée unique | RES-32 RES-33 RES-34 SAV-31 SAV-32 SAV-33 RPG-24 RPG-33 REC-14 SIM-34 | N01 N02 N04 N06 N07 N08 N10 |
| 10 | [RES-36](travaux/RES-36.md) | Vérifier les résultats sous charge et après renouvellement des places | RES-26 RES-16 RES-15 RES-35 | N01 N03 N07 N11 |
| 11 | [QUA-12](travaux/QUA-12.md) | Rejouer indépendamment les onze scénarios réseau et les parcours humains | RES-36 LIV-14 QUA-32 | N01–N11 |
| 12 | [QUA-13](travaux/QUA-13.md) | Revoir les réserves avec le propriétaire avant tout changement de jalon | QUA-12 | N01–N11 |

<a id="domaines"></a>
## Accès par domaine

Le rang est calculé à partir du plus long enchaînement de prérequis, toutes phases comprises. Il ne donne ni durée ni autorisation de lancement. Les 232 dépendances directes forment 13 rangs dans le plan complet. Pour consulter une mission, ouvrir son identifiant.

| Domaine | Jalon actif | Suite | Décision | Ensemble |
| --- | ---: | ---: | ---: | ---: |
| [STU · Studio et projets](#stu) | 0 | 12 | 1 | 13 |
| [UX · Ergonomie et accessibilité](#ux) | 1 | 10 | 0 | 11 |
| [MON · Terrains, bâtiments et zones](#mon) | 0 | 12 | 0 | 12 |
| [BIB · Création des assets et bibliothèque](#bib) | 0 | 14 | 1 | 15 |
| [IA · Création assistée par IA](#ia) | 0 | 16 | 2 | 18 |
| [RPG · Personnages, règles et progression](#rpg) | 5 | 6 | 2 | 13 |
| [REC · Dialogues, quêtes et mondes vivants](#rec) | 1 | 6 | 7 | 14 |
| [MOT · Rendu et performance](#mot) | 0 | 10 | 1 | 11 |
| [ART · Direction artistique, animation et son](#art) | 0 | 9 | 1 | 10 |
| [SIM · Physique, navigation et comportements](#sim) | 4 | 6 | 0 | 10 |
| [SAV · Sauvegardes et campagnes](#sav) | 9 | 1 | 1 | 11 |
| [RES · Coopération et serveur](#res) | 18 | 0 | 1 | 19 |
| [LIV · Export, lanceur et mises à jour](#liv) | 4 | 5 | 3 | 12 |
| [SOC · Architecture, formats et extensions](#soc) | 0 | 10 | 1 | 11 |
| [QUA · Qualité, sécurité et performances](#qua) | 6 | 5 | 1 | 12 |
| [REF · Jeux de référence et indépendance](#ref) | 0 | 0 | 10 | 10 |
| **Total** | **48** | **122** | **32** | **202** |

<a id="stu"></a>
### STU · Studio et projets

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#stu) · [Suivi](ACTIONS_FORGE.md#stu)

#### STU.1 Entrée dans le projet

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [STU-11](travaux/STU-11.md) | Suite | 1 | Cartographier les accès actuels par profil et par commande | — |
| [STU-12](travaux/STU-12.md) | Suite | 2 | Réunir création, ouverture, projets récents et récupération | [STU-11](travaux/STU-11.md) |
| [STU-13](travaux/STU-13.md) | Suite | 3 | Synchroniser recherche, arbre, vue 3D et inspecteur | [STU-12](travaux/STU-12.md) |
| [STU-14](travaux/STU-14.md) | Suite | 4 | Ouvrir les documents liés avec leur contexte | [STU-13](travaux/STU-13.md) |

#### STU.2 Modèles et exceptions

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [STU-21](travaux/STU-21.md) | Suite | 4 | Afficher la source des valeurs héritées et locales | [STU-13](travaux/STU-13.md) |
| [STU-22](travaux/STU-22.md) | Suite | 5 | Prévisualiser les effets d’une édition groupée | [STU-21](travaux/STU-21.md) |
| [STU-23](travaux/STU-23.md) | Suite | 6 | Permettre de détacher une occurrence ou rétablir son héritage | [STU-22](travaux/STU-22.md) |
| [STU-24](travaux/STU-24.md) | Suite | 7 | Signaler les usages avant suppression ou remplacement | [STU-23](travaux/STU-23.md) |

#### STU.3 Essai et retour à l’atelier

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [STU-31](travaux/STU-31.md) | Suite | 5 | Restaurer les documents et l’historique après interruption | [STU-14](travaux/STU-14.md) |
| [STU-32](travaux/STU-32.md) | Suite | 6 | Lancer le jeu séparément depuis une sélection | [STU-31](travaux/STU-31.md) |
| [STU-33](travaux/STU-33.md) | Suite | 7 | Relier une erreur de jeu à la propriété à corriger | [STU-32](travaux/STU-32.md) |
| [STU-34](travaux/STU-34.md) | Suite | 8 | Réunir les réglages et les deux parcours d’export | [STU-33](travaux/STU-33.md), [LIV-12](travaux/LIV-12.md) |
| [STU-35](travaux/STU-35.md) | Décision | 9 | Retirer les anciens accès après comparaison par profil | [STU-34](travaux/STU-34.md), [STU-24](travaux/STU-24.md), [UX-23](travaux/UX-23.md) |

<a id="ux"></a>
### UX · Ergonomie et accessibilité

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#ux) · [Suivi](ACTIONS_FORGE.md#ux)

#### UX.1 Repères communs

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [UX-11](travaux/UX-11.md) | Suite | 1 | Établir le lexique des commandes, unités et états | — |
| [UX-12](travaux/UX-12.md) | Suite | 2 | Distinguer action principale, annulation et opération destructive | [UX-11](travaux/UX-11.md) |
| [UX-13](travaux/UX-13.md) | Suite | 3 | Différencier chargement, projet vide, accès refusé et indisponibilité | [UX-12](travaux/UX-12.md) |

#### UX.2 Navigation et lisibilité

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [UX-21](travaux/UX-21.md) | Suite | 3 | Revoir ordre de tabulation, raccourcis et retour du focus | [UX-12](travaux/UX-12.md) |
| [UX-22](travaux/UX-22.md) | Suite | 4 | Doubler les indices de couleur par texte, forme ou symbole | [UX-21](travaux/UX-21.md) |
| [UX-23](travaux/UX-23.md) | Suite | 5 | Tester panneaux denses et textes agrandis de 1080p à 4K | [UX-22](travaux/UX-22.md) |
| [UX-24](travaux/UX-24.md) | Jalon actif | 1 | Vérifier les commandes de l’hôte et le retour au lanceur | — |

#### UX.3 Confort et compréhension

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [UX-31](travaux/UX-31.md) | Suite | 2 | Externaliser les textes avec pluriels, variables et langue de secours | [UX-11](travaux/UX-11.md) |
| [UX-32](travaux/UX-32.md) | Suite | 3 | Régler sous-titres, taille des textes et identification du locuteur | [UX-31](travaux/UX-31.md) |
| [UX-33](travaux/UX-33.md) | Suite | 3 | Enregistrer commandes remappées, sensibilité et réduction des mouvements | [UX-12](travaux/UX-12.md) |
| [UX-34](travaux/UX-34.md) | Suite | 4 | Proposer un remède avant les détails techniques | [UX-13](travaux/UX-13.md) |

<a id="mon"></a>
### MON · Terrains, bâtiments et zones

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#mon) · [Suivi](ACTIONS_FORGE.md#mon)

#### MON.1 Du croquis au terrain

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [MON-11](travaux/MON-11.md) | Suite | 1 | Transformer un croquis en relief à l’échelle du projet | — |
| [MON-12](travaux/MON-12.md) | Suite | 2 | Régler les brosses de hauteur, lissage et matériaux | [MON-11](travaux/MON-11.md) |
| [MON-13](travaux/MON-13.md) | Suite | 3 | Tracer cours d’eau, routes et rives avec des courbes éditables | [MON-12](travaux/MON-12.md) |
| [MON-14](travaux/MON-14.md) | Suite | 4 | Peindre biomes, densités et zones interdites | [MON-13](travaux/MON-13.md) |

#### MON.2 Du dehors au dedans

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [MON-21](travaux/MON-21.md) | Suite | 2 | Assembler murs, ouvertures et étages avec repères d’accrochage | [MON-11](travaux/MON-11.md) |
| [MON-22](travaux/MON-22.md) | Suite | 3 | Vérifier gabarits de passage, escaliers et hauteur libre | [MON-21](travaux/MON-21.md), [SIM-11](travaux/SIM-11.md) |
| [MON-23](travaux/MON-23.md) | Suite | 4 | Relier entrées et points d’arrivée dans les deux sens | [MON-22](travaux/MON-22.md) |
| [MON-24](travaux/MON-24.md) | Suite | 5 | Détecter les zones inaccessibles avant export | [MON-23](travaux/MON-23.md) |

#### MON.3 Régénération locale

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [MON-31](travaux/MON-31.md) | Suite | 5 | Enregistrer graine, version de recette et identités des placements | [MON-14](travaux/MON-14.md) |
| [MON-32](travaux/MON-32.md) | Suite | 6 | Protéger les retouches par masques et verrous | [MON-31](travaux/MON-31.md) |
| [MON-33](travaux/MON-33.md) | Suite | 7 | Recalculer les seuls secteurs affectés et leurs bordures | [MON-32](travaux/MON-32.md) |
| [MON-34](travaux/MON-34.md) | Suite | 8 | Rejouer la traversée après annulation, réouverture et export | [MON-33](travaux/MON-33.md), [MON-23](travaux/MON-23.md) |

<a id="bib"></a>
### BIB · Création des assets et bibliothèque

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#bib) · [Suivi](ACTIONS_FORGE.md#bib)

#### BIB.1 Recréation des modèles

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [BIB-11](travaux/BIB-11.md) | Suite | 1 | Rapprocher les 26 632 tâches des objets, variantes et niveaux de détail | — |
| [BIB-12](travaux/BIB-12.md) | Suite | 2 | Constituer des lots par famille et isoler les sources incomplètes | [BIB-11](travaux/BIB-11.md) |
| [BIB-13](travaux/BIB-13.md) | Suite | 3 | Recréer géométrie, échelle, axes, pivots et assemblages | [BIB-12](travaux/BIB-12.md) |
| [BIB-14](travaux/BIB-14.md) | Suite | 4 | Comparer textures, matériaux, transparence et détails selon la distance | [BIB-13](travaux/BIB-13.md) |
| [BIB-15](travaux/BIB-15.md) | Suite | 5 | Contrôler les collisions et usages de chaque famille dans l’éditeur existant | [BIB-14](travaux/BIB-14.md), [SIM-11](travaux/SIM-11.md) |
| [BIB-16](travaux/BIB-16.md) | Suite | 6 | Réessayer les familles en échec avant de poursuivre le lot suivant | [BIB-15](travaux/BIB-15.md) |

#### BIB.2 Recherche et révisions

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [BIB-21](travaux/BIB-21.md) | Suite | 2 | Associer provenance, licence, empreinte et dépendances à chaque version | [BIB-11](travaux/BIB-11.md) |
| [BIB-22](travaux/BIB-22.md) | Suite | 3 | Décrire dimensions, fonction et conditions de placement | [BIB-21](travaux/BIB-21.md) |
| [BIB-23](travaux/BIB-23.md) | Suite | 4 | Vérifier la recherche sémantique sur un jeu de requêtes métier | [BIB-22](travaux/BIB-22.md) |
| [BIB-24](travaux/BIB-24.md) | Suite | 3 | Épingler la révision utilisée par une scène | [BIB-21](travaux/BIB-21.md) |
| [BIB-25](travaux/BIB-25.md) | Suite | 4 | Distinguer une nouvelle variante de la révision du même objet | [BIB-24](travaux/BIB-24.md) |

#### BIB.3 Publication et conservation

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [BIB-31](travaux/BIB-31.md) | Suite | 7 | Publier les objets qualifiés par le pilote de la bibliothèque | [BIB-16](travaux/BIB-16.md), [BIB-25](travaux/BIB-25.md) |
| [BIB-32](travaux/BIB-32.md) | Suite | 8 | Reconstruire et contrôler l’index de tout le catalogue actif à chaque publication | [BIB-31](travaux/BIB-31.md) |
| [BIB-33](travaux/BIB-33.md) | Suite | 9 | Séparer les compteurs de tâches, objets complets, placements jouables et droits | [BIB-32](travaux/BIB-32.md) |
| [BIB-34](travaux/BIB-34.md) | Décision | 9 | Mutualiser les fichiers identiques après essai de restauration | [BIB-32](travaux/BIB-32.md) |

<a id="ia"></a>
### IA · Création assistée par IA

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#ia) · [Suivi](ACTIONS_FORGE.md#ia)

#### IA.1 Assistance facultative

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [IA-11](travaux/IA-11.md) | Suite | 1 | Configurer, tester et désactiver un fournisseur sans exposer ses clés | — |
| [IA-12](travaux/IA-12.md) | Suite | 2 | Préparer le contexte à partir de la sélection et des ressources autorisées | [IA-11](travaux/IA-11.md) |
| [IA-13](travaux/IA-13.md) | Suite | 3 | Séparer accès en lecture et autorisations de modification par outil | [IA-12](travaux/IA-12.md) |
| [IA-14](travaux/IA-14.md) | Suite | 4 | Comparer un fournisseur réel autorisé et un simulateur | [IA-13](travaux/IA-13.md) |
| [IA-15](travaux/IA-15.md) | Suite | 2 | Reprendre les anciens réglages lors du changement de fournisseur | [IA-11](travaux/IA-11.md) |

#### IA.2 Revue avant application

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [IA-21](travaux/IA-21.md) | Suite | 4 | Afficher périmètre, données envoyées, coût maximal et durée prévue | [IA-13](travaux/IA-13.md) |
| [IA-22](travaux/IA-22.md) | Suite | 5 | Simuler les commandes et présenter les changements par objet | [IA-21](travaux/IA-21.md), [SOC-12](travaux/SOC-12.md) |
| [IA-23](travaux/IA-23.md) | Suite | 6 | Revalider la révision, les identités et les conflits après retouche | [IA-22](travaux/IA-22.md) |
| [IA-24](travaux/IA-24.md) | Suite | 7 | Suivre annulation, coupure, dépassement du budget et reprise | [IA-23](travaux/IA-23.md) |
| [IA-25](travaux/IA-25.md) | Suite | 7 | Regrouper réponse, objectif et porte dans une modification annulable | [IA-23](travaux/IA-23.md), [REC-11](travaux/REC-11.md) |

#### IA.3 Correction et bénéfice

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [IA-31](travaux/IA-31.md) | Suite | 8 | Aligner les commandes du Studio, de la ligne de commande et des outils IA | [IA-24](travaux/IA-24.md) |
| [IA-32](travaux/IA-32.md) | Suite | 9 | Proposer une correction limitée à la cause d’une quête bloquée | [IA-31](travaux/IA-31.md), [STU-33](travaux/STU-33.md) |
| [IA-33](travaux/IA-33.md) | Suite | 10 | Comparer les temps de création avec et sans aide sur deux aventures équivalentes | [IA-32](travaux/IA-32.md), [QUA-14](travaux/QUA-14.md) |
| [IA-34](travaux/IA-34.md) | Décision | 9 | Remplacer les identifiants proposés par le modèle par ceux du projet | [IA-31](travaux/IA-31.md) |
| [IA-35](travaux/IA-35.md) | Suite | 10 | Détecter une porte inaccessible, une destination absente et une double récompense | [IA-25](travaux/IA-25.md), [IA-32](travaux/IA-32.md) |
| [IA-36](travaux/IA-36.md) | Suite | 11 | Composer le gué et le moulin avec les ressources compatibles du catalogue | [IA-35](travaux/IA-35.md), [BIB-23](travaux/BIB-23.md), [MON-34](travaux/MON-34.md) |
| [IA-37](travaux/IA-37.md) | Suite | 12 | Construire trois quêtes liées sur deux zones par étapes révisables | [IA-36](travaux/IA-36.md), [REC-13](travaux/REC-13.md) |
| [IA-38](travaux/IA-38.md) | Décision | 13 | Refaire le parcours assisté dans un univers indépendant | [IA-37](travaux/IA-37.md), [REF-31](travaux/REF-31.md) |

<a id="rpg"></a>
### RPG · Personnages, règles et progression

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#rpg) · [Suivi](ACTIONS_FORGE.md#rpg)

#### RPG.1 Règles des personnages

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [RPG-11](travaux/RPG-11.md) | Suite | 1 | Rendre éditables caractéristiques, origine, progression et plafonds | — |
| [RPG-12](travaux/RPG-12.md) | Suite | 2 | Relier équipement, emplacements, compétences et effets temporaires | [RPG-11](travaux/RPG-11.md) |
| [RPG-13](travaux/RPG-13.md) | Suite | 3 | Décrire ciblage, portée, ressources et délais des capacités | [RPG-12](travaux/RPG-12.md) |
| [RPG-14](travaux/RPG-14.md) | Décision | 4 | Déplacer les constantes propres au jeu vers ses réglages | [RPG-13](travaux/RPG-13.md) |

#### RPG.2 Rencontres et groupe

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [RPG-21](travaux/RPG-21.md) | Suite | 2 | Relier exploration, éléments du décor et solutions alternatives | [RPG-11](travaux/RPG-11.md) |
| [RPG-22](travaux/RPG-22.md) | Suite | 3 | Définir relations de faction, détection et sortie de rencontre | [RPG-21](travaux/RPG-21.md) |
| [RPG-23](travaux/RPG-23.md) | Jalon actif | 5 | Vérifier cible, menace, santé, interruption, mort et retour en groupe | [RES-12](travaux/RES-12.md) |
| [RPG-24](travaux/RPG-24.md) | Jalon actif | 6 | Rejouer les règles de groupe et le partage d’expérience | [RPG-23](travaux/RPG-23.md) |
| [RPG-25](travaux/RPG-25.md) | Décision | 4 | Étudier une pause tactique sur une rencontre courte | [RPG-22](travaux/RPG-22.md) |

#### RPG.3 Échanges et conséquences

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [RPG-31](travaux/RPG-31.md) | Jalon actif | 5 | Arbitrer le ramassage concurrent d’un objet unique | [RES-12](travaux/RES-12.md) |
| [RPG-32](travaux/RPG-32.md) | Jalon actif | 6 | Vérifier consommation, échange, capacité et coûts en cas de refus | [RPG-31](travaux/RPG-31.md) |
| [RPG-33](travaux/RPG-33.md) | Jalon actif | 7 | Contrôler récompense et échec de quête après reconnexion | [RPG-32](travaux/RPG-32.md), [SAV-21](travaux/SAV-21.md) |
| [RPG-34](travaux/RPG-34.md) | Suite | 8 | Rejouer les échanges sur un module aux règles différentes | [RPG-33](travaux/RPG-33.md), [RPG-13](travaux/RPG-13.md) |

<a id="rec"></a>
### REC · Dialogues, quêtes et mondes vivants

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#rec) · [Suivi](ACTIONS_FORGE.md#rec)

#### REC.1 Conséquences des choix

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [REC-11](travaux/REC-11.md) | Suite | 1 | Relier conditions, répliques, variables et objectifs dans les deux sens | — |
| [REC-12](travaux/REC-12.md) | Suite | 2 | Signaler branches inaccessibles, cycles sans issue et références cassées | [REC-11](travaux/REC-11.md) |
| [REC-13](travaux/REC-13.md) | Suite | 3 | Reporter un choix vers une autre zone et une quête ultérieure | [REC-12](travaux/REC-12.md) |
| [REC-14](travaux/REC-14.md) | Jalon actif | 5 | Vérifier choix simultanés et progression personnelle ou commune | [RES-12](travaux/RES-12.md) |

#### REC.2 Scènes et événements

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [REC-21](travaux/REC-21.md) | Suite | 2 | Ordonner dialogues, caméra et déclencheurs dans une scène interruptible | [REC-11](travaux/REC-11.md) |
| [REC-22](travaux/REC-22.md) | Suite | 3 | Borner scripts et événements temporels par conditions et durée | [REC-21](travaux/REC-21.md) |
| [REC-23](travaux/REC-23.md) | Suite | 4 | Expliquer les réactions de faction et l’ordre des événements | [REC-22](travaux/REC-22.md), [RPG-22](travaux/RPG-22.md) |

#### REC.3 Village vivant à étudier

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [REC-31](travaux/REC-31.md) | Décision | 5 | Définir une mémoire limitée des faits connus par chaque habitant | [REC-23](travaux/REC-23.md) |
| [REC-32](travaux/REC-32.md) | Décision | 6 | Simuler métiers, ressources et échanges à l’échelle du village | [REC-31](travaux/REC-31.md) |
| [REC-33](travaux/REC-33.md) | Décision | 7 | Étudier des événements émergents avec un scénario de secours | [REC-32](travaux/REC-32.md) |
| [REC-34](travaux/REC-34.md) | Décision | 6 | Régler objectifs, secrets et limites d’autonomie depuis le Studio | [REC-31](travaux/REC-31.md) |
| [REC-35](travaux/REC-35.md) | Décision | 7 | Comparer dialogue libre, décision assistée et comportement sans modèle | [REC-34](travaux/REC-34.md) |
| [REC-36](travaux/REC-36.md) | Décision | 8 | Évaluer la cohérence du village après un vol puis une restitution | [REC-35](travaux/REC-35.md), [REC-33](travaux/REC-33.md) |
| [REC-37](travaux/REC-37.md) | Décision | 9 | Étudier une direction narrative qui repère répétitions et contradictions | [REC-36](travaux/REC-36.md) |

<a id="mot"></a>
### MOT · Rendu et performance

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#mot) · [Suivi](ACTIONS_FORGE.md#mot)

#### MOT.1 Parité des vues

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [MOT-11](travaux/MOT-11.md) | Suite | 1 | Comparer caméra, matériaux, ombres et lumière du Studio à l’export | — |
| [MOT-12](travaux/MOT-12.md) | Suite | 2 | Préchauffer les effets et rendre les replis graphiques explicites | [MOT-11](travaux/MOT-11.md) |
| [MOT-13](travaux/MOT-13.md) | Suite | 3 | Distinguer les capacités natives et celles du navigateur | [MOT-12](travaux/MOT-12.md) |

#### MOT.2 Déplacement et mémoire

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [MOT-21](travaux/MOT-21.md) | Suite | 2 | Mesurer temps processeur, carte graphique, mémoire et appels de dessin par secteur | [MOT-11](travaux/MOT-11.md) |
| [MOT-22](travaux/MOT-22.md) | Suite | 3 | Ajuster le chargement progressif et la libération des zones | [MOT-21](travaux/MOT-21.md) |
| [MOT-23](travaux/MOT-23.md) | Suite | 4 | Regrouper végétation et objets lointains puis cacher les éléments hors vue | [MOT-22](travaux/MOT-22.md) |
| [MOT-24](travaux/MOT-24.md) | Suite | 5 | Ajuster ombres, transparence, effets volumétriques et eau selon le profil | [MOT-23](travaux/MOT-23.md) |

#### MOT.3 Comparaison graphique

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [MOT-31](travaux/MOT-31.md) | Suite | 6 | Rejouer quatre profils sur plans fixes et parcours en mouvement | [MOT-24](travaux/MOT-24.md) |
| [MOT-32](travaux/MOT-32.md) | Suite | 7 | Comparer à froid et à chaud sur matériel et réglages identiques | [MOT-31](travaux/MOT-31.md) |
| [MOT-33](travaux/MOT-33.md) | Suite | 8 | Faire examiner relief, végétation, eau, atmosphère et suivi du personnage | [MOT-32](travaux/MOT-32.md) |
| [MOT-34](travaux/MOT-34.md) | Décision | 9 | Retirer les variantes de rendu devenues redondantes | [MOT-33](travaux/MOT-33.md) |

<a id="art"></a>
### ART · Direction artistique, animation et son

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#art) · [Suivi](ACTIONS_FORGE.md#art)

#### ART.1 Identité des lieux

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [ART-11](travaux/ART-11.md) | Suite | 1 | Définir des palettes, matières et repères visuels par univers | — |
| [ART-12](travaux/ART-12.md) | Suite | 2 | Régler météo, heure et lumière intérieure depuis le Studio | [ART-11](travaux/ART-11.md) |
| [ART-13](travaux/ART-13.md) | Suite | 3 | Vérifier la lisibilité des objets actifs dans chaque ambiance | [ART-12](travaux/ART-12.md) |

#### ART.2 Animation et contacts

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [ART-21](travaux/ART-21.md) | Suite | 1 | Associer squelettes et animations aux profils de déplacement | — |
| [ART-22](travaux/ART-22.md) | Suite | 2 | Synchroniser gestes, contacts et changement d’état du décor | [ART-21](travaux/ART-21.md) |
| [ART-23](travaux/ART-23.md) | Suite | 3 | Vérifier les transitions à distance et au retour de caméra | [ART-22](travaux/ART-22.md) |

#### ART.3 Paysage sonore

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [ART-31](travaux/ART-31.md) | Suite | 3 | Déclarer voix, effets, musiques et droits par langue | [BIB-21](travaux/BIB-21.md) |
| [ART-32](travaux/ART-32.md) | Suite | 4 | Régler portée, direction, ambiance et transition musicale par lieu | [ART-31](travaux/ART-31.md) |
| [ART-33](travaux/ART-33.md) | Suite | 5 | Équilibrer voix, musique et effets lors de la reprise | [ART-32](travaux/ART-32.md), [UX-32](travaux/UX-32.md) |
| [ART-34](travaux/ART-34.md) | Décision | 9 | Écarter les effets inaccessibles ou trop coûteux après revue | [ART-33](travaux/ART-33.md), [MOT-33](travaux/MOT-33.md) |

<a id="sim"></a>
### SIM · Physique, navigation et comportements

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#sim) · [Suivi](ACTIONS_FORGE.md#sim)

#### SIM.1 Surfaces et obstacles

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SIM-11](travaux/SIM-11.md) | Suite | 1 | Visualiser séparément forme visible, collision et sol praticable | — |
| [SIM-12](travaux/SIM-12.md) | Suite | 2 | Actualiser collisions et chemins après déplacement d’un mur | [SIM-11](travaux/SIM-11.md) |
| [SIM-13](travaux/SIM-13.md) | Suite | 3 | Comparer les solutions de navigation existantes sur la même zone | [SIM-12](travaux/SIM-12.md) |

#### SIM.2 Déplacement des compagnons

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SIM-21](travaux/SIM-21.md) | Suite | 3 | Rejouer pentes, seuils et obstacles avec plusieurs gabarits | [SIM-12](travaux/SIM-12.md) |
| [SIM-22](travaux/SIM-22.md) | Suite | 4 | Régler perception, poursuite et perte de vue | [SIM-21](travaux/SIM-21.md) |
| [SIM-23](travaux/SIM-23.md) | Suite | 5 | Organiser le franchissement en groupe et la recherche d’un détour | [SIM-22](travaux/SIM-22.md) |

#### SIM.3 Simulation partagée

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SIM-31](travaux/SIM-31.md) | Jalon actif | 3 | Recenser les dépendances à la caméra, au rendu et à l’horloge locale | [RES-11](travaux/RES-11.md) |
| [SIM-32](travaux/SIM-32.md) | Jalon actif | 5 | Contrôler déplacement, portée et contacts côté serveur | [RES-12](travaux/RES-12.md) |
| [SIM-33](travaux/SIM-33.md) | Jalon actif | 6 | Arbitrer deux commandes opposées sur une ouverture | [SIM-32](travaux/SIM-32.md) |
| [SIM-34](travaux/SIM-34.md) | Jalon actif | 7 | Comparer les trajectoires dans les angles et sur les pentes | [SIM-33](travaux/SIM-33.md), [RES-13](travaux/RES-13.md) |

<a id="sav"></a>
### SAV · Sauvegardes et campagnes

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#sav) · [Suivi](ACTIONS_FORGE.md#sav)

#### SAV.1 Frontières de sauvegarde

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SAV-11](travaux/SAV-11.md) | Suite | 1 | Séparer dossiers de projet, essais et parties persistantes | — |
| [SAV-12](travaux/SAV-12.md) | Jalon actif | 3 | Identifier campagne, joueur, zone et révision de chaque module | [RES-11](travaux/RES-11.md) |
| [SAV-13](travaux/SAV-13.md) | Jalon actif | 4 | Empêcher deux ouvertures concurrentes de la même campagne | [SAV-12](travaux/SAV-12.md) |

#### SAV.2 Durabilité

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SAV-21](travaux/SAV-21.md) | Jalon actif | 5 | Relier chaque confirmation à une écriture durable et dédupliquée | [SAV-13](travaux/SAV-13.md) |
| [SAV-22](travaux/SAV-22.md) | Jalon actif | 6 | Reprendre après espace insuffisant, écriture interrompue ou copie corrompue | [SAV-21](travaux/SAV-21.md) |
| [SAV-23](travaux/SAV-23.md) | Jalon actif | 7 | Migrer une ancienne campagne sur une copie isolée | [SAV-22](travaux/SAV-22.md) |
| [SAV-24](travaux/SAV-24.md) | Jalon actif | 6 | Préparer la destination puis confirmer une seule arrivée | [SAV-21](travaux/SAV-21.md) |

#### SAV.3 Retours et restauration

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SAV-31](travaux/SAV-31.md) | Jalon actif | 7 | Réconcilier un invité avec une copie locale ancienne | [SAV-24](travaux/SAV-24.md), [RES-22](travaux/RES-22.md) |
| [SAV-32](travaux/SAV-32.md) | Jalon actif | 7 | Organiser la restauration réservée à l’hôte | [SAV-22](travaux/SAV-22.md) |
| [SAV-33](travaux/SAV-33.md) | Jalon actif | 8 | Tester le retour à une version compatible du jeu | [SAV-23](travaux/SAV-23.md), [LIV-22](travaux/LIV-22.md) |
| [SAV-34](travaux/SAV-34.md) | Décision | 9 | Retirer un lecteur historique après décision de compatibilité | [SAV-33](travaux/SAV-33.md) |

<a id="res"></a>
### RES · Coopération et serveur

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#res) · [Suivi](ACTIONS_FORGE.md#res)

#### RES.1 État commun et réactivité

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [RES-11](travaux/RES-11.md) | Jalon actif | 2 | Mesurer le parcours en solo et recenser les besoins du serveur | [QUA-11](travaux/QUA-11.md) |
| [RES-12](travaux/RES-12.md) | Jalon actif | 4 | Comparer les transports avec un serveur et deux clients installés distincts | [SIM-31](travaux/SIM-31.md) |
| [RES-13](travaux/RES-13.md) | Jalon actif | 5 | Comparer anticipation locale, correction et interpolation à plusieurs cadences | [RES-12](travaux/RES-12.md) |
| [RES-14](travaux/RES-14.md) | Jalon actif | 6 | Rejouer la charge à quatre joueurs avec rencontre et sauvegarde | [RES-13](travaux/RES-13.md) |
| [RES-15](travaux/RES-15.md) | Jalon actif | 7 | Mesurer séparément la capacité à huit joueurs | [RES-14](travaux/RES-14.md) |
| [RES-16](travaux/RES-16.md) | Jalon actif | 7 | Comparer joueurs simulés et graphiques concentrés puis dispersés | [RES-14](travaux/RES-14.md) |

#### RES.2 Contrôle de la campagne

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [RES-21](travaux/RES-21.md) | Jalon actif | 5 | Vérifier identité du serveur, invitation, version et places disponibles | [RES-12](travaux/RES-12.md) |
| [RES-22](travaux/RES-22.md) | Jalon actif | 6 | Lier la reprise au joueur et au personnage autorisés | [RES-21](travaux/RES-21.md) |
| [RES-23](travaux/RES-23.md) | Jalon actif | 7 | Tester les limites de débit, de taille et les droits des invités | [RES-22](travaux/RES-22.md), [QUA-21](travaux/QUA-21.md) |
| [RES-24](travaux/RES-24.md) | Jalon actif | 6 | Vérifier présence, expulsion, arrêt explicite et sauvegarde depuis la fenêtre hôte | [RES-21](travaux/RES-21.md), [UX-24](travaux/UX-24.md) |
| [RES-25](travaux/RES-25.md) | Jalon actif | 7 | Confronter les compteurs d’hébergement aux mesures du système | [RES-24](travaux/RES-24.md) |
| [RES-26](travaux/RES-26.md) | Jalon actif | 7 | Rejouer invitations courtes, codes choisis et anciennes adresses | [RES-22](travaux/RES-22.md) |

#### RES.3 Conditions réelles

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [RES-31](travaux/RES-31.md) | Jalon actif | 6 | Rejouer réseau local, Internet simulé et réseau dégradé | [RES-13](travaux/RES-13.md) |
| [RES-32](travaux/RES-32.md) | Jalon actif | 8 | Tester la coopération sur deux accès Internet indépendants | [RES-23](travaux/RES-23.md), [RES-31](travaux/RES-31.md), [LIV-13](travaux/LIV-13.md) |
| [RES-33](travaux/RES-33.md) | Jalon actif | 8 | Comparer hôte joueur et serveur dédié avec et sans administration | [RES-25](travaux/RES-25.md), [RES-14](travaux/RES-14.md), [LIV-13](travaux/LIV-13.md) |
| [RES-34](travaux/RES-34.md) | Jalon actif | 7 | Simuler un fournisseur lent, absent ou en concurrence avec le jeu | [RES-14](travaux/RES-14.md) |
| [RES-35](travaux/RES-35.md) | Jalon actif | 9 | Rejouer le parcours complet sur une version installée unique | [RES-32](travaux/RES-32.md), [RES-33](travaux/RES-33.md), [RES-34](travaux/RES-34.md), [SAV-31](travaux/SAV-31.md), [SAV-32](travaux/SAV-32.md), [SAV-33](travaux/SAV-33.md), [RPG-24](travaux/RPG-24.md), [RPG-33](travaux/RPG-33.md), [REC-14](travaux/REC-14.md), [SIM-34](travaux/SIM-34.md) |
| [RES-36](travaux/RES-36.md) | Jalon actif | 10 | Vérifier les résultats sous charge et après renouvellement des places | [RES-26](travaux/RES-26.md), [RES-16](travaux/RES-16.md), [RES-15](travaux/RES-15.md), [RES-35](travaux/RES-35.md) |
| [RES-37](travaux/RES-37.md) | Décision | 8 | Étudier une reformulation facultative d’un indice autorisé | [RES-34](travaux/RES-34.md) |

<a id="liv"></a>
### LIV · Export, lanceur et mises à jour

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#liv) · [Suivi](ACTIONS_FORGE.md#liv)

#### LIV.1 Deux résultats d’export

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [LIV-11](travaux/LIV-11.md) | Suite | 1 | Distinguer le module réutilisable du jeu installable dans le Studio | — |
| [LIV-12](travaux/LIV-12.md) | Suite | 2 | Résoudre dépendances, identité, profils et notices depuis le projet | [LIV-11](travaux/LIV-11.md) |
| [LIV-13](travaux/LIV-13.md) | Jalon actif | 5 | Installer le jeu et les options d’hôte sur deux machines | [RES-12](travaux/RES-12.md) |
| [LIV-14](travaux/LIV-14.md) | Jalon actif | 6 | Expliquer les erreurs de connexion depuis le lanceur | [LIV-13](travaux/LIV-13.md) |

#### LIV.2 Maintenance

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [LIV-21](travaux/LIV-21.md) | Jalon actif | 6 | Contrôler versions, espace requis et reprise de téléchargement | [LIV-13](travaux/LIV-13.md) |
| [LIV-22](travaux/LIV-22.md) | Jalon actif | 7 | Vérifier le paquet puis réparer ou restaurer la version précédente | [LIV-21](travaux/LIV-21.md) |
| [LIV-23](travaux/LIV-23.md) | Suite | 8 | Distinguer désinstallation du jeu et retrait des données personnelles | [LIV-22](travaux/LIV-22.md) |
| [LIV-24](travaux/LIV-24.md) | Décision | 8 | Rejouer le candidat Windows reporté sur un poste vierge | [LIV-22](travaux/LIV-22.md) |
| [LIV-25](travaux/LIV-25.md) | Décision | 8 | Vérifier installation, lancement et maintenance sous Linux | [LIV-22](travaux/LIV-22.md) |

#### LIV.3 Droits de distribution

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [LIV-31](travaux/LIV-31.md) | Suite | 3 | Distinguer usage privé, partage autorisé et contenu exclu | [BIB-21](travaux/BIB-21.md) |
| [LIV-32](travaux/LIV-32.md) | Suite | 4 | Contrôler les extensions déclaratives et l’ordre de chargement | [LIV-31](travaux/LIV-31.md), [SOC-21](travaux/SOC-21.md) |
| [LIV-33](travaux/LIV-33.md) | Décision | 5 | Évaluer les conditions d’une diffusion publique | [LIV-32](travaux/LIV-32.md) |

<a id="soc"></a>
### SOC · Architecture, formats et extensions

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#soc) · [Suivi](ACTIONS_FORGE.md#soc)

#### SOC.1 Documents et commandes

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SOC-11](travaux/SOC-11.md) | Suite | 1 | Inventorier schémas, identités et versions prises en charge | — |
| [SOC-12](travaux/SOC-12.md) | Suite | 2 | Vérifier validation, aperçu, révision, inverse et audit des commandes communes | [SOC-11](travaux/SOC-11.md) |
| [SOC-13](travaux/SOC-13.md) | Suite | 3 | Isoler données persistantes, simulation et représentation graphique | [SOC-12](travaux/SOC-12.md) |
| [SOC-14](travaux/SOC-14.md) | Suite | 4 | Vérifier migrations aller et retour prévues entre modules | [SOC-13](travaux/SOC-13.md) |

#### SOC.2 Extensions et passerelles

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SOC-21](travaux/SOC-21.md) | Suite | 2 | Déclarer capacités, dépendances et limites de chaque extension | [SOC-11](travaux/SOC-11.md) |
| [SOC-22](travaux/SOC-22.md) | Suite | 3 | Isoler les importeurs historiques du fonctionnement normal | [SOC-21](travaux/SOC-21.md) |
| [SOC-23](travaux/SOC-23.md) | Suite | 4 | Rejouer les transitions et migrations de la passerelle Aurora | [SOC-22](travaux/SOC-22.md) |
| [SOC-24](travaux/SOC-24.md) | Suite | 5 | Recenser les règles et scripts historiques encore non couverts | [SOC-23](travaux/SOC-23.md) |

#### SOC.3 Dépendances et retraits

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [SOC-31](travaux/SOC-31.md) | Suite | 1 | Recenser les bibliothèques et leurs consommateurs réels | — |
| [SOC-32](travaux/SOC-32.md) | Suite | 2 | Reproduire une compilation sans les dépôts de référence | [SOC-31](travaux/SOC-31.md) |
| [SOC-33](travaux/SOC-33.md) | Décision | 5 | Regrouper les chemins redondants après comparaison des usages | [SOC-32](travaux/SOC-32.md), [SOC-14](travaux/SOC-14.md) |

<a id="qua"></a>
### QUA · Qualité, sécurité et performances

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#qua) · [Suivi](ACTIONS_FORGE.md#qua)

#### QUA.1 Campagne de vérification

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [QUA-11](travaux/QUA-11.md) | Jalon actif | 1 | Fixer le candidat, les scénarios, les seuils et le périmètre des machines | — |
| [QUA-12](travaux/QUA-12.md) | Jalon actif | 11 | Rejouer indépendamment les onze scénarios réseau et les parcours humains | [RES-36](travaux/RES-36.md), [LIV-14](travaux/LIV-14.md), [QUA-32](travaux/QUA-32.md) |
| [QUA-13](travaux/QUA-13.md) | Jalon actif | 12 | Revoir les réserves avec le propriétaire avant tout changement de jalon | [QUA-12](travaux/QUA-12.md) |
| [QUA-14](travaux/QUA-14.md) | Suite | 1 | Faire créer et reprendre une aventure par un nouvel auteur sans assistance extérieure | — |

#### QUA.2 Protection et erreurs

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [QUA-21](travaux/QUA-21.md) | Jalon actif | 2 | Vérifier les permissions, les données partagées et les entrées invalides | [QUA-11](travaux/QUA-11.md) |
| [QUA-22](travaux/QUA-22.md) | Suite | 3 | Revoir les correctifs et les risques acceptés sur la version concernée | [QUA-21](travaux/QUA-21.md) |
| [QUA-23](travaux/QUA-23.md) | Suite | 4 | Séparer les preuves privées des extraits destinés au site | [QUA-22](travaux/QUA-22.md) |
| [QUA-24](travaux/QUA-24.md) | Suite | 5 | Relier un signalement de joueur à un essai reproductible | [QUA-23](travaux/QUA-23.md) |

#### QUA.3 Mesures et reproductibilité

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [QUA-31](travaux/QUA-31.md) | Jalon actif | 2 | Prévoir l’espace des essais, les données communes et la conservation des résultats | [QUA-11](travaux/QUA-11.md) |
| [QUA-32](travaux/QUA-32.md) | Jalon actif | 9 | Comparer mesures avant et après correction sur le même trajet | [QUA-31](travaux/QUA-31.md), [RES-33](travaux/RES-33.md) |
| [QUA-33](travaux/QUA-33.md) | Suite | 10 | Vérifier la restauration d’un kit et de ses données de référence | [QUA-32](travaux/QUA-32.md) |
| [QUA-34](travaux/QUA-34.md) | Décision | 11 | Supprimer un contrôle redondant après comparaison des défauts détectés | [QUA-33](travaux/QUA-33.md) |

<a id="ref"></a>
### REF · Jeux de référence et indépendance

[Retour aux domaines](#domaines) · [Vision stratégique](STRATEGIE_FORGE.md#ref) · [Suivi](ACTIONS_FORGE.md#ref)

#### REF.1 Inventaire des capacités

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [REF-11](travaux/REF-11.md) | Décision | 1 | Recenser les parcours, outils, contenus et adaptateurs de Tidewater | — |
| [REF-12](travaux/REF-12.md) | Décision | 2 | Distinguer réglage propre au jeu et comportement réutilisable | [REF-11](travaux/REF-11.md) |
| [REF-13](travaux/REF-13.md) | Décision | 3 | Raccorder les capacités communes au moteur sans dépendance au jeu témoin | [REF-12](travaux/REF-12.md) |
| [REF-14](travaux/REF-14.md) | Décision | 4 | Exposer chaque réglage dans les outils génériques du Studio | [REF-13](travaux/REF-13.md) |

#### REF.2 Reproduction de Tidewater

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [REF-21](travaux/REF-21.md) | Décision | 5 | Reconstituer zones, personnages, règles et quêtes depuis le Studio | [REF-14](travaux/REF-14.md) |
| [REF-22](travaux/REF-22.md) | Décision | 6 | Comparer le jeu modifié et exporté au parcours de référence | [REF-21](travaux/REF-21.md) |
| [REF-23](travaux/REF-23.md) | Décision | 7 | Vérifier une seconde retouche après installation et reprise | [REF-22](travaux/REF-22.md) |

#### REF.3 Second jeu indépendant

| Fiche | Portée | Rang | Mission | Après |
| --- | --- | ---: | --- | --- |
| [REF-31](travaux/REF-31.md) | Décision | 5 | Composer un autre univers avec règles, ressources et identité propres | [REF-14](travaux/REF-14.md) |
| [REF-32](travaux/REF-32.md) | Décision | 8 | Installer séparément les deux jeux sur un poste sans sources ni projets témoins | [REF-31](travaux/REF-31.md), [REF-23](travaux/REF-23.md) |
| [REF-33](travaux/REF-33.md) | Décision | 9 | Établir le bilan par capacité et retirer les anciens accès approuvés | [REF-32](travaux/REF-32.md) |

<a id="arbitrages"></a>
## Décisions du 26 décembre 2026

Voir la [portée des accords et reports](ACTIONS_FORGE.md#arbitrages-32). Chaque fiche garde son propre verdict. Un accord pour étudier un retrait ne vaut pas accord pour supprimer.

| Arbitrage | Fiches à examiner |
| --- | --- |
| Remplacements, simplification et préservation des usages | [STU-35](travaux/STU-35.md), [BIB-34](travaux/BIB-34.md), [IA-34](travaux/IA-34.md), [RPG-14](travaux/RPG-14.md), [MOT-34](travaux/MOT-34.md), [ART-34](travaux/ART-34.md), [SAV-34](travaux/SAV-34.md), [SOC-33](travaux/SOC-33.md), [QUA-34](travaux/QUA-34.md) |
| Essai de pause tactique | [RPG-25](travaux/RPG-25.md) |
| Village vivant et limites de l’autonomie narrative | [REC-31](travaux/REC-31.md), [REC-32](travaux/REC-32.md), [REC-33](travaux/REC-33.md), [REC-34](travaux/REC-34.md), [REC-35](travaux/REC-35.md), [REC-36](travaux/REC-36.md), [REC-37](travaux/REC-37.md) |
| Reformulation facultative en partie privée | [RES-37](travaux/RES-37.md) |
| Reports Windows et Linux, diffusion publique distincte | [LIV-24](travaux/LIV-24.md), [LIV-25](travaux/LIV-25.md), [LIV-33](travaux/LIV-33.md) |
| Ouverture de la Gate 9, reproduction et second univers | [REF-11](travaux/REF-11.md), [REF-12](travaux/REF-12.md), [REF-13](travaux/REF-13.md), [REF-14](travaux/REF-14.md), [REF-21](travaux/REF-21.md), [REF-22](travaux/REF-22.md), [REF-23](travaux/REF-23.md), [REF-31](travaux/REF-31.md), [REF-32](travaux/REF-32.md), [REF-33](travaux/REF-33.md), [IA-38](travaux/IA-38.md) |

<a id="partages"></a>
## Fichiers à partager à tour de rôle

Les réservations concernent les corrections éventuelles dans le périmètre d’écriture proposé. Elles incluent les tests partagés. Une lecture ou un essai isolé peut continuer sur la version identifiée. Reprendre le manifeste après tout changement de source et requalifier les consommateurs affectés. Les fiches d’arbitrage ne réservent aucun fichier avant décision.

| Fichier | Missions concernées |
| --- | --- |
| `apps/forge_launcher/canonical-ui/app.js` | [UX-24](travaux/UX-24.md), [LIV-14](travaux/LIV-14.md) |
| `apps/forge_launcher/scripts/test-desktop.mjs` | [UX-24](travaux/UX-24.md), [LIV-14](travaux/LIV-14.md) |
| `apps/forge_launcher/src/cooperative.rs` | [SAV-32](travaux/SAV-32.md), [RES-21](travaux/RES-21.md), [RES-24](travaux/RES-24.md) |
| `apps/forge_launcher/src/maintenance.rs` | [LIV-21](travaux/LIV-21.md), [LIV-22](travaux/LIV-22.md), [LIV-23](travaux/LIV-23.md) |
| `apps/forge_runtime/src/module_game/cooperative/campaign.rs` | [SAV-12](travaux/SAV-12.md), [SAV-21](travaux/SAV-21.md), [SAV-22](travaux/SAV-22.md), [SAV-23](travaux/SAV-23.md) |
| `apps/forge_runtime/src/module_game/cooperative/client.rs` | [SIM-34](travaux/SIM-34.md), [SAV-31](travaux/SAV-31.md) |
| `apps/forge_runtime/src/module_game/cooperative/client/avatars.rs` | [ART-21](travaux/ART-21.md), [ART-23](travaux/ART-23.md) |
| `apps/forge_runtime/src/module_game/cooperative/client/story.rs` | [UX-32](travaux/UX-32.md), [REC-14](travaux/REC-14.md) |
| `apps/forge_runtime/src/module_game/cooperative/zone.rs` | [RPG-23](travaux/RPG-23.md), [SIM-31](travaux/SIM-31.md), [SIM-33](travaux/SIM-33.md) |
| `apps/forge_studio/src/assistant_provider_native.rs` | [IA-11](travaux/IA-11.md), [IA-15](travaux/IA-15.md) |
| `apps/forge_studio/src/assistant_ui.rs` | [IA-21](travaux/IA-21.md), [IA-32](travaux/IA-32.md) |
| `apps/forge_studio/src/audit_labels.rs` | [UX-11](travaux/UX-11.md), [UX-31](travaux/UX-31.md) |
| `apps/forge_studio/src/authoring_feedback.rs` | [STU-33](travaux/STU-33.md), [UX-22](travaux/UX-22.md), [UX-34](travaux/UX-34.md) |
| `apps/forge_studio/tests/assistant_provider_native.rs` | [IA-11](travaux/IA-11.md), [IA-15](travaux/IA-15.md) |
| `apps/forge_studio/tests/atelier_selection.rs` | [STU-13](travaux/STU-13.md), [UX-21](travaux/UX-21.md) |
| `apps/forge_studio/tests/game_export_form.rs` | [STU-34](travaux/STU-34.md), [LIV-11](travaux/LIV-11.md) |
| `apps/forge_studio/tests/ux_editor_fixture.rs` | [UX-11](travaux/UX-11.md), [UX-22](travaux/UX-22.md), [UX-31](travaux/UX-31.md) |
| `crates/forge_aurora_runtime/tests/repeated_transitions.rs` | [SOC-23](travaux/SOC-23.md), [SOC-24](travaux/SOC-24.md) |
| `crates/forge_engine/tests/gameplay_danger_motion.rs` | [ART-21](travaux/ART-21.md), [ART-23](travaux/ART-23.md) |
| `crates/forge_engine/tests/gameplay_navigation.rs` | [SIM-12](travaux/SIM-12.md), [SIM-23](travaux/SIM-23.md) |
| `crates/forge_engine/tests/gameplay_physics.rs` | [MON-22](travaux/MON-22.md), [SIM-11](travaux/SIM-11.md) |
| `crates/forge_gameplay/src/ability_runtime.rs` | [RPG-12](travaux/RPG-12.md), [RPG-13](travaux/RPG-13.md) |
| `crates/forge_gameplay/src/cinematic_runtime.rs` | [REC-21](travaux/REC-21.md), [ART-22](travaux/ART-22.md) |
| `crates/forge_gameplay/tests/action_contract.rs` | [UX-33](travaux/UX-33.md), [RPG-12](travaux/RPG-12.md), [RPG-13](travaux/RPG-13.md) |
| `crates/forge_gameplay/tests/factions_contract.rs` | [RPG-22](travaux/RPG-22.md), [REC-23](travaux/REC-23.md), [SIM-22](travaux/SIM-22.md) |
| `crates/forge_gameplay/tests/narrative_contract.rs` | [REC-11](travaux/REC-11.md), [REC-12](travaux/REC-12.md), [REC-13](travaux/REC-13.md) |
| `crates/forge_gameplay/tests/presentation.rs` | [UX-32](travaux/UX-32.md), [REC-21](travaux/REC-21.md), [ART-22](travaux/ART-22.md), [ART-33](travaux/ART-33.md) |
| `crates/forge_project/src/workspace/export.rs` | [MON-24](travaux/MON-24.md), [LIV-12](travaux/LIV-12.md) |
| `crates/forge_project/src/zone_authoring/regeneration.rs` | [MON-31](travaux/MON-31.md), [MON-32](travaux/MON-32.md), [MON-33](travaux/MON-33.md) |
| `crates/forge_project/tests/assistant_content.rs` | [IA-25](travaux/IA-25.md), [IA-37](travaux/IA-37.md) |
| `crates/forge_project/tests/assistant_planning.rs` | [IA-12](travaux/IA-12.md), [IA-22](travaux/IA-22.md) |
| `crates/forge_project/tests/game_save_host.rs` | [STU-32](travaux/STU-32.md), [SAV-11](travaux/SAV-11.md) |
| `crates/forge_project/tests/workspace_objects.rs` | [STU-21](travaux/STU-21.md), [STU-23](travaux/STU-23.md) |
| `crates/forge_project/tests/workspace_recovery.rs` | [STU-12](travaux/STU-12.md), [STU-31](travaux/STU-31.md), [UX-34](travaux/UX-34.md) |
| `crates/forge_project/tests/zone_regeneration.rs` | [MON-31](travaux/MON-31.md), [MON-32](travaux/MON-32.md) |
| `tools/forge_delivery/src/orpmod.rs` | [LIV-32](travaux/LIV-32.md), [SOC-21](travaux/SOC-21.md) |
| `tools/forge_delivery/tests/orpmod.rs` | [LIV-32](travaux/LIV-32.md), [SOC-21](travaux/SOC-21.md) |

<a id="revue"></a>
## Points de vigilance avant délégation

- **Échanges et portes.** Un transfert d’inventaire entre zones ne démontre pas un échange entre joueurs. Une traversée de zone ne démontre pas le verrouillage d’une porte. Voir [RPG-32](travaux/RPG-32.md) et [SIM-33](travaux/SIM-33.md).
- **Compatibilité.** La lecture des variantes mono-zone et multizone ne garantit pas la migration d’une archive réelle. Le retour du paquet n’établit pas le retour de la campagne. Voir [SAV-23](travaux/SAV-23.md) et [SAV-33](travaux/SAV-33.md).
- **Distribution.** La mise à jour par archive locale ne suffit pas à vérifier un téléchargement reprenable. Voir [LIV-21](travaux/LIV-21.md).
- **Mesures.** Séparer capacité de huit places, qualification à quatre, essais sur une machine et trajet réel. Les recettes graphiques ignorées par défaut exigent leurs propres prérequis et leurs propres preuves.
- **Maintenance documentaire.** Après modification d’une ligne active, rapprocher identifiant, titre, résultat, dépendances et consommateurs dans les fiches concernées. Recalculer les rangs, contrôler les liens, le périmètre d’écriture et les tests nommés avant nouvelle délégation. Garder les détails techniques et les comptes rendus hors du site public.
- **Publication des assets.** BIB-31 et BIB-32 décrivent deux responsabilités de la même opération. Le résultat intermédiaire de publication permet la vérification de l’index. Aucun lot ne peut être soldé avant le contrôle du catalogue entier.
- **Portée du contrôle documentaire.** Les commandes servent à préparer le travail. Consigner séparément les résultats réels, la sélection des tests, les cas ignorés et la validation humaine. Les fiches techniques ne sont pas destinées à être publiées sur le site.
