# Niveau 3 · Plan d’action d’OpenRPG Forge

12 décembre 2026 · [Vision](VISION_FORGE.md) · [Stratégie](STRATEGIE_FORGE.md) · [Feuille de route](MIGRATION_ROADMAP.md) · [Contexte](../../PROJECT_CONTEXT.md)

[STU](#stu) · [UX](#ux) · [MON](#mon) · [BIB](#bib) · [IA](#ia) · [RPG](#rpg) · [REC](#rec) · [MOT](#mot) · [ART](#art) · [SIM](#sim) · [SAV](#sav) · [RES](#res) · [LIV](#liv) · [SOC](#soc) · [QUA](#qua) · [REF](#ref)

## Répartition des responsabilités

Les annexes couvrent **202 actions** réparties entre les **48 de la Gate 8** et les **154 de la seconde liste** (122 « Suite » et 32 « Décision »). Les 34 maquettes de Tidewater restent hors de ces deux décomptes.

Chaque action conserve ici son identifiant, ses dépendances et son verdict. Les annexes précisent, ligne par ligne, les fonctions à réutiliser ou à compléter et le contrôle à effectuer. Partir de la preuve existante avant de programmer un ajout.

| Périmètre | Détail par action |
|---|---|
| STU, UX, MON, BIB, IA | [Studio, monde, bibliothèque et assistance](RESPONSABILITES_STUDIO.md) |
| RPG, REC, MOT, ART, SIM | [Règles, récit, rendu, direction artistique et simulation](RESPONSABILITES_JEU.md) |
| SAV, RES, LIV, SOC, QUA, REF | [Sauvegardes, réseau, livraison, architecture, qualification et références](RESPONSABILITES_LIVRAISON.md) |
| [Gate 8 bis](MIGRATION_ROADMAP.md#gate-8-bis) | [34 interfaces de Tidewater](RESPONSABILITES_TIDEWATER.md) et [fiches détaillées](#interfaces-tidewater) |

Le **moteur commun** exécute les règles et garantit les transactions. L’**éditeur Forge** permet de configurer, vérifier, corriger et exporter le jeu. Le **module** apporte les paramètres, contenus et ressources propres au jeu. Une opération de maintenance ou de qualification peut ne demander aucun changement au module. Les préférences personnelles et l’état d’une partie restent distincts des données d’auteur.

**Gate 8 close sur dérogation de Fred le 29 décembre 2026.** Sur 48 actions, 44 sont vérifiées et quatre sont reportées. Fred testera la coopération avec ses amis quand le jeu sera prêt. La qualification Internet reste à établir. [Réserves et reprise](../evidence/gate8/GATE8_PROGRESS_20261118.md). « Jalon actif » reste le libellé historique des 48 lignes. La [Gate 8 bis](RESPONSABILITES_TIDEWATER.md#cloture-g8b) est close avec réserves et la [Gate 9](GATE9_TIDEWATER_PREPARATION.md#demarrage-g9) est ouverte depuis le 30 décembre 2026. Son exécution est en pause à la demande de Fred.

## Ordre initial de travail pour la reprise des essais

**Commencer par QUA-11, UX-24 et RES-11.** Fixer la version et les seuils, revoir les commandes de l’hôte et établir le trajet solo. Après vérification du serveur sans rendu, RES-12 donne la base commune aux essais de mouvement, d’admission, de combat et d’inventaire. Préparer en parallèle les deux postes et leurs accès Internet. Viser ensuite RES-35 puis RES-36 et la revue indépendante QUA-12. Une modification du candidat impose de rejouer les contrôles affectés avant QUA-13.

Le niveau 3 distingue les **travaux à solder** des fonctionnalités déjà observées. « Ouvert » indique qu’il reste à établir le résultat de la ligne sur son périmètre. Commencer par examiner les preuves datées du [niveau 2](STRATEGIE_FORGE.md#reprise). Réutiliser celles dont les entrées restent valides, réaliser uniquement l’écart, puis vérifier. Aucun verdict historique n’est annulé. La rédaction du plan ne déclenche ni développement, ni retrait, ni ouverture de gate.

- **Jalon actif** regroupe les obligations de coopération privée du jeu exporté. Les contrôles transversaux s’appliquent aux parcours affectés.
- **Suite** couvre les autres travaux du produit et les contrôles de continuité. Après arbitrage, privilégier la boucle manuelle du gué, son export, sa reprise, puis la comparaison assistée. Pour la bibliothèque, avancer famille par famille en suivant les qualifications. Aucun ajout massif implicite.
- **Décision** identifie les fiches soumises à l’[arbitrage du 26 décembre](#arbitrages-32). Les décisions datées ci-dessous remplacent les mentions d’attente des fiches initiales.

La colonne « Après » désigne les résultats nécessaires. Un tiret indique un point d’entrée. Chaque domaine porte le résultat de ses lignes. Le premier chiffre après le tiret correspond au thème du niveau 2. Garder les références stables, même après clôture. Les dépendances portent sur les résultats vérifiés et non sur la réécriture de fonctions existantes.

<a id="arbitrages-32"></a>
## Arbitrages du 26 décembre 2026

La [décision du 28 décembre](#cloture-154) actualise le périmètre des dix dossiers REF, de SAV-34 et des trois reports de livraison. Le tableau ci-dessous conserve l’arbitrage initial.

Le propriétaire valide les recommandations des 32 fiches. Aucun arbitrage ne vaut qualification.

| Portée | Actions | Limites |
| --- | --- | --- |
| Comportements des PNJ | REC-31 à REC-37 | Garantir le fonctionnement sans service IA. |
| Mise en œuvre | IA-34, IA-38, RPG-14 | Préserver les données existantes et les parcours manuels. |
| Études | RPG-25, RES-37 | Comparer les options sans activer la pause ni un service distant. |
| Remplacements conditionnels | STU-35, BIB-34, MOT-34, ART-34, SOC-33, QUA-34 | Vérifier les usages, l’absence de régression et la restauration avant retrait. |
| Préparation technique uniquement | REF-11 à REF-14, REF-21 à REF-23, REF-31 à REF-33 | Préparation autorisée le 26 décembre. Gate 9 ouverte le 30 décembre, hors du registre des 154. Développement en pause. |
| Reports | SAV-34, LIV-24, LIV-25, LIV-33 | Garder les lecteurs historiques et différer les trois actions de livraison. |

## Qui vérifie quoi

Décision du 26 décembre 2026. La qualification visuelle couvre 1920 × 1080, 2560 × 1440 et 3840 × 2160. Les résultats datés conservent leurs dimensions d’origine.

Pour tout changement de jeu, vérifier la règle dans le moteur commun, la modification manuelle dans le Studio, l’annulation et le rétablissement, la sauvegarde, la réouverture et le comportement dans le jeu installé. Identifier la dernière étape réellement démontrée. Pour une interface, vérifier clavier, erreur et retour au travail aux trois tailles de la [matrice UX](../tooling/UX_UI_SYSTEM.md). Pour une suppression, obtenir l’accord, recenser les usages et conserver une restauration testée.

La coordination fige les interfaces partagées avant les travaux parallèles. Une seule fiche de niveau 4 par périmètre d’écriture indépendant, rattachée à une action, avec contexte minimal, entrées, fichiers autorisés, résultats attendus, tests positifs et négatifs, retour arrière et compte rendu. L’agent vérifie son travail. Un autre vérificateur rejoue le cas décisif avant intégration. À défaut, l’action reste ouverte. Les [202 fiches du niveau 4](TRAVAUX_FORGE.md) couvrent chaque action. Les 32 fiches de décision précisent l’arbitrage initial.

Tenir le suivi dans la dernière colonne. Pour les décisions du [28 décembre](#cloture-154), « Vérifié » porte sur l’arbitrage consigné. La colonne de résultat décrit la cible technique distincte. Utiliser Ouvert, En cours, Bloqué, En revue, Vérifié ou Reporté. Pour toute évolution, consigner sous le tableau la date, la raison, la révision, la plateforme, la preuve et le vérificateur. Un échec rouvre la ligne et déclenche la revue de ses dépendants. Les preuves privées restent hors du site. Une décision modifiant la cible remonte aux niveaux 1 et 2.

## Correspondance des engagements

Les [références historiques](STRATEGIE_FORGE.md#reprise) gardent leurs propres verdicts. Les lignes ci-dessous indiquent les contrôles à reprendre en cas de changement. Ne pas rouvrir en bloc les validations locales.

| Origine | Actions de suivi | Limite ou contrôle |
| --- | --- | --- |
| D, C et 0 | SOC-11 SOC-32 MOT-13 | Respecter les décisions datées, isoler Cadle et ses ressources exclues, distinguer natif et WebGPU. |
| 1 | MOT-21 MOT-31 MOT-32 MOT-33 ART-12 | Conserver les dérogations et comparer sur même scène, machine et profil. |
| 2 et 3 | STU-32 MON-34 SIM-12 RPG-21 REC-13 SAV-11 | Conserver la décision propriétaire et les réserves de l’édition directe. Rejouer le gué et sa reprise. |
| 4 et 5 | BIB-21 BIB-32 LIV-12 SOC-14 RPG-34 REC-23 | Réinstaller le module, vérifier les dépendances, règles et conséquences entre versions. |
| 6 | IA-14 IA-25 IA-32 IA-33 IA-35 | Distinguer simulation, fournisseur réel et bénéfice utilisateur. |
| 7 · R7-01 à R7-03 | MOT-22 MOT-23 SAV-24 | Chargement, détails et retour entre zones. |
| 7 · R7-04 à R7-06 | LIV-12 MOT-31 LIV-13 | Paquet autonome, profils et lanceur propre au jeu. Hub retiré. |
| 7 · R7-07 à R7-10 | SOC-32 LIV-31 LIV-22 LIV-24 LIV-25 | Conserver les preuves du 060. Rejeu du 063 sur Windows propre et Linux reportés. |
| 9 · R9-01 à R9-03 | REF-11 REF-12 REF-13 REF-14 | Inventaire, mécanisme commun puis édition commune. Gate non ouverte. |
| 9 · R9-04 à R9-06 | REF-21 REF-22 REF-23 REF-31 REF-32 REF-33 | Reproduction, autre jeu puis preuves par capacité, sans retirer les notices. |
| Bonus | REC-31 REC-32 REC-33 REC-34 REC-35 REC-36 REC-37 RES-37 | Travaux autorisés selon les limites du 26 décembre. |
| Passerelle Aurora | SOC-23 SOC-24 | M5 partiel. Comparer M4 et M5 sur copie, sans extrapoler à une aventure complète. |
| [Refonte proposée](../design/PLAN_REFONTE_STUDIO_20261212.md) | STU-11 STU-14 STU-23 STU-35 UX-23 | Transférer chaque famille séparément après équivalence, avec repli. |
| [Bibliothèque](../ASSET_STORAGE_POLICY.md) | BIB-11 BIB-16 BIB-31 BIB-32 BIB-33 | Au 12 décembre, 16 498 tâches sur 26 632 et 2 152 objets complets en maillages sur 4 639. Une tâche ne prouve aucun placement. |
| Sécurité | QUA-21 QUA-22 QUA-23 | H1 et H2 acceptés le 2 décembre, sans les décrire comme corrigés. Respecter les exclusions de l’audit. |
| [Pilote IA](../../Preuves-et-analyses/rapports/STRATEGIE_CREATION_RPG_IA_20261212.md) | QUA-14 IA-33 IA-36 IA-37 IA-38 | Préparer avant intégration deux parcours comparables et alterner leur ordre. Six auteurs et 30 % de gain médian actif restent des hypothèses sous réserve de qualité et de temps total préservés. |

<a id="gate-8-ouverte--matrice-de-reprise"></a>
## Gate 8 close sur dérogation · matrice de reprise

Croiser le [protocole des lots 0 à 10](GATE8_IMPLEMENTATION_PLAN.md), les [situations P11](preparation-parallele-20260926/GATES6_8_CONTRATS_ET_PREUVES.md) et les [reçus par lot](../evidence/gate8/GATE8_PROGRESS_20261118.md). Les numéros de lots du protocole et des reçus sont distincts. Chaque ligne reste à vérifier sur le candidat final. Inscrire ensuite la preuve par scénario, version et plateforme au suivi réseau.

| Cas | Lots du plan | Actions | Point de départ et contrôle à solder |
| --- | --- | --- | --- |
| N01 | 0–3 | RES-11 SIM-31 RES-12 RES-13 | Lots 39, 56, 80 et 81. Distinguer plusieurs fenêtres, deux PC en réseau local et clients distants. Rejouer présence, contact et visibilité de son propre personnage. |
| N02 | 7–8 | LIV-13 RES-32 | Lots 57–58, 66–67 et 75–76. Mesurer entrée, jeu et retour sur deux accès indépendants, étalonner les horloges avant et après. Préciser les routes IPv4, IPv6 ou relais réellement supportées. |
| N03 | 3–4, 8 | RES-31 SIM-34 RES-14 | Lots 19, 21, 37, 77–78. Revoir la projection distante à quatre, ancien p95 de 157,85 ms face à 150 ms proposés. Inclure débit montant contraint et corrections visibles. |
| N04 | 5 | RPG-31 RPG-32 | Lots 8, 11 et 21. Rejouer un succès et un refus sur le même objet puis contrôler les quantités. |
| N05 | 3–4 | SIM-32 RPG-23 RPG-24 | Lots 8–11. Comparer valeurs recalculées, refus, coûts et effets sur les deux vues. |
| N06 | 4–6 | SAV-21 RPG-33 REC-14 | Lots 10, 51 et 68. Répéter une intention interrompue au même identifiant après reconnexion. |
| N07 | 2, 6 | RES-22 SAV-31 | Lot 19. Réintroduire une copie ancienne sous perturbation, vérifier la reprise depuis le serveur. |
| N08 | 6 | SAV-24 SIM-33 | Lot 51. Interrompre le transfert pendant que le groupe est dispersé puis comparer les deux zones. |
| N09 | 2, 8 | RES-21 RES-23 LIV-14 | Lots 11, 56 et 81. Vérifier incompatibilités, erreur visible, identité du serveur et charge bornée. |
| N10 | 6–7 | SAV-13 SAV-22 SAV-32 SAV-33 | Lots 29, 45 et 51. Reprendre après arrêt explicite puis panne pendant écriture. |
| N11 | 2, 8 | RES-23 RES-26 QUA-21 | Lots 61–62 et 81. Vérifier droits, quotas, révocation, expiration et renouvellement. |
| Hôte | 7 | RES-24 RES-25 RES-33 UX-24 | Comparer les modes hôte joueur et dédié, fenêtre ouverte et fermée, avec relevés système indépendants. |
| Assistance | 9 | RES-34 | Lot 79. Une requête en cours, quatre en attente, une par joueur, limite de 750 ms. Tester annulation, contexte périmé, réponse incohérente et jeu sans fournisseur. |
| Décision | 10 | RES-35 RES-36 QUA-12 QUA-13 | Inclure endurance, refus, revues humaines et kit installé. Conserver les reports par plateforme. |

Pour QUA-11, figer avant les essais les **propositions** du protocole. Simulation à 30 ou 60 Hz, envois à 15, 20 ou 30 Hz. Comparer les trois profils à 5, 60 et 120 ms avec les pertes et variations prescrites. Deux minutes de chauffe puis cinq passages de dix minutes alternés et deux heures d’endurance. Distinguer joueurs réels et simulés à deux, quatre et huit. Huit reste un essai de capacité.

À quatre en nominal, viser p95 local de 33 ms à 60 images/s, confirmation au plus égale au RTT p95 plus deux périodes et 15 ms, mouvement distant à 150 ms et correction à 0,25 m. Viser p99 du pas à 75 % de la période, moins de 0,1 % d’échéances manquées, surcoût d’administration de 5 % maximum et moyennes de 256/64 kbit/s par client en réception/envoi. Relever p50, p95, p99, maxima, dispersion, effectifs et valeurs individuelles rares. Toute perte ou duplication d’effet durable confirmé bloque la validation.

<a id="stu"></a>
## STU · Studio et projets

[Stratégie et indicateurs](STRATEGIE_FORGE.md#stu)

### STU.1 Entrée dans le projet

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| STU-11 | Suite | — | Cartographier les accès actuels par profil et par commande | Chaque outil possède une destination, un raccourci et une solution de retour. | Vérifié |
| STU-12 | Suite | STU-11 | Réunir création, ouverture, projets récents et récupération | Un projet déplacé se rattache sans écraser un brouillon plus récent. | Vérifié |
| STU-13 | Suite | STU-12 | Synchroniser recherche, arbre, vue 3D et inspecteur | Sélectionner Mara depuis chaque vue cadre la même occurrence, y compris après filtrage. | Vérifié |
| STU-14 | Suite | STU-13 | Ouvrir les documents liés avec leur contexte | Le trajet personnage, dialogue, quête, porte puis retour conserve vue et modifications. | Vérifié |

### STU.2 Modèles et exceptions

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| STU-21 | Suite | STU-13 | Afficher la source des valeurs héritées et locales | Deux occurrences du même modèle indiquent laquelle déroge à la valeur commune. | Vérifié |
| STU-22 | Suite | STU-21 | Prévisualiser les effets d’une édition groupée | Le nombre de cibles et les exceptions protégées correspondent aux changements constatés. | Vérifié |
| STU-23 | Suite | STU-22 | Permettre de détacher une occurrence ou rétablir son héritage | Annuler puis rétablir et rouvrir restitue les références et les valeurs attendues. | Vérifié |
| STU-24 | Suite | STU-23 | Signaler les usages avant suppression ou remplacement | L’auteur retrouve chaque lien à réparer et peut renoncer sans perte. | Vérifié |

### STU.3 Essai et retour à l’atelier

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| STU-31 | Suite | STU-14 | Restaurer les documents et l’historique après interruption | Une fermeture imprévue conserve la dernière révision valide et distingue le brouillon. | Vérifié |
| STU-32 | Suite | STU-31 | Lancer le jeu séparément depuis une sélection | Le retour replace la caméra et le curseur sans inscrire la partie dans le projet. | Vérifié |
| STU-33 | Suite | STU-32 | Relier une erreur de jeu à la propriété à corriger | Depuis un dialogue bloqué, l’auteur corrige la condition puis réussit le même trajet. | Vérifié |
| STU-34 | Suite | STU-33 LIV-12 | Réunir les réglages et les deux parcours d’export | L’auteur réimporte le module et installe séparément le jeu sans modifier les sources. | Vérifié |
| STU-35 | Décision | STU-34 STU-24 UX-23 | Retirer les anciens accès après comparaison par profil | Chaque commande et raccourci reste accessible sur projet neuf et existant avec retour possible. | Vérifié |

<a id="ux"></a>
## UX · Ergonomie et accessibilité

[Stratégie et indicateurs](STRATEGIE_FORGE.md#ux)

### UX.1 Repères communs

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| UX-11 | Suite | — | Établir le lexique des commandes, unités et états | Une même distance, durée ou erreur garde son sens dans les quatre parcours. | Vérifié |
| UX-12 | Suite | UX-11 | Distinguer action principale, annulation et opération destructive | L’auteur identifie la cible et peut revenir avant toute perte de données. | Vérifié |
| UX-13 | Suite | UX-12 | Différencier chargement, projet vide, accès refusé et indisponibilité | Chaque état permet une suite réalisable sans effacer la saisie. | Vérifié |

### UX.2 Navigation et lisibilité

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| UX-21 | Suite | UX-12 | Revoir ordre de tabulation, raccourcis et retour du focus | Une création puis une reprise aboutissent sans souris ni piège dans une fenêtre. | Vérifié |
| UX-22 | Suite | UX-21 | Doubler les indices de couleur par texte, forme ou symbole | Succès, refus et sélection restent distincts en niveaux de gris. | Vérifié |
| UX-23 | Suite | UX-22 | Tester panneaux denses et textes agrandis de 1080p à 4K | Sur les trois tailles, aucun bouton essentiel ne disparaît et le focus reste visible. | Vérifié |
| UX-24 | Jalon actif | — | Vérifier les commandes de l’hôte et le retour au lanceur | Un invité comprend comment revenir après un refus et l’hôte retrouve la session au clavier. | Vérifié |

### UX.3 Confort et compréhension

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| UX-31 | Suite | UX-11 | Externaliser les textes avec pluriels, variables et langue de secours | Des traductions longues et une clé manquante laissent les actions compréhensibles. | Vérifié |
| UX-32 | Suite | UX-31 | Régler sous-titres, taille des textes et identification du locuteur | Deux voix restent attribuables sans audio après relance du jeu. | Vérifié |
| UX-33 | Suite | UX-12 | Enregistrer commandes remappées, sensibilité et réduction des mouvements | Un conflit de touches est signalé et le profil initial peut être restauré. | Vérifié |
| UX-34 | Suite | UX-13 | Proposer un remède avant les détails techniques | Une sauvegarde refusée reste visible et peut être renouvelée après correction. | Vérifié |

<a id="mon"></a>
## MON · Terrains, bâtiments et zones

[Stratégie et indicateurs](STRATEGIE_FORGE.md#mon)

### MON.1 Du croquis au terrain

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| MON-11 | Suite | — | Transformer un croquis en relief à l’échelle du projet | La distance entre deux repères correspond à la mesure dans le jeu. | Vérifié |
| MON-12 | Suite | MON-11 | Régler les brosses de hauteur, lissage et matériaux | Un trait traversant deux secteurs reste continu et son annulation restaure les deux. | Vérifié |
| MON-13 | Suite | MON-12 | Tracer cours d’eau, routes et rives avec des courbes éditables | Le gué reste accessible après déplacement d’un point de contrôle. | Vérifié |
| MON-14 | Suite | MON-13 | Peindre biomes, densités et zones interdites | La végétation évite le sentier et les abords réservés du bâtiment. | Vérifié |

### MON.2 Du dehors au dedans

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| MON-21 | Suite | MON-11 | Assembler murs, ouvertures et étages avec repères d’accrochage | Les modules s’alignent après rotation sans trou ni chevauchement. | Vérifié |
| MON-22 | Suite | MON-21 SIM-11 | Vérifier gabarits de passage, escaliers et hauteur libre | Un personnage adapté traverse le moulin et un passage trop étroit est signalé. | Vérifié |
| MON-23 | Suite | MON-22 | Relier entrées et points d’arrivée dans les deux sens | Sortir et revenir conserve orientation et étage sans apparition dans un obstacle. | Vérifié |
| MON-24 | Suite | MON-23 | Détecter les zones inaccessibles avant export | Retirer un point d’arrivée désigne la liaison à réparer dans le Studio. | Vérifié |

### MON.3 Régénération locale

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| MON-31 | Suite | MON-14 | Enregistrer graine, version de recette et identités des placements | Deux reconstructions identiques conservent les mêmes références de quête. | Vérifié |
| MON-32 | Suite | MON-31 | Protéger les retouches par masques et verrous | Déplacer la rive préserve le personnage et le chemin verrouillés. | Vérifié |
| MON-33 | Suite | MON-32 | Recalculer les seuls secteurs affectés et leurs bordures | Les secteurs intacts restent identiques et la jonction ne crée pas de marche. | Vérifié |
| MON-34 | Suite | MON-33 MON-23 | Rejouer la traversée après annulation, réouverture et export | Le gué et le moulin restent franchissables avec la disposition restaurée. | Vérifié |

<a id="bib"></a>
## BIB · Création des assets et bibliothèque

[Stratégie et indicateurs](STRATEGIE_FORGE.md#bib)

### BIB.1 Recréation des modèles

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| BIB-11 | Suite | — | Rapprocher les 26 632 tâches des objets, variantes et niveaux de détail | Chaque correspondance historique, doublon et version manquante est identifiable sans double compte. | Vérifié |
| BIB-12 | Suite | BIB-11 | Constituer des lots par famille et isoler les sources incomplètes | Les objets bloqués indiquent la pièce manquante et une reprise ignore le travail vérifié. | Vérifié |
| BIB-13 | Suite | BIB-12 | Recréer géométrie, échelle, axes, pivots et assemblages | La pose au sol et les pièces mobiles correspondent aux dimensions attendues. | Vérifié |
| BIB-14 | Suite | BIB-13 | Comparer textures, matériaux, transparence et détails selon la distance | Une vue rapprochée et un trajet lointain révèlent les variantes manquantes. | Vérifié |
| BIB-15 | Suite | BIB-14 SIM-11 | Contrôler les collisions et usages de chaque famille dans l’éditeur existant | Poser, rouvrir et jouer dans l’export confirme les contacts sans altérer la scène initiale. | Vérifié |
| BIB-16 | Suite | BIB-15 | Réessayer les familles en échec avant de poursuivre le lot suivant | Le registre isole collision, rendu, placement ou dépendance en cause et rapporte les objets réellement jouables. | Vérifié |

### BIB.2 Recherche et révisions

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| BIB-21 | Suite | BIB-11 | Associer provenance, licence, empreinte et dépendances à chaque version | Un droit inconnu bloque la diffusion et la source reste identifiable. | Vérifié |
| BIB-22 | Suite | BIB-21 | Décrire dimensions, fonction et conditions de placement | Une recherche par usage distingue une arche franchissable d’un décor plein. | Vérifié |
| BIB-23 | Suite | BIB-22 | Vérifier la recherche sémantique sur un jeu de requêtes métier | Les résultats indiquent les variantes pertinentes et expliquent une absence de résultat. | Vérifié |
| BIB-24 | Suite | BIB-21 | Épingler la révision utilisée par une scène | Une scène ancienne garde sa géométrie après mise à jour et la nouvelle version reste sélectionnable. | Vérifié |
| BIB-25 | Suite | BIB-24 | Distinguer une nouvelle variante de la révision du même objet | Une variante a sa propre identité et la révision conserve le lien historique. | Vérifié |

### BIB.3 Publication et conservation

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| BIB-31 | Suite | BIB-16 BIB-25 | Publier les objets qualifiés par le pilote de la bibliothèque | Une interruption laisse la précédente version utilisable et la reprise évite les doublons. | Vérifié |
| BIB-32 | Suite | BIB-31 | Reconstruire et contrôler l’index de tout le catalogue actif à chaque publication | Aucune fiche active ne manque et aucune fiche retirée ne revient dans les résultats. | Vérifié |
| BIB-33 | Suite | BIB-32 | Séparer les compteurs de tâches, objets complets, placements jouables et droits | Les totaux se réconcilient avec le registre et chaque indicateur porte sa date. | Vérifié |
| BIB-34 | Décision | BIB-32 | Mutualiser les fichiers identiques après essai de restauration | Les références historiques, sources utiles et retouches restent lisibles et le volume résiduel est mesuré. | Vérifié |

<a id="ia"></a>
## IA · Création assistée par IA

[Stratégie et indicateurs](STRATEGIE_FORGE.md#ia)

### IA.1 Assistance facultative

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| IA-11 | Suite | — | Configurer, tester et désactiver un fournisseur sans exposer ses clés | Un fournisseur absent ou en erreur laisse le parcours manuel disponible. | Vérifié |
| IA-12 | Suite | IA-11 | Préparer le contexte à partir de la sélection et des ressources autorisées | La proposition réutilise Mara et ne transmet aucun document voisin inutile. | Vérifié |
| IA-13 | Suite | IA-12 | Séparer accès en lecture et autorisations de modification par outil | Une consultation ne change ni document ni révision et un refus indique le droit manquant. | Vérifié |
| IA-14 | Suite | IA-13 | Comparer un fournisseur réel autorisé et un simulateur | Les résultats précisent quels essais ont mobilisé un modèle réel et quelles données ont circulé. | Vérifié |
| IA-15 | Suite | IA-11 | Reprendre les anciens réglages lors du changement de fournisseur | Les secrets restent locaux et une connexion interrompue laisse les réglages précédents récupérables. | Vérifié |

### IA.2 Revue avant application

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| IA-21 | Suite | IA-13 | Afficher périmètre, données envoyées, coût maximal et durée prévue | L’auteur peut réduire le contexte ou annuler avant tout envoi. | Vérifié |
| IA-22 | Suite | IA-21 SOC-12 | Simuler les commandes et présenter les changements par objet | Accepter une branche ne modifie aucune réplique verrouillée et le refus reste sans effet. | Vérifié |
| IA-23 | Suite | IA-22 | Revalider la révision, les identités et les conflits après retouche | Une proposition périmée est refusée puis recalculée en conservant la nouvelle valeur. | Vérifié |
| IA-24 | Suite | IA-23 | Suivre annulation, coupure, dépassement du budget et reprise | Une réponse tardive ne produit ni seconde application ni nouvel envoi automatique. | Vérifié |
| IA-25 | Suite | IA-23 REC-11 | Regrouper réponse, objectif et porte dans une modification annulable | Une référence absente bloque tout le groupe et le rétablissement restaure les trois liens. | Vérifié |

### IA.3 Correction et bénéfice

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| IA-31 | Suite | IA-24 | Aligner les commandes du Studio, de la ligne de commande et des outils IA | Les trois parcours valident, tracent et annulent le même changement avec les mêmes identités. | Vérifié |
| IA-32 | Suite | IA-31 STU-33 | Proposer une correction limitée à la cause d’une quête bloquée | La nouvelle branche fonctionne et les deux solutions antérieures restent jouables après réouverture. | Vérifié |
| IA-33 | Suite | IA-32 QUA-14 | Comparer les temps de création avec et sans aide sur deux aventures équivalentes | La revue à l’aveugle distingue temps actif, attente, corrections, abandons et qualité. | Vérifié |
| IA-34 | Décision | IA-31 | Remplacer les identifiants proposés par le modèle par ceux du projet | Les anciennes propositions relues ne créent ni doublon ni mémoire parallèle. | Vérifié |
| IA-35 | Suite | IA-25 IA-32 | Détecter une porte inaccessible, une destination absente et une double récompense | Chaque défaut mène à sa cause et le scénario témoin reste intact après correction. | Vérifié |
| IA-36 | Suite | IA-35 BIB-23 MON-34 | Composer le gué et le moulin avec les ressources compatibles du catalogue | Toute substitution de style, gabarit, collision ou droit est signalée avant de régénérer la rive seule. | Vérifié |
| IA-37 | Suite | IA-36 REC-13 | Construire trois quêtes liées sur deux zones par étapes révisables | Les faits sont relus depuis le projet et la première décision change la troisième quête après reprise hors ligne. | Vérifié |
| IA-38 | Décision | IA-37 REF-31 | Refaire le parcours assisté dans un univers indépendant | Le second jeu exporté ne dépend ni de Tidewater ni du fournisseur de création. | Vérifié |

<a id="rpg"></a>
## RPG · Personnages, règles et progression

[Stratégie et indicateurs](STRATEGIE_FORGE.md#rpg)

### RPG.1 Règles des personnages

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| RPG-11 | Suite | — | Rendre éditables caractéristiques, origine, progression et plafonds | Deux profils progressent selon des règles distinctes après rechargement. | Vérifié |
| RPG-12 | Suite | RPG-11 | Relier équipement, emplacements, compétences et effets temporaires | Retirer un objet supprime son bonus une seule fois sans altérer la valeur de base. | Vérifié |
| RPG-13 | Suite | RPG-12 | Décrire ciblage, portée, ressources et délais des capacités | L’aperçu explique le refus et les coûts constatés dans l’export correspondent au profil. | Vérifié |
| RPG-14 | Décision | RPG-13 | Déplacer les constantes propres au jeu vers ses réglages | Un ancien module relu conserve ses résultats et un second change ses règles sans toucher au moteur. | Vérifié |

### RPG.2 Rencontres et groupe

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| RPG-21 | Suite | RPG-11 | Relier exploration, éléments du décor et solutions alternatives | Le joueur peut franchir un obstacle par deux interactions qui laissent des traces distinctes. | Vérifié |
| RPG-22 | Suite | RPG-21 | Définir relations de faction, détection et sortie de rencontre | Le même personnage réagit différemment après un choix et reprend sa routine au retour au calme. | Vérifié |
| RPG-23 | Jalon actif | RES-12 | Vérifier cible, menace, santé, interruption, mort et retour en groupe | Deux actions simultanées et un sort interrompu donnent le même résultat sur les clients. | Vérifié |
| RPG-24 | Jalon actif | RPG-23 | Rejouer les règles de groupe et le partage d’expérience | Un départ puis un retour pendant la rencontre ne doublent aucune attribution. | Vérifié |
| RPG-25 | Décision | RPG-22 | Étudier une pause tactique sur une rencontre courte | La comparaison décrit contrôle du temps, lisibilité et limites en coopération avant toute adoption. | Vérifié |

### RPG.3 Échanges et conséquences

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| RPG-31 | Jalon actif | RES-12 | Arbitrer le ramassage concurrent d’un objet unique | Un joueur reçoit l’objet et l’autre un refus, y compris après répétition de la demande. | Vérifié |
| RPG-32 | Jalon actif | RPG-31 | Vérifier consommation, échange, capacité et coûts en cas de refus | La somme des quantités et des paiements reste exacte après interruption. | Vérifié |
| RPG-33 | Jalon actif | RPG-32 SAV-21 | Contrôler récompense et échec de quête après reconnexion | La même demande rejouée ne produit qu’un effet durable et le journal concorde. | Vérifié |
| RPG-34 | Suite | RPG-33 RPG-13 | Rejouer les échanges sur un module aux règles différentes | Les coûts et limites suivent le second profil sans changement du premier. | Vérifié |

<a id="interfaces-tidewater"></a>
## Gate 8 bis · Les 34 interfaces de jeu

**Avancement du 30 décembre 2026.** Les 34 écrans du Studio proposent l’édition des éléments. Tidewater privé 1.2.13 conserve les sept familles de réglages vérifiées sur le sac après sauvegarde, réouverture et export. Le sac vide a été inspecté dans le jeu installé aux trois résolutions. Le [suivi des six lots](RESPONSABILITES_TIDEWATER.md#avancement-studio) sépare les éléments éditables, les captures et les parcours restant à qualifier.

**Close avec réserves le 30 décembre 2026.** Consulter la [décision de Fred](RESPONSABILITES_TIDEWATER.md#cloture-g8b), les [lots et les états des 34 points](RESPONSABILITES_TIDEWATER.md)
et les [critères de sortie](MIGRATION_ROADMAP.md#gate-8-bis). Les 154 actions closes conservent leurs verdicts.
Chaque case ci-dessous décrit un parcours qui peut regrouper plusieurs points.

Le [plan des 34 interfaces](RESPONSABILITES_TIDEWATER.md) relie chaque maquette aux fonctions du moteur, aux outils du Studio, au contenu de Tidewater et à un contrôle en jeu. Les fiches ci-dessous précisent les parcours attendus. Conserver la vue courante sous les surimpressions du jeu.

### À faire · Exploration, échanges et menus

- [ ] **01 à 05** — Relier l’exploration, l’inventaire 3D, la fiche, les techniques et le grimoire au même état du personnage. Vérifier les effets et les coûts après chaque action.
- [ ] **06 à 08** — Synchroniser journal, carte et dialogue à partir des objectifs révélés. Rejouer la quête du Sceau sans recadrage pendant les échanges.
- [ ] **09** — Éditer une boutique et tester la grille par catégories, les quantités, le prix du lot et un changement de stock avant validation.
- [ ] **12 à 15** — Relier pause, sauvegardes, préférences et menu de lancement au jeu exporté. Distinguer une première partie, une reprise et une session partagée.
- [ ] **16** — Ouvrir la création par l’identité, l’origine et le budget de caractéristiques. Conserver le brouillon pour les étapes suivantes.

### À faire · Artisanat et métiers (hors des 154 actions)

Demandes du 27 décembre 2026 à planifier dans le moteur commun. Tidewater sert de premier exemple. Le périmètre et les verdicts de la campagne en cours restent inchangés.

- [ ] **Développer le module d’artisanat.** Permettre de définir dans le Studio les recettes, propriétés des matériaux, outils, postes, durées et difficultés. Gérer fabrication, réparation, récupération, qualité et conséquences d’un échec. Vérifier les stocks avant et après sauvegarde, y compris si un composant manque. [Maquette](../design/tidewater/10-artisanat.png)
- [ ] **Développer le module de métiers.** Rendre les métiers, leurs compétences, leur progression et les acquis configurables par jeu. Pour l’alchimie, couvrir les formules, l’extraction, l’expérimentation, la découverte de propriétés et la toxicité temporaire à la consommation. [Maquette](../design/tidewater/11-alchimie.png)

Artisanat et métiers sont deux capacités du moteur commun. Le Studio permet d’en éditer les règles et Tidewater fournit ses recettes, postes et métiers. Pour chacune, créer et modifier un exemple dans le Studio, le sauvegarder, le rouvrir et vérifier son comportement dans le jeu exporté et après reprise d’une partie.

### À faire · Création du personnage (hors des 154 actions)

- [ ] **Étape 2 — Choisir les compétences initiales.** Depuis [Personnage](../design/tidewater/16-creation-personnage.png), ouvrir le [choix des compétences](../design/tidewater/17-creation-competences.png). Pour la campagne standard du [manuel](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md), proposer les 42 compétences sans classe imposée. En choisir six à 10 et six autres à 5. Attribuer un bonus unique de 5 à l’une des six premières, les 30 restantes commencent à zéro.
  - Permettre de remplacer un choix et de déplacer le bonus. Afficher les compteurs, les attributs associés et les acquis automatiques. Expliquer tout choix incomplet ou doublon avant de continuer vers le talent.
  - Configurer les règles dans le Studio via le moteur commun. Vérifier le retour entre les étapes, le jeu exporté et la reprise de partie. Contrôler notamment que Tir à 15 accorde Souffle de visée une seule fois dès le seuil de 10, sans dépenser de point de talent.

- [ ] **Étape 2 — Développer le [catalogue de sélection des 42 compétences](../design/tidewater/18-catalogue-competences.png).** Ouvrir le catalogue depuis « Modifier la sélection ». Pour le profil standard, vérifier les 42 entrées distinctes du manuel et leurs filtres par domaine (Mouvement 6, Combat 10, Savoir-faire 8, Relations 6, Observation 5, Magie 7). Proposer la recherche par nom et une vue « Toutes ». Conserver les choix pendant la recherche et les changements de filtre.
  - Afficher pour chaque compétence les usages, les attributs et les acquis par palier. Distinguer consultation et affectation. Permettre de choisir principale ou secondaire, de retirer un choix et de transférer le bonus unique entre principales. Recalculer les compteurs globaux et les acquis sans doublon.
  - Vérifier au clavier et à la souris le résultat vide, le remplacement à quota atteint et le retrait de la compétence bonifiée. « Annuler » restaure la sélection initiale. « Valider » reporte les choix au récapitulatif après contrôle des deux groupes de six et du bonus. Tester le profil configuré dans le Studio, puis le jeu exporté et la reprise de partie.

- [ ] **Étape 3 — [Choisir le talent initial](../design/tidewater/19-talent-initial.png).** À partir des choix de l’étape 2, afficher le point du niveau 2, la recherche, les filtres par compétence et les 100 talents du [manuel de référence](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md). Présenter le rang, son coût, ses effets, ses limites et les prérequis comparés aux valeurs du personnage. Distinguer consultation, acquis automatiques et achat de rang.
  - **Décision à valider.** La création standard plafonne les compétences à 15 et aucun rang I du catalogue actuel n’est accessible. Proposition « Choisir plus tard » pour poursuivre vers la finalisation et conserver le point jusqu’à un repos long avec prérequis remplis. Ne pas abaisser les seuils implicitement.
  - Vérifier les règles configurées dans le Studio et le jeu exporté. À Dextérité 7 et Tir 15, refuser Tir en déplacement I sans débit. À Tir 25 en fenêtre autorisée, vérifier le coût unique de 1 point, la réduction de 25 % de la pénalité de précision en marche ou déplacement latéral et son absence en sprint. Tester retour, finalisation, sauvegarde et reprise sans perte ni duplication du point ou du rang.

- [ ] **Étape 3 — Développer le [catalogue des 100 talents](../design/tidewater/22-catalogue-talents.png).** Ouvrir depuis « Voir les 100 talents ». Vérifier les 100 entrées du [manuel](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md), réparties en dix domaines de dix pour le profil standard. Proposer la recherche par nom, la vue complète et le filtre par domaine. Préserver la sélection au retour.
  - Rendre chaque talent consultable même verrouillé. Afficher uniquement ses rangs définis, leurs coûts, effets, limites et prérequis comparés au personnage. Distinguer « Souffle de visée » acquis automatiquement en Tir à 10 du talent homonyme nº 31, dont le rang I exige Tir 25 et Constitution 4.
  - Contrôler dans le moteur commun la fenêtre d’achat autorisée, les points, le rang suivant, les compétences, les attributs, les connaissances et les doctrines. Pour le profil standard, débiter un point et ajouter le rang en une seule opération. Aucun débit en consultation ou sur refus.
  - Vérifier au clavier et à la souris la recherche sans résultat, les filtres et le retour. Tester dans le Studio et le jeu exporté la configuration, les refus, un achat valide et la reprise de partie sans perte ni duplication.

- [ ] **Étape 4 — Personnaliser et finaliser le personnage.** Suivre la rubrique « Finaliser le personnage » du [manuel du joueur](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md). Rendre les choix disponibles configurables dans le Studio via le moteur commun.
  - [Apparence](../design/tidewater/20-apparence.png) — Prévisualiser le personnage de face et en pied avec rotation. Proposer silhouette, taille, carrure, visage, teint, coiffure, couleurs et signes distinctifs. Limiter la réinitialisation aux choix physiques.
  - [Récapitulatif](../design/tidewater/21-finalisation.png) — Permettre de relire et modifier objectif immédiat, relation importante, peur ou limite, réputation initiale, équipement cohérent avec l’histoire et raison de rejoindre le groupe. Reprendre l’identité, l’origine et les choix précédents. Afficher le point conservé uniquement si la règle de report est retenue et applicable.
  - Contrôler les retours entre les quatre étapes sans perte de saisie. Dans le jeu exporté, vérifier que « Commencer l’aventure » reprend les choix validés, puis sauvegarder et rouvrir la partie. Comparer apparence, histoire, attributs, compétences, talent et équipement, sans perte ni doublon.

### À faire · Progression en jeu (hors des 154 actions)

- [ ] **Développer la [vue de progression du personnage](../design/tidewater/23-progression-personnage.png)** dans Personnage → Progression. Lire le profil actif du moteur commun, configurable dans le Studio. Distinguer les profils à expérience des jalons et traces du [manuel de référence](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md). Préserver les parties existantes.
  - Pour le profil standard, présenter niveau global, jalons, prochain seuil, compétences suivies et accès aux 42 fiches. Pour chaque compétence, afficher score, maîtrise, traces conservées, épreuve manquante, prochain acquis automatique et jalons associés. Prévoir les plafonds de 100 en compétence et 20 en niveau.
  - Vérifier dans le jeu exporté la sauvegarde et la reprise avant et après une épreuve. Au niveau 2 avec 12 jalons, Tir 24 et 10 traces, conserver le solde en l’absence de preuve de difficulté 18. Après validation et consolidation, vérifier Tir 25, palier Pratiquant, acquis Avance et gain unique de 2 jalons portant le total à 14 (niveau 3). Conserver les traces excédentaires. Ne pas attribuer de point de talent ou d’attribut au niveau 3.
  - Tester les répétitions, le franchissement de plusieurs seuils, les récompenses uniques aux niveaux pairs (talent) et multiples de quatre (attribut plafonné à 10), ainsi que le choix au repos long.

### À faire · Groupe et compagnons (hors des 154 actions)

- [ ] **Développer la [gestion du groupe et des compagnons](../design/tidewater/24-groupe-compagnons.png)** dans le moteur commun, avec configuration par jeu dans le Studio. Suivre le [manuel du joueur](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#groupe-et-compagnons) et les [règles de groupe](../design/OPENRPG_FORGE_RULESET_FR.md#6-groupe-et-compagnons).
  - **Compagnons** — Pour le profil standard, gérer le héros et jusqu’à trois compagnons actifs, la réserve au camp, la vitalité, l’équipement et la progression individuelle par les actions. Décrire le rôle selon les compétences, l’équipement et la doctrine. Permettre le contrôle direct, la séparation et le regroupement.
  - **Ordres** — Proposer les six doctrines (prudente, agressive, défensive, soutien, furtive, économe) et les consignes conditionnelles. Garder les ordres rapides accessibles en jeu. En concentration tactique, limiter la file à trois ordres par compagnon. Afficher cible, trajet estimé, coût, durée, risques connus et condition d’annulation. Signaler un ordre impossible et reprendre la doctrine.
    - [ ] **Développer l’onglet [Ordres tactiques](../design/tidewater/25-ordres-tactiques.png).** Sélectionner un compagnon, préparer, réordonner ou retirer ses ordres, vider sa file et modifier une cible sans toucher aux autres files. Distinguer une cible, un objet et une capacité. Afficher le trajet estimé et les seuls dangers perçus, avec le coût, la durée et les conditions d’annulation de l’ordre sélectionné.
      - Séparer les coûts des actions de la [concentration tactique](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#concentration-tactique). En solo de référence, vérifier une vitesse de 15 % et une dépense de 20 points par seconde réelle. Respecter les variantes de difficulté, la pause accessible en solo et la politique temporelle du serveur en multijoueur.
      - Vérifier les réglages dans le Studio et le jeu exporté, au clavier et à la souris. Tester trois ordres pour Borin, le refus du quatrième sans écrasement, le changement de cible, la reprise par Tab et la destruction du levier avant exécution. Signaler l’échec et reprendre la doctrine sans révéler de danger inconnu.
  - **Relations** — Présenter convictions, objectifs et relations selon plusieurs dimensions. Expliquer les refus liés aux décisions graves sans introduire de refus arbitraires en urgence ordinaire.
    - [ ] **Développer l’onglet [Relations entre compagnons](../design/tidewater/26-relations-compagnons.png).** Sélectionner les deux membres et inverser le point de vue sans modifier leurs liens. Afficher les convictions et objectifs connus du compagnon sélectionné. Présenter séparément les dimensions du profil actif. Le [manuel](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#relations-et-réputation) propose confiance, respect, peur, dette, affection, rivalité et méfiance, chacune de −100 à +100.
      - Proposer des souvenirs liés aux événements connus pour éclairer les réactions. Prévoir le cas sans souvenir. Respecter les informations cachées et distinguer une dimension inconnue d’une valeur nulle.
      - Configurer dans le Studio deux perceptions différentes du même événement et tester le jeu exporté. Vérifier les deux sens de la relation, les bornes, le refus motivé d’une décision grave et la réponse à un ordre ordinaire. Contrôler après sauvegarde et reprise que les valeurs restent indépendantes et que les événements ne sont pas comptés deux fois.
  - **Validation** — Modifier le groupe dans le Studio, sauvegarder et rouvrir, puis tester le jeu exporté et la reprise de partie. Vérifier la limite d’effectif, les échanges avec la réserve sans doublons, les consignes de protection, le refus du quatrième ordre et la persistance des choix. Rejouer R28 avec deux compagnons séparés. Sans signal ni liaison, la découverte d’un piège par l’un ne doit pas le révéler à l’autre.

### À faire · Combat et ciblage en jeu (hors des 154 actions)

- [ ] **Développer le [combat en surimpression et la sélection des ennemis](../design/tidewater/27-combat-ciblage.png)** sur la [vue d’exploration](../design/tidewater/01-exploration.png), selon le [manuel](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#combat-en-temps-réel-lisible). Conserver caméra, zoom, déplacements et barre d’actions. Aucun écran de combat, pause ou recadrage automatique. Préserver la lecture des gestes annonçant une attaque.
  - Proposer la sélection directe au clic, le passage à la cible visible précédente ou suivante à la molette et des commandes clavier réassignables. Permettre de désélectionner. Respecter les commandes existantes de zoom, d’interaction et de concentration tactique. La sélection seule ne déclenche ni attaque ni dépense.
  - Distinguer une seule cible active par anneau, chevron et réticule. Afficher nom, vitalité et distance selon les informations autorisées. Indiquer une portée insuffisante. Ne pas suivre un ennemi caché à travers un obstacle. Retirer les repères à sa disparition ou à sa défaite et restaurer le suivi de quête après combat.
  - Configurer dans le Studio les règles du moteur commun et vérifier dans le jeu exporté deux ennemis proches, un allié, une occlusion et un changement de cible pendant une action. Tester sans dépendre de la couleur, aux trois résolutions du projet. Contrôler portée, visibilité, contact physique, protection et Endurance. Sur le profil installé de Tidewater, vérifier le refus au-delà de 2 m ou sans contact et, pour un coup valide sur une cible sans protection, 20 dégâts et 5 points d’Endurance dépensés une seule fois. Rejouer avec un autre profil sans valeurs imposées par l’interface.

### À faire · Fouille et récupération du butin (hors des 154 actions)

- [ ] **Développer une interface commune pour [fouiller un cadavre](../design/tidewater/28-fouille-cadavre.png) et [prendre le contenu d’un coffre](../design/tidewater/29-butin-coffre.png).** Garder la vue d’exploration, identifier la source active et masquer les aides de ciblage concurrentes. Afficher les objets, les quantités disponibles, la sélection et la capacité restante selon le profil actif. Prévoir navigation clavier et souris, fermeture sans transfert et état vide.
  - Rendre le butin et les conditions d’accès configurables dans le Studio via le moteur commun. Distinguer décès et mise hors de combat. Créer le butin autorisé une seule fois. Réutiliser les contrôles de transfert des conteneurs. Vérifier la portée, la disponibilité, la clé requise et les limites de pile et de capacité au moment du transfert. Ne pas dévoiler le contenu verrouillé.
  - Proposer « Prendre » avec choix de quantité et « Tout prendre » avec vérification du lot complet. Si le lot ne tient pas, expliquer le blocage, laisser choisir une quantité et préserver le reliquat. Éviter les transferts partiels involontaires.
  - Vérifier après édition et réouverture dans le Studio puis dans le jeu exporté les cas de coffre verrouillé, clé absente, sortie de portée, sac plein et pile saturée. Exemple en unités : 12 + 7 = 19 sur 24, refus de prendre 11 unités, puis prise de deux potions sur trois, sac à 21 et une potion restante. Sauvegarder et reprendre sans perte ni réapparition. En coopération, tester deux prises simultanées du dernier objet avec une seule attribution.

### À faire · Commerce entre joueurs (hors des 154 actions)

- [ ] **Développer les vues de [proposition](../design/tidewater/30-echange-proposition.png) et de [réception](../design/tidewater/31-echange-reception.png)** en surimpression sur la vue de chaque joueur. Réutiliser les règles communes de transfert et de prix de RPG-32 et RPG-34 sans exposer le sac du partenaire.
  - Choisir un destinataire et une pile de quantité positive. Permettre le troc contre une pile, le paiement dans un objet du module ou le don sans contrepartie si autorisé. Respecter les prix configurés dans les deux sens et les limites de pile. Afficher les quantités, le prix applicable et le solde prévu.
  - Réserver l’acceptation au destinataire et l’annulation à l’émetteur. Fermer la vue sans accepter ni annuler et permettre de retrouver les offres en attente. Distinguer une offre en attente, acceptée ou annulée et expliquer les refus.
  - Tester les réglages dans le Studio et le jeu exporté à deux joueurs. Recontrôler portée, possession et capacité des deux sacs au moment de l’acceptation, monnaie comprise. Vérifier le transfert simultané des deux piles ou aucun changement. Rejouer avec prix différent, don, stock modifié, sac plein, éloignement, tiers non autorisé, double acceptation, annulation concurrente et reconnexion. Vérifier la conservation des quantités et l’absence de double débit.

### À faire · Repos et campement (hors des 154 actions)

- [ ] **Développer la [vue de repos et de campement](../design/tidewater/32-repos-campement.png)** dans le moteur commun, avec règles configurables dans le Studio. Suivre le [manuel du joueur](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#repos-court). Avant confirmation, afficher l’heure de fin, les conditions manquantes, les risques estimés, les échéances connues et la récupération prévue par membre. Annuler sans modifier le temps ni les ressources.
  - **Repos court** — En lieu raisonnablement sûr, avancer de 20 minutes, restaurer 40 % du Mana manquant et les ressources mineures. Permettre soins, repas, stabilisation, préparation et échanges d’équipement. Ne pas guérir automatiquement une blessure grave.
  - **Repos long** — Vérifier température supportable, absence de danger immédiat connu, espace et eau. Sur 8 heures sans interruption, restaurer Endurance, Mana, Équilibre, Concentration et capacités majeures. Plafonner la Vitalité à 90 %, 70 % ou 50 % en cas de blessure mineure, grave ou critique non traitée. Recalculer après soin approprié. Prévoir préparation des sorts, choix de talents et d’attributs disponibles et scènes de camp.
  - **Validation** — Modifier les conditions dans le Studio et vérifier après réouverture puis dans le jeu exporté. Tester le cas R29 de Borin blessé de 22 h à 6 h (70 % maximum), les soins, le lieu dangereux, le tour de garde, l’interruption et la récupération partielle. Vérifier les conséquences du temps écoulé et la sauvegarde/reprise sans double attribution.

### À faire · Secours, mort et résurrection (hors des 154 actions)

- [ ] **Développer les [trois états de l’interface](../design/tidewater/33-secours-mort-resurrection.png)** en surimpression compacte sur la vue courante du joueur. Un seul panneau à la fois, sans recadrage, décor de substitution ni mise en scène obligatoire. Suivre le [manuel](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#mise-hors-de-combat-et-secours) et le profil actif du jeu.
  - **Secours** — À zéro Vitalité, afficher le temps réel restant sur la fenêtre ordinaire de 60 s, le secouriste et l’action en cours. Stabiliser en 3 s puis relever avec une trousse ou une capacité en 5 s à 15 de Vitalité. Tester le saignement grave ou critique, la réduction de 15 s en cas de rechute dans les dix minutes, les interruptions et les variantes de difficulté du héros et des compagnons.
  - **Mort** — Gérer l’expiration du délai et la mort immédiate en danger extrême selon les règles. Sans retour configuré, proposer les issues autorisées par la session (chargement et menu en solo). Ne pas proposer une résurrection gratuite.
  - **Résurrection** — Uniquement si le module l’autorise, afficher la destination et la Vitalité effectivement restaurée par le moteur commun. Vérifier les deux destinations possibles, lieu configuré ou allié vivant le plus proche, et le repli au point de départ si le groupe entier tombe. « Reprendre » ferme la notification sans réappliquer le retour.
  - Configurer dans le Studio, rouvrir et vérifier dans le jeu exporté les profils avec et sans retour. Tester la reprise de partie et la reconnexion en coopération sans réinitialiser le délai ni dupliquer les soins ou le retour. Contrôler la lisibilité sur scènes claires et sombres aux trois résolutions du projet.

### À faire · Réputation et factions (hors des 154 actions)

- [ ] **Développer la [vue de réputation et de gestion des factions](../design/tidewater/34-reputation-factions.png)** en surimpression sans changement de caméra. Prévoir recherche, suivi personnel et filtre des factions connues, y compris les états sans faction et sans résultat. Suivre une faction ne change ni l’appartenance ni la réputation.
  - **Réputation** — Étendre le modèle commun actuel à valeur unique par une évolution versionnée préservant les anciennes parties et les politiques de poursuite. Configurer dans le Studio les factions, affiliations, liens et réactions. Pour le [profil du manuel](../design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md#relations-et-réputation), distinguer réputation publique, confiance interne, peur inspirée, dette et hostilité, chacune de −100 à +100. Distinguer une information inconnue de zéro.
  - **Relations et journal** — Présenter le sens des relations entre factions, leurs protections et les conséquences connues des actions. Séparer valeurs actuelles et variations. Respecter les témoins, l’identification, les preuves et les délais de transmission sans révéler d’information cachée.
  - **Validation** — Modifier deux factions dans le Studio, sauvegarder, rouvrir puis vérifier dans le jeu exporté leurs réactions distinctes au même événement. Tester les bornes, le filtre, les liens asymétriques, un acte sans témoin puis un signalement différé et la reprise sans double attribution. Contrôler le clavier, les contrastes et les trois résolutions du projet.

<a id="rec"></a>
## REC · Dialogues, quêtes et mondes vivants

[Stratégie et indicateurs](STRATEGIE_FORGE.md#rec)

### REC.1 Conséquences des choix

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| REC-11 | Suite | — | Relier conditions, répliques, variables et objectifs dans les deux sens | Depuis la porte du gué on retrouve le choix de Mara et inversement. | Vérifié |
| REC-12 | Suite | REC-11 | Signaler branches inaccessibles, cycles sans issue et références cassées | Un refus volontaire reste jouable tandis qu’une impasse involontaire est localisée. | Vérifié |
| REC-13 | Suite | REC-12 | Reporter un choix vers une autre zone et une quête ultérieure | Journal, décor et dialogue racontent la même issue après sauvegarde et reprise. | Vérifié |
| REC-14 | Jalon actif | RES-12 | Vérifier choix simultanés et progression personnelle ou commune | Un nouvel arrivant retrouve les seuls objectifs et récompenses qui lui reviennent. | Vérifié |

### REC.2 Scènes et événements

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| REC-21 | Suite | REC-11 | Ordonner dialogues, caméra et déclencheurs dans une scène interruptible | Passer la scène ou la reprendre n’exécute qu’une fois son effet final. | Vérifié |
| REC-22 | Suite | REC-21 | Borner scripts et événements temporels par conditions et durée | Une boucle invalide s’arrête avec une cause lisible et ne bloque pas la partie. | Vérifié |
| REC-23 | Suite | REC-22 RPG-22 | Expliquer les réactions de faction et l’ordre des événements | Rejouer les mêmes décisions reproduit la réaction et identifie la condition déclenchante. | Vérifié |

### REC.3 Village vivant à étudier

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| REC-31 | Décision | REC-23 | Définir une mémoire limitée des faits connus par chaque habitant | Un témoin se souvient du passage et un absent ne connaît aucun fait privé. | Vérifié |
| REC-32 | Décision | REC-31 | Simuler métiers, ressources et échanges à l’échelle du village | Sur plusieurs journées les stocks se justifient et la quête principale reste accessible. | Vérifié |
| REC-33 | Décision | REC-32 | Étudier des événements émergents avec un scénario de secours | Sans modèle, la campagne reprend et aucune conséquence ne dépend d’un texte généré à la volée. | Vérifié |
| REC-34 | Décision | REC-31 | Régler objectifs, secrets et limites d’autonomie depuis le Studio | L’auteur peut rejouer une réaction, en voir la cause et protéger sa correction. | Vérifié |
| REC-35 | Décision | REC-34 | Comparer dialogue libre, décision assistée et comportement sans modèle | Seules les intentions permises et les informations connues de l’habitant sont acceptées. | Vérifié |
| REC-36 | Décision | REC-35 REC-33 | Évaluer la cohérence du village après un vol puis une restitution | Témoin, rumeur et réaction du chef restent explicables sur plusieurs sessions, avec coût et intérêt comparés au récit écrit. | Vérifié |
| REC-37 | Décision | REC-36 | Étudier une direction narrative qui repère répétitions et contradictions | Une suggestion peut être refusée sans réécrire les faits ni imposer une issue. | Vérifié |

<a id="mot"></a>
## MOT · Rendu et performance

[Stratégie et indicateurs](STRATEGIE_FORGE.md#mot)

### MOT.1 Parité des vues

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| MOT-11 | Suite | — | Comparer caméra, matériaux, ombres et lumière du Studio à l’export | À heure et position égales, chaque différence visible est expliquée par un réglage. | Vérifié |
| MOT-12 | Suite | MOT-11 | Préchauffer les effets et rendre les replis graphiques explicites | Un effet indisponible est signalé sans écran vide et le premier passage est mesuré. | Vérifié |
| MOT-13 | Suite | MOT-12 | Distinguer les capacités natives et celles du navigateur | Une même scène documente les écarts de rendu et de fonctions réellement observés. | Vérifié |

### MOT.2 Déplacement et mémoire

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| MOT-21 | Suite | MOT-11 | Mesurer temps processeur, carte graphique, mémoire et appels de dessin par secteur | Le passage le plus lent est localisé sur un trajet reproductible. | Vérifié |
| MOT-22 | Suite | MOT-21 | Ajuster le chargement progressif et la libération des zones | Trois allers-retours n’accumulent pas les anciennes zones et ne laissent aucun trou visible. | Vérifié |
| MOT-23 | Suite | MOT-22 | Regrouper végétation et objets lointains puis cacher les éléments hors vue | Les détails proches reviennent sans disparition brutale ni perte de collision. | Vérifié |
| MOT-24 | Suite | MOT-23 | Ajuster ombres, transparence, effets volumétriques et eau selon le profil | Chaque compromis indique le coût gagné et la différence visuelle constatée. | Vérifié |

### MOT.3 Comparaison graphique

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| MOT-31 | Suite | MOT-24 | Rejouer quatre profils sur plans fixes et parcours en mouvement | Les mêmes caméras fournissent captures, moyenne, temps au 95e centile et fluidité du centième le plus lent. | Vérifié |
| MOT-32 | Suite | MOT-31 | Comparer à froid et à chaud sur matériel et réglages identiques | Le rapport sépare compilation initiale, chargements et saccades récurrentes. | Vérifié |
| MOT-33 | Suite | MOT-32 | Faire examiner relief, végétation, eau, atmosphère et suivi du personnage | Les défauts observés en déplacement restent visibles dans la décision par profil. | Vérifié |
| MOT-34 | Décision | MOT-33 | Retirer les variantes de rendu devenues redondantes | Chaque vue consommatrice garde qualité et cadence sur les mêmes scènes après retrait. | Vérifié |

<a id="art"></a>
## ART · Direction artistique, animation et son

[Stratégie et indicateurs](STRATEGIE_FORGE.md#art)

### ART.1 Identité des lieux

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| ART-11 | Suite | — | Définir des palettes, matières et repères visuels par univers | Une même construction adopte deux styles sans référence imposée au premier jeu. | Vérifié |
| ART-12 | Suite | ART-11 | Régler météo, heure et lumière intérieure depuis le Studio | Le passage du rivage à la pièce reste lisible de jour comme de nuit. | Vérifié |
| ART-13 | Suite | ART-12 | Vérifier la lisibilité des objets actifs dans chaque ambiance | Une porte déverrouillée reste reconnaissable sans son et sans indice de couleur seul. | Vérifié |

### ART.2 Animation et contacts

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| ART-21 | Suite | — | Associer squelettes et animations aux profils de déplacement | Marche, course, rotation et arrêt s’enchaînent sans saut de position. | Vérifié |
| ART-22 | Suite | ART-21 | Synchroniser gestes, contacts et changement d’état du décor | La main rejoint la poignée et une interruption avant contact laisse la porte fermée. | Vérifié |
| ART-23 | Suite | ART-22 | Vérifier les transitions à distance et au retour de caméra | Un personnage éloigné reprend le même geste sans répétition ni glissement visible. | Vérifié |

### ART.3 Paysage sonore

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| ART-31 | Suite | BIB-21 | Déclarer voix, effets, musiques et droits par langue | Un son absent garde un sous-titre et un son sans droit de diffusion reste hors du paquet. | Vérifié |
| ART-32 | Suite | ART-31 | Régler portée, direction, ambiance et transition musicale par lieu | La source reste localisable en mouvement et la musique change progressivement en entrant. | Vérifié |
| ART-33 | Suite | ART-32 UX-32 | Équilibrer voix, musique et effets lors de la reprise | Un dialogue interrompu reprend au bon moment avec texte synchronisé et volumes conservés. | Vérifié |
| ART-34 | Décision | ART-33 MOT-33 | Écarter les effets inaccessibles ou trop coûteux après revue | La version allégée reste éditable et respecte le budget sans perdre le signal de jeu. | Vérifié |

<a id="sim"></a>
## SIM · Physique, navigation et comportements

[Stratégie et indicateurs](STRATEGIE_FORGE.md#sim)

### SIM.1 Surfaces et obstacles

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SIM-11 | Suite | — | Visualiser séparément forme visible, collision et sol praticable | Une arche creuse et une marche révèlent les écarts entre modèle et obstacle. | Vérifié |
| SIM-12 | Suite | SIM-11 | Actualiser collisions et chemins après déplacement d’un mur | Seule la zone touchée change et l’annulation rouvre l’ancien trajet. | Vérifié |
| SIM-13 | Suite | SIM-12 | Comparer les solutions de navigation existantes sur la même zone | Les temps de calcul, parcours ratés et besoins non couverts sont reproductibles. | Vérifié |

### SIM.2 Déplacement des compagnons

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SIM-21 | Suite | SIM-12 | Rejouer pentes, seuils et obstacles avec plusieurs gabarits | Le compagnon rejoint le joueur ou indique le passage trop étroit. | Vérifié |
| SIM-22 | Suite | SIM-21 | Régler perception, poursuite et perte de vue | Un obstacle opaque fait perdre la cible selon le délai choisi. | Vérifié |
| SIM-23 | Suite | SIM-22 | Organiser le franchissement en groupe et la recherche d’un détour | Fermer la porte déclenche un détour ou une attente bornée sans traverser le mur. | Vérifié |

### SIM.3 Simulation partagée

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SIM-31 | Jalon actif | RES-11 | Recenser les dépendances à la caméra, au rendu et à l’horloge locale | La même suite d’entrées donne le même état avec et sans fenêtre de jeu. | Vérifié |
| SIM-32 | Jalon actif | RES-12 | Contrôler déplacement, portée et contacts côté serveur | Une valeur incohérente de vitesse, quantité ou dégâts ne modifie pas le résultat autorisé. | Vérifié |
| SIM-33 | Jalon actif | SIM-32 | Arbitrer deux commandes opposées sur une ouverture | Les deux clients retrouvent la même porte, la même collision et un seul état après reprise. | Vérifié |
| SIM-34 | Jalon actif | SIM-33 RES-13 | Comparer les trajectoires dans les angles et sur les pentes | Après perte de visibilité puis retour, les positions convergent sans franchir l’obstacle. | Vérifié |

<a id="sav"></a>
## SAV · Sauvegardes et campagnes

[Stratégie et indicateurs](STRATEGIE_FORGE.md#sav)

### SAV.1 Frontières de sauvegarde

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SAV-11 | Suite | — | Séparer dossiers de projet, essais et parties persistantes | Un essai abandonné ne modifie ni la campagne ni les sources de l’auteur. | Vérifié |
| SAV-12 | Jalon actif | RES-11 | Identifier campagne, joueur, zone et révision de chaque module | Une reprise dans une version incompatible s’arrête avant écriture. | Vérifié |
| SAV-13 | Jalon actif | SAV-12 | Empêcher deux ouvertures concurrentes de la même campagne | Le second hôte reçoit un refus et le premier conserve la main. | Vérifié |

### SAV.2 Durabilité

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SAV-21 | Jalon actif | SAV-13 | Relier chaque confirmation à une écriture durable et dédupliquée | Couper avant puis après confirmation laisse zéro ou un effet conforme au journal. | Vérifié |
| SAV-22 | Jalon actif | SAV-21 | Reprendre après espace insuffisant, écriture interrompue ou copie corrompue | La dernière version saine reste récupérable et aucune réussite fictive n’est annoncée. | Vérifié |
| SAV-23 | Jalon actif | SAV-22 | Migrer une ancienne campagne sur une copie isolée | Les références et récompenses restent exactes et l’original est réutilisable en cas de refus. | Vérifié |
| SAV-24 | Jalon actif | SAV-21 | Préparer la destination puis confirmer une seule arrivée | Chaque membre du groupe séparé entre deux zones revient au bon endroit après coupure du chargement. | Vérifié |

### SAV.3 Retours et restauration

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SAV-31 | Jalon actif | SAV-24 RES-22 | Réconcilier un invité avec une copie locale ancienne | Le serveur rétablit personnage, position et inventaire sans présence fantôme. | Vérifié |
| SAV-32 | Jalon actif | SAV-22 | Organiser la restauration réservée à l’hôte | Un arrêt annoncé puis une reprise préservent les effets confirmés et indiquent le point restauré. | Vérifié |
| SAV-33 | Jalon actif | SAV-23 LIV-22 | Tester le retour à une version compatible du jeu | Une campagne plus récente reste protégée et l’ancienne s’ouvre avec ses modules. | Vérifié |
| SAV-34 | Décision | SAV-33 | Retirer un lecteur historique après décision de compatibilité | Les archives prises en charge se relisent et une version écartée reçoit une explication. | Vérifié |

<a id="res"></a>
## RES · Coopération et serveur

[Stratégie et indicateurs](STRATEGIE_FORGE.md#res)

### RES.1 État commun et réactivité

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| RES-11 | Jalon actif | QUA-11 | Mesurer le parcours en solo et recenser les besoins du serveur | Le trajet de référence couvre marche, rencontre, quête, changement de zone et reprise sur la version retenue. | Vérifié |
| RES-12 | Jalon actif | SIM-31 | Comparer les transports avec un serveur et deux clients installés distincts | Le choix tient compte de la latence, du coût de maintenance et d’une interaction partagée. | Vérifié |
| RES-13 | Jalon actif | RES-12 | Comparer anticipation locale, correction et interpolation à plusieurs cadences | Les mesures distinguent première image, confirmation, affichage distant et écart de position. | Vérifié |
| RES-14 | Jalon actif | RES-13 | Rejouer la charge à quatre joueurs avec rencontre et sauvegarde | Le temps de simulation et le retard distant tiennent les budgets retenus sur chaque poste. | Vérifié |
| RES-15 | Jalon actif | RES-14 | Mesurer séparément la capacité à huit joueurs | Les limites observées ne changent pas la capacité annoncée à deux ou quatre. | Vérifié |
| RES-16 | Jalon actif | RES-14 | Comparer joueurs simulés et graphiques concentrés puis dispersés | La limite de charge est localisée et l’essai de capacité reste distinct du verdict à quatre. | Vérifié |

### RES.2 Contrôle de la campagne

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| RES-21 | Jalon actif | RES-12 | Vérifier identité du serveur, invitation, version et places disponibles | Un code invalide, une session complète ou un module différent donnent chacun un refus compréhensible. | Vérifié |
| RES-22 | Jalon actif | RES-21 | Lier la reprise au joueur et au personnage autorisés | Une invitation expirée ou révoquée échoue et le joueur autorisé peut revenir en cours de partie. | Vérifié |
| RES-23 | Jalon actif | RES-22 QUA-21 | Tester les limites de débit, de taille et les droits des invités | Un message invalide est refusé avec un coût borné et seul l’hôte administre la campagne. | Vérifié |
| RES-24 | Jalon actif | RES-21 UX-24 | Vérifier présence, expulsion, arrêt explicite et sauvegarde depuis la fenêtre hôte | Fermer la fenêtre laisse tourner la partie et arrêter le serveur avertit les joueurs du résultat. | Vérifié |
| RES-25 | Jalon actif | RES-24 | Confronter les compteurs d’hébergement aux mesures du système | Processeur, mémoire, disque, débit et files correspondent aux relevés et une mesure absente est signalée. | Vérifié |
| RES-26 | Jalon actif | RES-22 | Rejouer invitations courtes, codes choisis et anciennes adresses | Une adresse remplacée ne donne plus accès et une ancienne invitation encore valide reste lisible. | Vérifié |

### RES.3 Conditions réelles

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| RES-31 | Jalon actif | RES-13 | Rejouer réseau local, Internet simulé et réseau dégradé | Perte, variation, désordre, doublon et coupure ne produisent ni second effet ni divergence persistante. | Vérifié |
| RES-32 | Jalon actif | RES-23 RES-31 LIV-13 | Tester la coopération sur deux accès Internet indépendants | Entrée, jeu, départ et retour sont documentés des deux côtés avec trajet, horloges et incertitude. | Reporté |
| RES-33 | Jalon actif | RES-25 RES-14 LIV-13 | Comparer hôte joueur et serveur dédié avec et sans administration | Après deux heures de charge stabilisée, surcoût, mémoire et délais de sauvegarde sont mesurés. | Vérifié |
| RES-34 | Jalon actif | RES-14 | Simuler un fournisseur lent, absent ou en concurrence avec le jeu | Le texte local reste disponible, les réponses périmées disparaissent et la simulation ne les attend jamais. | Vérifié |
| RES-35 | Jalon actif | RES-32 RES-33 RES-34 SAV-31 SAV-32 SAV-33 RPG-24 RPG-33 REC-14 SIM-34 | Rejouer le parcours complet sur une version installée unique | Deux invités se séparent, reviennent et reprennent après arrêt sans écart de quête, d’objet ni de personnage. | Vérifié |
| RES-36 | Jalon actif | RES-26 RES-16 RES-15 RES-35 | Vérifier les résultats sous charge et après renouvellement des places | Le groupe reprend par les invitations valides et les écarts de cadence restent documentés. | Vérifié |
| RES-37 | Décision | RES-34 | Étudier une reformulation facultative d’un indice autorisé | L’hôte contrôle le service, le joueur conserve le texte local et la sauvegarde ne dépend pas de la réponse. | Vérifié |

<a id="liv"></a>
## LIV · Export, lanceur et mises à jour

[Stratégie et indicateurs](STRATEGIE_FORGE.md#liv)

### LIV.1 Deux résultats d’export

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| LIV-11 | Suite | — | Distinguer le module réutilisable du jeu installable dans le Studio | L’auteur retrouve format, contenu et destination avant de créer chaque résultat. | Vérifié |
| LIV-12 | Suite | LIV-11 | Résoudre dépendances, identité, profils et notices depuis le projet | Le module se réimporte et le lanceur du jeu installé démarre hors ligne sans environnement de création. | Vérifié |
| LIV-13 | Jalon actif | RES-12 | Installer le jeu et les options d’hôte sur deux machines | Le serveur fonctionne sans affichage 3D et les prérequis de sa fenêtre sont identifiés. | Reporté |
| LIV-14 | Jalon actif | LIV-13 | Expliquer les erreurs de connexion depuis le lanceur | Port occupé, adresse inaccessible et réseau indisponible proposent chacun une action utile. | Vérifié |

### LIV.2 Maintenance

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| LIV-21 | Jalon actif | LIV-13 | Contrôler versions, espace requis et reprise de téléchargement | Une coupure ou un disque plein laisse l’installation précédente jouable. | Vérifié |
| LIV-22 | Jalon actif | LIV-21 | Vérifier le paquet puis réparer ou restaurer la version précédente | Une mise à jour incomplète préserve les réglages et toutes les campagnes. | Vérifié |
| LIV-23 | Suite | LIV-22 | Distinguer désinstallation du jeu et retrait des données personnelles | Après réinstallation, les sauvegardes conservées restent disponibles. | Vérifié |
| LIV-24 | Décision | LIV-22 | Rejouer le candidat Windows reporté sur un poste vierge | Le résultat du candidat 063 reste identifiable séparément de celui du 060. | Vérifié |
| LIV-25 | Décision | LIV-22 | Vérifier installation, lancement et maintenance sous Linux | Le bilan précise les versions et limites propres à cette plateforme. | Vérifié |

### LIV.3 Droits de distribution

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| LIV-31 | Suite | BIB-21 | Distinguer usage privé, partage autorisé et contenu exclu | Une dépendance sans autorisation interrompt la diffusion et désigne sa source. | Vérifié |
| LIV-32 | Suite | LIV-31 SOC-21 | Contrôler les extensions déclaratives et l’ordre de chargement | Un conflit de versions ou une capacité inconnue est refusé avant installation. | Vérifié |
| LIV-33 | Décision | LIV-32 | Évaluer les conditions d’une diffusion publique | La revue des droits, du support et de la restauration aboutit à une décision explicite avant diffusion. | Vérifié |

<a id="soc"></a>
## SOC · Architecture, formats et extensions

[Stratégie et indicateurs](STRATEGIE_FORGE.md#soc)

### SOC.1 Documents et commandes

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SOC-11 | Suite | — | Inventorier schémas, identités et versions prises en charge | Chaque format annonce son lecteur et une version inconnue est refusée avant modification. | Vérifié |
| SOC-12 | Suite | SOC-11 | Vérifier validation, aperçu, révision, inverse et audit des commandes communes | Une commande rejouée ou périmée ne produit pas de seconde modification. | Vérifié |
| SOC-13 | Suite | SOC-12 | Isoler données persistantes, simulation et représentation graphique | Le même document se rouvre sans dépendre de la session graphique qui l’a produit. | Vérifié |
| SOC-14 | Suite | SOC-13 | Vérifier migrations aller et retour prévues entre modules | Les valeurs prises en charge survivent et une perte potentielle est annoncée avant écriture. | Vérifié |

### SOC.2 Extensions et passerelles

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SOC-21 | Suite | SOC-11 | Déclarer capacités, dépendances et limites de chaque extension | Une demande non déclarée est refusée sans accès arbitraire au système. | Vérifié |
| SOC-22 | Suite | SOC-21 | Isoler les importeurs historiques du fonctionnement normal | Un projet neuf démarre sans les anciens outils et les éléments incompatibles sont listés. | Vérifié |
| SOC-23 | Suite | SOC-22 | Rejouer les transitions et migrations de la passerelle Aurora | Une sauvegarde antérieure migre sur copie et les écarts avec le parcours de référence restent identifiés. | Vérifié |
| SOC-24 | Suite | SOC-23 | Recenser les règles et scripts historiques encore non couverts | Chaque comportement est reproduit, déclaré partiel ou explicitement exclu sur son scénario. | Vérifié |

### SOC.3 Dépendances et retraits

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| SOC-31 | Suite | — | Recenser les bibliothèques et leurs consommateurs réels | Chaque dépendance indique droits, entretien, taille, plateformes, risques et solutions de remplacement. | Vérifié |
| SOC-32 | Suite | SOC-31 | Reproduire une compilation sans les dépôts de référence | Les outils et le jeu se lancent sans fichiers externes implicites ni ressources exclues. | Vérifié |
| SOC-33 | Décision | SOC-32 SOC-14 | Regrouper les chemins redondants après comparaison des usages | L’ancien et le nouveau parcours donnent le même résultat et le retour arrière est démontré. | Vérifié |

<a id="qua"></a>
## QUA · Qualité, sécurité et performances

[Stratégie et indicateurs](STRATEGIE_FORGE.md#qua)

### QUA.1 Campagne de vérification

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| QUA-11 | Jalon actif | — | Fixer le candidat, les scénarios, les seuils et le périmètre des machines | Chaque essai désigne versions, entrées, profil, matériel, observateur et preuve attendue. | Vérifié |
| QUA-12 | Jalon actif | RES-36 LIV-14 QUA-32 | Rejouer indépendamment les onze scénarios réseau et les parcours humains | Chaque exigence identifie résultat, version, plateforme, écart et preuve consultable. | Reporté |
| QUA-13 | Jalon actif | QUA-12 | Revoir les réserves avec le propriétaire avant tout changement de jalon | Toute limite est corrigée et rejouée, reportée par décision ou laissée ouverte. | Reporté |
| QUA-14 | Suite | — | Faire créer et reprendre une aventure par un nouvel auteur sans assistance extérieure | Les appels à l’aide, erreurs et abandons sont enregistrés pour chaque étape manuelle et assistée. | Vérifié |

### QUA.2 Protection et erreurs

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| QUA-21 | Jalon actif | QUA-11 | Vérifier les permissions, les données partagées et les entrées invalides | Les refus n’altèrent ni partie ni projet et les diagnostics masquent les secrets. | Vérifié |
| QUA-22 | Suite | QUA-21 | Revoir les correctifs et les risques acceptés sur la version concernée | Chaque réserve conserve sa date, sa portée et son motif de réexamen. | Vérifié |
| QUA-23 | Suite | QUA-22 | Séparer les preuves privées des extraits destinés au site | La vue publique ne contient ni accès, ni fichiers locaux, ni contenu privé de jeu. | Vérifié |
| QUA-24 | Suite | QUA-23 | Relier un signalement de joueur à un essai reproductible | Un autre vérificateur retrouve le défaut et confirme sa correction sur la version identifiée. | Vérifié |

### QUA.3 Mesures et reproductibilité

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| QUA-31 | Jalon actif | QUA-11 | Prévoir l’espace des essais, les données communes et la conservation des résultats | Les essais restent reproductibles avec un bilan des volumes temporaires et résiduels. | Vérifié |
| QUA-32 | Jalon actif | QUA-31 RES-33 | Comparer mesures avant et après correction sur le même trajet | Chaque écart indique dispersion, fréquence, conditions, limite et résultat du nouvel essai. | Vérifié |
| QUA-33 | Suite | QUA-32 | Vérifier la restauration d’un kit et de ses données de référence | Le kit restauré reproduit un parcours positif et un refus sur les mêmes entrées. | Vérifié |
| QUA-34 | Décision | QUA-33 | Supprimer un contrôle redondant après comparaison des défauts détectés | Le contrôle conservé échoue sur les mêmes régressions et protège le même périmètre. | Vérifié |

<a id="ref"></a>
## REF · Jeux de référence et indépendance

[Stratégie et indicateurs](STRATEGIE_FORGE.md#ref)

### REF.1 Inventaire des capacités

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| REF-11 | Décision | — | Recenser les parcours, outils, contenus et adaptateurs de Tidewater | Chaque élément indique son responsable, ses utilisateurs, ses droits et la preuve manquante. | Vérifié |
| REF-12 | Décision | REF-11 | Distinguer réglage propre au jeu et comportement réutilisable | Chaque capacité commune désigne ses paramètres et un exemple dans un autre univers. | Vérifié |
| REF-13 | Décision | REF-12 | Raccorder les capacités communes au moteur sans dépendance au jeu témoin | Le comportement fonctionne avec des noms, ressources et chemins différents. | Vérifié |
| REF-14 | Décision | REF-13 | Exposer chaque réglage dans les outils génériques du Studio | Un auteur peut créer, modifier, enregistrer et rouvrir sans intervention dans les fichiers. | Vérifié |

### REF.2 Reproduction de Tidewater

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| REF-21 | Décision | REF-14 | Reconstituer zones, personnages, règles et quêtes depuis le Studio | Chaque intervention extérieure encore nécessaire est localisée et empêche de valider la capacité. | Vérifié |
| REF-22 | Décision | REF-21 | Comparer le jeu modifié et exporté au parcours de référence | Les différences de comportement, image, cadence et sauvegarde sont mesurées à conditions égales. | Vérifié |
| REF-23 | Décision | REF-22 | Vérifier une seconde retouche après installation et reprise | Le nouvel export prend en compte la modification et préserve les parties compatibles. | Vérifié |

### REF.3 Second jeu indépendant

| Action | Portée | Après | Travail | Résultat à vérifier | Suivi |
| --- | --- | --- | --- | --- | --- |
| REF-31 | Décision | REF-14 | Composer un autre univers avec règles, ressources et identité propres | Un second auteur reproduit les capacités communes sans emprunter les contenus du premier. | Vérifié |
| REF-32 | Décision | REF-31 REF-23 | Installer séparément les deux jeux sur un poste sans sources ni projets témoins | Chaque lanceur utilise son identité et chaque partie reprend sans charger les fichiers de l’autre jeu. | Vérifié |
| REF-33 | Décision | REF-32 | Établir le bilan par capacité et retirer les anciens accès approuvés | Les deux jeux passent les mêmes contrôles après retrait et la restauration reste possible. | Vérifié |

## Démarrage du niveau 4 — 12 décembre 2026

QUA-11 et UX-24 : lancement demandé en GPT‑6.3‑Astra / Max. Les 46 autres fiches restent en file selon leurs prérequis, sans verdict ni modification du périmètre de Gate 8. Référence source : Rust, 821c47c2ae31894365dff3133ad0176285c422a9, avec changements locaux. Le candidat installé est à épingler par QUA-11. Reçu de coordination : [lancement](../../Preuves-et-analyses/gate8/coordination/niveau4-20261212-1920/LANCEMENT.md).

12 décembre 2026 à 19:32 UTC — UX-24 : simulation Windows/Edge du checkout Rust 821c47c2 (empreintes locales relevées), 55 parcours aux cinq formats ; pertes de focus et d’adresse constatées sur le banc. Le jeu Windows installé 1.2.4 n’est pas qualifié, en attente d’un profil isolé. Preuve : [rapport UX-24](../../Preuves-et-analyses/gate8/UX-24/ux24-20261212T1924Z-7cae6/RAPPORT.md). Aucun correctif intégré ; rejeu indépendant du cas installé restant.

12 décembre 2026 à 19:32 UTC — QUA-11 : préparation vérifiée indépendamment sur Windows, installation privée 1.2.4 révision 2 et checkout Rust 821c47c2 distincts. [Manifeste](../../Preuves-et-analyses/gate8/QUA-11/20261212T192420Z-w124-g8-6cd8/manifest.json) et [revue de départ indépendante](../../Preuves-et-analyses/gate8/coordination/niveau4-20261212-1920/REVUE-DEPART.md). Le statut concerne la préparation uniquement : seuils exploratoires, ni qualification multijoueur ni décision propriétaire.

12 décembre 2026 à 19:37 UTC — QUA-21/QUA-31 : contrôles partiels Windows pour la campagne 1.2.4, checkout Rust 821c47c2 et bancs explicitement distincts. [QUA-21](../../Preuves-et-analyses/gate8/QUA-21/20261212T193144Z-qu21-ac440/RAPPORT.md) : 17 contrôles hors ligne réussis ; administration installée non exécutée. [QUA-31](../../Preuves-et-analyses/gate8/QUA-31/20261212T193300Z-W124-257b/RAPPORT.md) : budget vérifié par rejeu indépendant, extrait du runtime installé à mesurer avant qualification. Pas de levée des dépendances.

12 décembre 2026 à 19:42 UTC — RES-11 : copie Windows privée 1.2.4 installée dans deux racines jetables (tête révision 1, SHA runtime identique) et [lancement épinglé](../../Preuves-et-analyses/gate8/RES-11/20261212T193136Z-trajet-e39b/plan-lancement.json). [Trajet documenté](../../Preuves-et-analyses/gate8/RES-11/20261212T193136Z-trajet-e39b/PARCOURS.md), aucun jeu démarré ; Tidewater n’a pas de passage interzone, le module secondaire en a un mais aucune rencontre ennemie et n’est pas interchangeable. Fenêtre de jeu à ouvrir pour l’essai partiel, aucune dépendance levée.

12 décembre 2026 à 19:54 UTC — UX-24 / RES-11 : [essai Windows sur la copie](../../Preuves-et-analyses\gate8\RES-11\20261212T193136Z-trajet-e39b\essai-visuel-20261212/VISUEL.json). Échec natif d’ouverture du lanceur (unknown path), cause non isolée. Avec le runtime épinglé démarré directement, dialogue, acceptation d’une quête, sauvegarde puis reprise effective après relance. Ni parcours complet ni multijoueur qualifié. Aucun changement de code ni du profil d’origine.

## Suivi du 23 décembre 2026 — reprise de la suite

La liste du jalon actif compte 48 lignes : 42 résultats qualifiés localement dans le périmètre réduit convenu et deux préparations vérifiées. Les résultats « Vérifié » de ce jalon renvoient à leur portée locale et aux réserves détaillées dans [le registre Gate 8](../../Preuves-et-analyses/gate8/coordination/niveau4-20261212-1920/registre.json) et [le suivi de reprise](../../Preuves-et-analyses/gate8/coordination/niveau4-20261212-1920/REPRISE-20261222.md). Le propriétaire place LIV-13, RES-32, QUA-12 et QUA-13 en attente du deuxième PC et des accès Internet indépendants nécessaires. Le verdict de Gate 8 reste ouvert, toute clôture générale nécessite les preuves et la décision correspondantes.

Le 26 décembre, [IA-34](../../Preuves-et-analyses/suite/IA-34/20261226-cles/RAPPORT.md) est vérifié. Forge résout les clés des nouveaux ajouts. La proposition réelle de Gate 6 reproduit la requête historique sur la base reconstruite et son rejeu sur la tête finale est refusé. 44 tests CPU distincts et rejeu indépendant. Pour QUA-34, le contrôle indépendant confirme que seul orpmod-inspect refuse le module altéré à taille constante, puis les deux lecteurs acceptent la copie restaurée.

Le 26 décembre, [RPG-14](../../Preuves-et-analyses/suite/RPG-14/20261226-profils/RAPPORT.md) reste ouvert. Les deux modules distincts ont le même profil. La variation entre révisions ne suffit pas à isoler l’effet des réglages. [REF-11 et REF-12](GATE9_TIDEWATER_PREPARATION.md) recensent 27 familles de capacités. Les droits par fichier et les contraintes de la jetée, des poissons et des notices restent à traiter. [REC-31](../../Preuves-et-analyses/suite/REC-31/20261226-memoire/RAPPORT.md) confirme après rejeu indépendant que seuls les témoins directs changent d’opinion. La confidentialité des faits privés et l’oubli restent ouverts. [QUA-34](../../Preuves-et-analyses/suite/QUA-34/20261226-comparaison/RAPPORT.md) conserve les trois contrôles. Les défauts détectés diffèrent, aucun retrait justifié.

Le 26 décembre, [RES-37](../../Preuves-et-analyses/suite/RES-37/20261226-etude/RAPPORT.md) est vérifié au titre de l’étude. Rejeu indépendant du serveur et des 13 cas simulés, dont le secret ajouté et la réponse périmée. Retenir les variantes approuvées par l’auteur et le texte local. Aucun fournisseur activé. [RPG-25](../../Preuves-et-analyses/suite/RPG-25/20261226-pause/RAPPORT.md) reste ouvert après rejeu du témoin temporel, en attente de RPG-22 et de la comparaison effective avec pause.

Le 26 décembre, reprise avec trois sous-agents GPT-6.1 Terra en réflexion élevée, OpenCode suspendu. [IA-32 et IA-35](../../Preuves-et-analyses/suite/IA-32/20261226-transitions/RAPPORT.md) refusent les effets de quête contradictoires avant application. [RPG-14](../../Preuves-et-analyses/suite/RPG-14/20261226-profils/RAPPORT.md) compare deux profils depuis les archives préparées pour export. [RPG-34](../../Preuves-et-analyses/suite/RPG-34/20261226-profils/RAPPORT.md) confirme les soldes et les refus de capacité après reprise. [RPG-22](../../Preuves-et-analyses/suite/RPG-22/20261226-rejeu-cpu/RAPPORT.md) distingue réaction de faction et fuite devant le danger. [RPG-25](../../Preuves-et-analyses/suite/RPG-25/20261226-comparaison/RAPPORT.md) compare une même attaque après suspension ou progression du temps. Aucun changement de verdict ni activation de la pause.

Le 26 décembre, [SOC-33](../../Preuves-et-analyses/suite/SOC-33/20261226-lecteurs/RAPPORT.md) est vérifié pour le choix partagé du lecteur de terrain et de zone, avec quatre cas avant/après et restauration des archives. [IA-14](../../Preuves-et-analyses/suite/IA-14/20261226-archive/RAPPORT.md) est vérifié pour la comparaison du corps historique avec le simulateur hors ligne. Les deux contrôles décisifs ont été rejoués indépendamment par Terra. [IA-15](../../Preuves-et-analyses/suite/IA-15/20261226-reprise/RAPPORT.md) confirme la relecture en mémoire, sans établir la restauration du fichier. [SIM-13](../../Preuves-et-analyses/suite/SIM-13/20261226-reexamen/RAPPORT.md) reste ouvert pour la comparaison entre solutions de navigation.

Le 27 décembre 2026, essais natifs avec Terra en réflexion élevée et serveur IA arrêté. [MOT-31](../../Preuves-et-analyses/suite/MOT-31/20261227-profils/RAPPORT.md) couvre les quatre profils en marche et à l’arrêt en 1080p. [MOT-21](../../Preuves-et-analyses/suite/MOT-21/20261227-trajet/RAPPORT.md) localise le ralentissement Ultra en fin de parcours. [MOT-24](../../Preuves-et-analyses/suite/MOT-24/20261227-eau/RAPPORT.md) documente neuf vues de l’eau. Les trois actions restent en revue. La comparaison Studio et export de MOT-11, les mesures par secteur et le coût isolé des effets restent à compléter.

Le 27 décembre, [MOT-11](../../Preuves-et-analyses/suite/MOT-11/20261227-preparation/RAPPORT.md) a identifié une divergence de révision entre l’export historique et le projet auteur. [MOT-13](../../Preuves-et-analyses/suite/MOT-13/20261226-human-bridge/REVUE-VISUELLE-CODEX.md) complète la comparaison du pont par une inspection visuelle indépendante de Terra. [MOT-24](../../Preuves-et-analyses/suite/MOT-24/20261227-couts/RAPPORT.md) mesure les profils Low et High d’eau et d’ombres à horloge figée. [MOT-12 et MOT-32](../../Preuves-et-analyses/suite/MOT-32/20261227-rapprochement/RAPPORT.md) documentent les temps cumulés de préchauffage. Les essais restent en revue.

Le 27 décembre, [MOT-11](../../Preuves-et-analyses/suite/MOT-11/20261227-synchronisation/RAPPORT.md) confirme sur Tidewater la même révision, deux matrices de caméra identiques, le 1080p et l’heure solaire de 17 h 45. L’écart d’éclairage persiste après préparation de l’environnement et désactivation de l’éclairage de travail. Comparaison en mouvement et attribution des écarts encore ouvertes.

La revue Terra de MOT-11 confirme les deux états de la case d’éclairage et son rétablissement. La végétation a bougé entre les prises. L’état réel des lumières du moteur et l’exposition restent à mesurer. [Détail de la contre-épreuve](../../Preuves-et-analyses/suite/MOT-11/20261227-synchronisation/RAPPORT.md)

Le 27 décembre 2026, le propriétaire autorise les modifications nécessaires aux travaux retenus de la campagne, y compris les extensions structurelles rétrocompatibles. [AGENTS.md](../../AGENTS.md#autonomie-et-portée-de-la-demande) précise la portée et la conservation des données. OpenCode reste en pause, les travaux se poursuivent avec Terra en réflexion élevée. Les quatre reports et la préparation de la Gate 9 sont maintenus. Cette décision ne change aucun verdict.

Le 27 décembre 2026, à la demande du propriétaire, les essais graphiques sur ce poste ciblent désormais la Radeon RX 7800 XT pour que le serveur IA puisse conserver la RTX 4080. Le [précontrôle graphique](../../scripts/Get-ForgeTestAdapter.ps1) s’applique aux seuls processus de test. Les séries antérieures gardent leur matériel d’origine. Toute comparaison de performances entre révisions reprend la même carte, le même parcours et les mêmes réglages.

Le 27 décembre, sur la base Rust `567b7d9e` modifiée, les [essais du gué](../../Preuves-et-analyses/suite/MON-23/20261227-passages/RAPPORT.md) confirment un aller-retour et un refus sans altération de la sauvegarde. La boucle suivante a révélé deux défauts de reprise. La [lisibilité du moulin](../../Preuves-et-analyses/suite/ART-11/20261227-zone/RAPPORT.md) est mesurée aux trois résolutions après correction. La [comparaison du jeu et du Studio](../../Preuves-et-analyses/suite/MOT-11/20261227-synchronisation/RAPPORT.md) reste refusée sur A1 en raison de la dérive de caméra et d’une vue 4K masquée. Les essais de développement ne qualifient pas le lanceur installé.

Le 27 décembre, [REF-13 à REF-33](GATE9_TIDEWATER_PREPARATION.md#préparation-des-transferts-et-des-essais-entre-deux-jeux) précisent pour les 27 familles les commandes repérées, les essais d’indépendance et les contre-épreuves de reprise. Aucune exécution de Gate 9, aucun retrait. La preuve par famille et les droits des ressources du second jeu restent à établir.

Le 27 décembre 2026, Codex et Terra High vérifient [BIB-33](../../Preuves-et-analyses/suite/BIB-33/20261227-compteurs/RAPPORT.md) sous Windows x64, base Rust `821c47c2` modifiée. Le relevé du 16 décembre compte une tâche confirmée de plus que celui du 12, pour 2 152 objets complets. Dans la révision relue, aucun de ces objets ne réunit les preuves exigées pour le jeu ou le partage. Les 14 138 identifiants lus dans Studio correspondent exactement aux registres. Les essais de pertinence et d’indexation restent distincts.

Le 27 décembre 2026, Codex et Terra High rejouent les onze [scénarios du village de REC-31 à REC-37](../../Preuves-et-analyses/suite/REC-31/20261227-village/RAPPORT.md) sur Windows x64, base Rust `821c47c2` modifiée. Les témoins, l’oubli, les secrets et les bilans sur trois jours concordent après réouverture. Les propositions de texte sont simulées. L’utilisation dans Studio, les délais réels et l’appréciation de joueurs restent à vérifier.

Le 27 décembre 2026, [BIB-23 et BIB-32](../../Preuves-et-analyses/suite/BIB-32/20261227-index/RAPPORT.md) comparent les deux services natifs sur 14 138 fiches. Sur dix cibles prédéfinies, le classement place huit cibles dans les cinq premiers résultats par mots-clés et dix en hybride après correction. La requête sans réponse reste vide. La vérification du transport MCP et la reprise d’une indexation interrompue sont distinctes. Aucun changement de fiche ou de publication.

Le 27 décembre 2026, sur Windows x64, base Rust `821c47c2` modifiée, le [banc de reprise BIB-31 et BIB-32](../../Preuves-et-analyses/suite/BIB-31/20261227-reprise/RAPPORT.md) retrouve la révision antérieure malgré l’interruption réelle de l’activation et le lot préparé passe une seule fois. La lecture par mots-clés et la lecture hybride retrouvent les bonnes fiches actives aux six étapes. Sur [BIB-34](../../Preuves-et-analyses/suite/BIB-34/20261227-etude/RAPPORT.md), le rejeu indépendant confirme les empreintes des deux scènes et l’absence de gain supplémentaire sur les données courantes. Ni nouveau modèle dans le Vault ni retrait d’original.

Le contrôle des 14 138 fiches et des vignettes a révélé un JPEG valide refusé par le lecteur PNG de Studio. Le [rejeu exhaustif](../../Preuves-et-analyses/suite/BIB-32/20261227-index/RAPPORT.md#vérification-des-fiches-et-des-vignettes) passe après correction, avec 28 cas réussis dont deux sur le Vault réel. Un second agent confirme les rangs de recherche. Les données du Vault sont conservées.

Le 27 décembre 2026, [MOT-12](../../Preuves-et-analyses/suite/MOT-12/20261227-profils/RAPPORT.md) distingue l’attente initiale, les cinq passages et les effets remplacés. Dix essais moteur sur processeur et leur rejeu indépendant confirment qu’une erreur de shader reste bloquante. Les deux passages graphiques mesurés restent à faire.

Le 27 décembre 2026, Codex et Terra High vérifient [SIM-13](../../Preuves-et-analyses/suite/SIM-13/20261227-requetes/RAPPORT.md) sous Windows x64, base Rust `821c47c2` modifiée. Les deux recherches sur une même tuile concordent sur 140 560 trajets et 20 080 refus. Le détail distingue longueur proposée, temps, mémoire et contrôles physiques. Landmass est conservé.

Le 27 décembre 2026, sur la base Rust `821c47c2` modifiée sous Windows x64, Codex et Terra High vérifient [QUA-34](../../Preuves-et-analyses/suite/QUA-34/20261227-lecture/RAPPORT.md). Le chargeur conserve la zone déjà contrôlée. Les mêmes sept anomalies sont refusées avant et après retrait de la seconde lecture. La restauration et les deux formats compacts passent. Les contrôles de livraison distincts restent actifs.

Sur la même base, les [essais du module indépendant](../../Preuves-et-analyses/suite/REC-21/20261227-export/RAPPORT.md) couvrent l’équipement, les prix, la fin de scène et la mémoire d’un habitant dans un paquet rouvert sans le dossier auteur. La [lecture audio](../../Preuves-et-analyses/suite/ART-31/20261227-pistes/RAPPORT.md) a été éprouvée sous Windows sur une piste silencieuse. Les réglages enrichis [exigent l’API 19](../ADR/ADR-0088-compatibilite-archives-jeu.md), y compris dans l’historique. Les contrôles en jeu, dans Studio et les avis humains restent séparés de ces essais.

Le 27 décembre, même base Rust modifiée sous Windows x64, Codex et Terra High ont rejoué les scénarios du [port et du col](../../Preuves-et-analyses/suite/REC-21/20261227-export/RAPPORT.md#deux-économies-et-deux-profils-de-dégâts). Les ventes, refus, dégâts et reprises restent propres à chaque module. Les [matières et l’ambiance](../../Preuves-et-analyses/suite/ART-11/20261227-zone/RAPPORT.md) passent deux groupes de treize contrôles moteur et le transport en paquet. Les fiches RPG-12, RPG-14, RPG-34, REC-21, ART-11 et ART-12 restent en revue jusqu’aux parcours dans Studio et le jeu installé.

Les contrôles de [reprise de Studio](../../Preuves-et-analyses/suite/STU-12/20261227-reprise/RAPPORT.md), des [profils de fournisseur](../../Preuves-et-analyses/suite/IA-15/20261227-profils/RAPPORT.md), des [aides locales](../../Preuves-et-analyses/suite/IA-32/20261227-controle-local/RAPPORT.md) et de la [bibliothèque](../../Preuves-et-analyses/suite/BIB-22-34/20261227-bibliotheque/RAPPORT.md) sont distingués des recettes finales. Le [contrôle des portes et fenêtres](../../Preuves-et-analyses/suite/BIB-13/20261227-portes/RAPPORT.md) conserve les réserves sur les pivots, le passage physique et les droits. Aucune conversion ou publication n’a été relancée.

Le 27 décembre 2026, Codex et Terra High vérifient trois résultats sur la base Rust `821c47c2` modifiée, sous Windows x64. [BIB-31](../../Preuves-et-analyses/suite/BIB-31/20261227-reprise/RAPPORT.md) conserve la dernière révision lisible en cas de refus et reprend le même lot sans doublon sur le banc local. Les objets dépourvus de preuves restent exclus de la qualification de placement. [BIB-32](../../Preuves-et-analyses/suite/BIB-32/20261227-index/RAPPORT.md) couvre les 14 138 fiches actives, la récupération d’une indexation incomplète et les recherches après ajout, retouche et retrait sur banc. [BIB-34](../../Preuves-et-analyses/suite/BIB-34/20261227-etude/RAPPORT.md) conclut à la conservation du modèle déjà partagé après inventaire, six ouvertures natives et mesure de la restauration. Le rejeu indépendant confirme les résultats. Aucune conversion ni publication de modèle réel, aucun retrait. BIB-16 et le transport MCP de BIB-23 gardent leurs propres contrôles.

Le 27 décembre 2026, [BIB-13 à BIB-16](../../Preuves-et-analyses/suite/BIB-13/20261227-portes/RAPPORT.md#essai-des-battants-et-du-verrou) restent en revue. Les deux portes fermées arrêtent la capsule. Le portail en fer bloque aussi à 90° avec les pivots d’origine ou un verrou fixe. Huit balayages dans Parry confirment les mesures sur les triangles. La pose en scène et le comportement dans le jeu restent à vérifier. Les deux branches de [IA-37](../../Preuves-et-analyses/suite/IA-37/20261227-rejeu/RAPPORT.md) et de [IA-38](../../Preuves-et-analyses/suite/IA-38/20261227-rejeu/RAPPORT.md) reproduisent les sauvegardes attendues avec les bibliothèques du 27 décembre. Le trajet physique et la reprise par un autre auteur restent ouverts.

Le 27 décembre 2026, [MON-22, MON-23 et MON-34](../../Preuves-et-analyses/suite/MON-23/20261227-passages/RAPPORT.md#export-et-installation-privés-des-deux-jeux-du-gué) restent en revue. Les commandes natives du Studio ont produit deux jeux privés du gué. Les deux installations temporaires, leurs cartes et quatre plans de trajet ont été contrôlés indépendamment. Les tests physiques sur ces paquets admettent l’arrivée libre et refusent l’arrivée occupée. Le parcours dans l’interface et le jeu reste à vérifier.

Le 27 décembre 2026, Codex et Terra High vérifient [STU-31](../../Preuves-et-analyses/suite/STU-31/20261223-reprise/RAPPORT.md#conclusion-du-rejeu-indépendant-du-27-décembre-2026) sous Windows x64 avec le Studio A1 issu de `567b7d9e` modifié. Deux interruptions sur deux onglets préservent les textes. Les sessions suivantes annulent et rétablissent le dialogue sans doubler une commande ni perdre la quête. Le refus du brouillon tronqué laisse le voisin récupérable. Les deux cas ont été rejoués indépendamment et les captures inspectées aux trois résolutions.

Le 27 décembre 2026, Codex et Terra High vérifient [IA-15](../../Preuves-et-analyses/suite/IA-15/20261227-profils/RAPPORT.md#conclusion-sur-les-réglages-et-le-retour-au-travail-manuel) sur le Studio A1 sous Windows x64, base `567b7d9e` modifiée. Le retour au premier service après migration, le refus d’un modèle absent et la coupure de la réponse du deuxième service préservent les réglages. Le second serveur de test ne reçoit aucune autorisation du premier. Le parcours local reste disponible sans fournisseur.

Le 27 décembre 2026 en UTC, le [jeu du moulin](../../Preuves-et-analyses/suite/MON-23/20261227-passages/RAPPORT.md#étage-du-moulin-et-reprise-intérieure) a repris la partie à l’étage, retrouvé son orientation puis regagné le camp. Les deux arrivées encombrées conservent leur point de sauvegarde. Un [projet vierge créé et rouvert dans Studio](../../Preuves-et-analyses/suite/STU-35/20261223-decision/RAPPORT.md#projet-créé-dans-le-studio) retrouve ses huit outils. MON-22, MON-23 et STU-35 restent en revue pour le deuxième gabarit et la convergence des commandes de la fenêtre secondaire.

Le 28 décembre, [RPG-14](../../Preuves-et-analyses/suite/RPG-14/20261226-profils/RAPPORT.md) est vérifié sur deux marchés privés. Une partie V10 conserve ses réglages et son état, la V11 applique les valeurs éditées puis rouvertes dans le Studio. Sur le même choc de 20 J en mémoire, le moteur enlève 20, puis 10, puis 20 points de vie. Terra High a reproduit la comparaison. Les lanceurs ont rouvert les deux parties et le retour au port aux trois résolutions, sans nouvelle commande ni modification des sauvegardes.

Le 28 décembre, [IA-32](../../Preuves-et-analyses/suite/IA-32/20261227-controle-local/RAPPORT.md) est vérifiée. Le Studio répare une seule condition imbriquée et conserve les dialogues, les deux autres solutions et la quête voisine. Les trois parcours du module réexporté ont chacun été joués et repris sur la Radeon. La troisième solution a également été retrouvée par le bouton Reprendre du lanceur privé.

Le 28 décembre, [REC-21](../../Preuves-et-analyses/suite/REC-21/20261227-export/RAPPORT.md) est vérifiée. Le port et le col conservent une seule annonce après un saut dans chacun des deux segments ou une fin naturelle. Un saut demandé après l’effet est refusé dans les deux jeux. La reprise par chaque lanceur retrouve la caméra libre, le contrôle du personnage et l’équipement du profil.

Le 28 décembre, RPG-34 passe à « Vérifié ». Dans [les deux marchés](../../Preuves-et-analyses/suite/RPG-12-34/20261227-cooperation/RAPPORT.md), le port refuse 9 écus et accepte 4, le col refuse 4 et accepte 9. Au retour au port, les prix et les soldes initiaux du scénario se reproduisent. La reprise conserve un seul achat. Les deux installations s’ouvrent depuis leurs lanceurs et la limite de capacité est contrôlée séparément sur les commandes du jeu.

Le 28 décembre, RPG-12 passe à « Vérifié » sur [les deux jeux installés](../../Preuves-et-analyses/suite/RPG-12-34/20261227-cooperation/RAPPORT.md). La protection passe de 7 à 16, puis à 10 sans manteau et à 1 après expiration. Le moteur a relu douze sauvegardes. Une répétition rend le reçu original, une nouvelle demande à emplacement vide est refusée et la sauvegarde reste inchangée. Les deux lanceurs reprennent la partie. Le contrôle distinct de l’affichage du bonus sans vêtement sera rejoué sur le prochain jeu privé.

Le 28 décembre, REC-31 passe à « Vérifié ». Dans [les deux villages installés](../../Preuves-et-analyses/suite/REC-31/20261227-village/RAPPORT.md), le témoin conserve le souvenir de la restitution. Seule la version partageable arrive à la seconde habitante après le délai prévu. En l’absence de témoin, personne n’apprend le retrait. La reprise conserve ces différences jusqu’à l’oubli.

Le 28 décembre, [IA-35](../../Preuves-et-analyses/suite/IA-35/20261227-ecarts/RAPPORT.md) est vérifiée. Le diagnostic en lecture seule distingue porte hors de portée, destination absente et double récompense. Les commandes de correction et le témoin ont été rejoués. Après retouche dans le Studio, les trois solutions arrivent dans la Cour et se rechargent. Sur la branche accord, une contre-lecture indépendante confirme l’arrêt à la porte fermée puis sa traversée à pied après ouverture.

Le 28 décembre 2026, [RPG-22](../../Preuves-et-analyses/suite/RPG-22/20261223-reprise/RAPPORT.md) distingue le témoin direct du témoin masqué et retrouve sa patrouille à la reprise, y compris sur une marche avec le moteur corrigé. L’étude [RPG-25](../../Preuves-et-analyses/suite/RPG-25/20261226-comparaison/RAPPORT.md) compare les effets du temps sur la protection et le coût de l’attaque en solo et en coopération. Elle laisse la pause facultative désactivée. Le serveur conserve l’autorité sur le temps.

Le 28 décembre 2026, [MON-22](../../Preuves-et-analyses/suite/MON-22/20261226-gabarits/RAPPORT.md) identifie le linteau bloquant aux trois résolutions et vérifie le passage lorsque la hauteur le permet. [MON-23](../../Preuves-et-analyses/suite/MON-23/20261227-passages/RAPPORT.md) couvre le retour du moulin, la reprise à l’étage, le cap et le refus d’une arrivée occupée. [MON-34](../../Preuves-et-analyses/suite/MON-34/20261223-traversee/RAPPORT.md) retrouve les mêmes positions et déclencheurs après annulation de la retouche de rive, réouverture et reconstruction du cache de contrôle du module. Les preuves distinguent le jeu installé et les vérifications complémentaires du moteur de qualification.

Le 28 décembre 2026, Codex et Terra High vérifient sur Windows x64, base Rust `567b7d9e` modifiée, [SIM-21](../../Preuves-et-analyses/suite/SIM-21/20261228-suivi/RAPPORT.md) et [SIM-22](../../Preuves-et-analyses/suite/SIM-22/20261223-perception/RAPPORT.md). Les quatre gabarits distinguent les passages accessibles des attentes par manque de hauteur ou de largeur. La Radeon RX 7800 XT confirme les déplacements et les reprises du jeu installé. Le moteur de qualification précise les motifs. Sur la patrouille, le retour après 1,167 s maintient la poursuite et le retour après 3,767 s exige une nouvelle acquisition. Le témoin masqué ne voit jamais à travers le mur.

Le 28 décembre 2026, Codex et Terra High vérifient [ART-11](../../Preuves-et-analyses/suite/ART-11/20261227-zone/RAPPORT.md) sur la base Rust `567b7d9e` modifiée, Windows x64 et Radeon RX 7800 XT. Le Studio conserve les matériaux du même bâtiment dans deux projets distincts. Leurs exports autonomes gardent chacun leur palette aux trois résolutions. Le propriétaire confirme à la vue des deux façades que la différence est nette.

Le 28 décembre 2026, Codex et Terra High vérifient l’étude [MOT-11](../../Preuves-et-analyses/suite/MOT-11/20261227-synchronisation/RAPPORT.md) sur le candidat privé A3, base Rust `567b7d9e` modifiée, Windows x64, Radeon RX 7800 XT. Les caméras concordent sur 18 paires de vues du jeu et du Studio en 1080p, 1440p et 4K. Le Studio a rejoué 87 positions. Les ombres de contact et la brume diffèrent. Sans brume, l’écart moyen sur le relief boisé passe de 36,53 à 2,16 sur 255. La trajectoire de rive varie encore de 1,94 mm entre résolutions et la projection perd son état prêt durant deux images par parcours au marché. Le verdict porte sur le diagnostic seul.

Le 28 décembre 2026, Codex et Terra High vérifient [MOT-12](../../Preuves-et-analyses/suite/MOT-12/20261228-radeon/RAPPORT.md) sur la Radeon RX 7800 XT. Le bandeau natif affiche les cinq limites du profil High adapté avec les caractères français corrigés. Les captures en 1080p, 1440p, 4K et en marche montrent la scène. Les deux passages fixes en 1080p atteignent 123 pipelines prêts sur 123 en 31,735 puis 13,620 s de préparation sous charge variable. Onze tests réussissent, dont le refus de capture sur erreur de shader.

Le 28 décembre 2026, Codex et Terra High vérifient [MOT-13](../../Preuves-et-analyses/suite/MOT-13/20261228-capacites/RAPPORT.md) sur 18 paires de vues A3. Entre Vulkan et WebGPU, quatre plafonds et deux fonctions diffèrent à toutes les résolutions. Les ombres de contact sont désactivées dans le rendu d’édition. Le profil de l’aperçu module reste non confirmé. Les deux témoins WASM invalides sont refusés et 31 tests de qualité réussissent. La vérification porte sur l’inventaire des différences.

Le 28 décembre 2026, Codex et Terra High vérifient [MOT-21](../../Preuves-et-analyses/suite/MOT-21/20261228-secteurs/RAPPORT.md) sur trois traversées de la vallée en Ultra adapté, 1080p, Radeon RX 7800 XT. Sur 4 739 intervalles, la cellule (4, 0) jusqu’à Z = −192 m est la plus lente en marche pour la moyenne et le p95 à chaque passage. La passe opaque y est plus longue. Les temps fixes, la mémoire résidente du processus, les allocations graphiques et les primitives sont distingués. Le compteur global d’appels de dessin reste indisponible.

Le 28 décembre 2026, [MOT-22](../../Preuves-et-analyses/suite/MOT-22/20261228-trajets/RAPPORT.md) vérifié sur trois allers-retours en jeu privé A3, Radeon RX 7800 XT en 1080p. Six arrêts sans trou visible et cache borné, 169 cellules au premier et au dernier retour. Les suspensions en mouvement et la troncature du journal détaillé restent documentées.

Le 28 décembre 2026, [MOT-23](../../Preuves-et-analyses/suite/MOT-23/20261228-rendu/RAPPORT.md) vérifié sur Radeon avec rejeu indépendant. Le regroupement puis le retour au détail conservent les 186 898 pixels du masque et le contact Rapier. La végétation varie sur le trajet A3. Les maisons à vitres transparentes restent au détail, sans estimation du nombre global d’appels de dessin.

Le 28 décembre 2026, [MOT-24](../../Preuves-et-analyses/suite/MOT-24/20261228-rive/RAPPORT.md) vérifié pour les compromis observés sur rivage et sous-bois. La détection des ombres incomplètes est corrigée et High est rétabli sans redémarrage. Les variantes isolées restent exploratoires et le volume expérimental sans qualification GPU. [MOT-31](../../Preuves-et-analyses/suite/MOT-31/20261228-marche/RAPPORT.md) et [MOT-32](../../Preuves-et-analyses/suite/MOT-32/20261228-chargement/RAPPORT.md) vérifiés pour la comparaison sur Radeon RX 7800 XT en 1080p. Les douze séries fournissent 36 fenêtres exploitables. Chaque trajet complet conserve 13 intervalles non prêts et un passage Ultra à froid atteint 688 ms. La préparation initiale est bornée par les observations de pipelines, sans durée de compilation isolée. Aucun verdict de fluidité continue ni de revue artistique.

Le 28 décembre 2026, [MOT-33](../../Preuves-et-analyses/suite/MOT-33/20261228-revue/RAPPORT.md) vérifié après revue à l’aveugle de Fred. Les quatre profils sont acceptables à l’arrêt et en marche sur le parcours soumis. La contre-lecture retrouve les 384 images, les huit vues fixes et les profils. Les intervalles non prêts restent chiffrés. [MOT-34](../../Preuves-et-analyses/suite/MOT-34/20261228-variantes/RAPPORT.md) était alors en revue en raison des différences entre les vues consommatrices.

Le 28 décembre, [ART-12](../../Preuves-et-analyses/suite/ART-12/20261228-ambiances/RAPPORT.md) et [ART-13](../../Preuves-et-analyses/suite/ART-13/20261228-porte/RAPPORT.md) sont vérifiés sur leurs critères de lisibilité. Fred confirme les quatre ambiances et reconnaît la porte ouverte de jour et de nuit sans couleur ni lecture du menu. Les 12 trajets et 72 captures relus sur Radeon confirment la suppression de la lampe neutre en présence d’une ambiance auteur. Les deux refus à distance conservent la porte fermée. Les quatre exports privés sont réinstallés et deux démarrages de jour passent par le lanceur. La traversée instrumentée est exécutée directement. Le démarrage de nuit via le lanceur reste non vérifié, le contrôle d’activité à taille fixe ayant arrêté l’essai avant le lancement du jeu. Aucun verdict de distribution. [ART-21](../../Preuves-et-analyses/suite/ART-21/20261228-profils/RAPPORT.md) reste en revue après correction des articulations ambiguës en solo et en coopératif. Les transitions du personnage réel restent à observer.

Le 28 décembre, la [contre-épreuve MOT-34](../../Preuves-et-analyses/suite/MOT-34/20261228-variantes/CADENCE.md) sur Radeon sans compilation concurrente ne reproduit plus le ralentissement à chaud en placement. Le p95 CPU passe de 5,46 à 5,34 ms sur 1 440 tours par clé. Les captures restent identiques et le cache conserve un seul pipeline. Les [premiers résultats](../../Preuves-et-analyses/suite/MOT-34/20261228-variantes/COMPARAISON.md) et les écarts sous charge restent documentés. Fred a approuvé la clôture de MOT-34 sur les 24 essais moteur hors écran pour les seules clés de cache redondantes. La cadence affichée dans le Studio et le jeu reste non qualifiée.

Le 28 décembre, [ART-21](../../Preuves-et-analyses/suite/ART-21/20261228-profils/RAPPORT.md) est vérifié sur la continuité de position lors de la marche, de la course, de l’arrêt et du demi-tour. Fred ne voit aucun saut gênant en [solo](../../Preuves-et-analyses/suite/ART-21/20261228-profils/Solo.html) ni sur les deux vues [en coopération](../../Preuves-et-analyses/suite/ART-21/20261228-profils/Duo.html). Le repli sans course préserve le centre en rotation. Le jeu privé lancé depuis son lanceur utilise le module Studio inchangé. Les [mesures des pieds](../../Preuves-et-analyses/suite/ART-21/20261228-profils/PIEDS.md) signalent un défaut de foulée et de pénétration du terrain, distinct de la continuité du corps. Le jeu livré contrôlé est solo, la comparaison à deux relève du pilote de qualification.

Le 28 décembre 2026, Fred valide la clôture fonctionnelle de [UX-32](../../Preuves-et-analyses/suite/UX-32/20261227-preferences/RAPPORT.md) et [UX-33](../../Preuves-et-analyses/suite/UX-33/20261227-preferences/RAPPORT.md) sur les essais du jeu installé. Les deux locuteurs restent identifiables après reprise sans son. Le remappage, le refus de conflit, la séparation des profils et le retour aux réglages initiaux sont vérifiés. La [relecture](../../Preuves-et-analyses/suite/UX-32/20261227-preferences/SYNTHESE-RELECTURE.md) relève quatre tests réussis. Les cas de traduction restent suivis dans UX-31.

Le 28 décembre 2026, Fred clôture [STU-35](../../Preuves-et-analyses/suite/STU-35/20261223-decision/RAPPORT.md) par maintien de tous les accès actuels. Les outils de carte, la recherche, l’inspecteur et les deux choix d’export restent disponibles. Aucun remplacement complet par profil n’est déclaré équivalent. Le rejeu du panneau Eau retrouve le défilement à 140 après rapatriement.

Le 28 décembre 2026, Fred clôture [UX-11 et UX-31](../../Preuves-et-analyses/suite/UX-11/20261228-lexique/RAPPORT.md) sur le lexique et les 105 clés communes au français et à l’anglais. La traduction exhaustive et une mesure identique dans les quatre parcours restent non établies.

Le 28 décembre 2026, [STU-12](../../Preuves-et-analyses/suite/STU-12/20261227-reprise/RAPPORT.md) vérifié dans le Studio courant. La création de deux projets homonymes, le déplacement de A, le refus de B et le rattachement de A préservent les deux versions durables et le brouillon de A. La contrelecture du reçu 1HG3Np confirme deux identités distinctes et les mêmes empreintes avant et après. Les captures antérieures couvrent les trois résolutions. Le rejeu fonctionnel au clavier n’a pas redimensionné les fenêtres.

Le 28 décembre 2026, Fred retire la lecture vocale des critères de validation UX, y compris pour les préférences et sous-titres. [UX-22](travaux/UX-22.md) est vérifié sur les [états en niveaux de gris](../../Preuves-et-analyses/suite/UX-22/20261226-accessibilite/RAPPORT.md), le [journal et le focus](../../Preuves-et-analyses/suite/UX-22/20261223-reprise/RAPPORT.md) et les [contrôles du lanceur](../../Preuves-et-analyses/suite/UX-11/20261228-lexique/RAPPORT.md). Aucun essai vocal n’est revendiqué.

Le 28 décembre 2026, [BIB-13](../../Preuves-et-analyses/suite/BIB-13/20261227-portes/RAPPORT.md) est vérifiée pour la géométrie des assemblages. Le portail dégage 2,744 m avec les axes latéraux retenus et le verrou entraîné. Le même portail reste obstrué avec le verrou fixe. Le montage est une hypothèse de contrôle sans modification du modèle. La qualification physique individuelle reste distincte.

Le 28 décembre 2026, [BIB-14](../../Preuves-et-analyses/suite/BIB-14/20261228-rendu/RAPPORT.md) et [BIB-15](../../Preuves-et-analyses/suite/BIB-15/20261228-rapprochement/RAPPORT.md) sont vérifiées sur les comportements génériques. La fenêtre A01 parcourt les quatre niveaux de détail sur Radeon hors écran et revient au même rendu. Les 32 écarts de référence sont détectés. Pour les contacts, les trajets existants du moulin et de la porte sont rapprochés du contrôle Rapier de la boîte pleine. Les contrôles Cargo du Studio WebAssembly et du jeu réussissent. Aucune certification individuelle des six modèles, nouvelle livraison ou qualification de famille au titre de BIB-16.

Le 28 décembre 2026, [IA-33](../../Preuves-et-analyses/suite/QUA-14/20261227-observation/RAPPORT.md) est vérifiée sur l’outil de mesure uniquement, selon la décision de Fred. La notation séparée masque auteur, ordre et mode. Aucun bénéfice utilisateur mesuré, QUA-14 reste ouverte. [REC-34](../../Preuves-et-analyses/suite/REC-34/20261228-reactions/RAPPORT.md) est vérifiée sur le parcours Studio de deux habitants et le rejeu hors ligne des propositions de réponse. Une réplique protégée et un fait secret résistent au renouvellement des propositions avant et après reprise.

Le 28 décembre 2026, Fred clôture [REC-32 et REC-33](../../Preuves-et-analyses/suite/REC-32-33/20261228-bilan/RAPPORT.md) sur la simulation et les parcours déjà vérifiés. Trois journées avec et sans interruption, pénurie et journée calme sans fournisseur sont reproductibles. Au banc, le coffre indépendant maintient la quête accessible même lorsque le stock disponible est épuisé. Les deux exports prouvent les métiers et les stocks. Leur journal vide ne démontre pas cette quête en jeu installé.

Le 28 décembre 2026, [BIB-16](../../Preuves-et-analyses/suite/BIB-16-22-23/20261228-bilan/RAPPORT.md) est vérifiée pour le contrôle de reprise par famille. Deux portes sans collision liée et quatre fenêtres sans placement qualifié restent bloquées, soit zéro sur six certifié jouable avant et après le contrôle. Le registre distingue les obstacles et refuse de valider une famille incomplète. Aucun lancement du lot suivant.

Le 28 décembre 2026, Fred clôture [IA-37 et IA-38](../../Preuves-et-analyses/suite/IA-36-38/20261227-rapprochement/RAPPORT.md) sur les deux fins du Relais des nuages. Les sauvegardes relient le choix initial à la troisième quête après reprise. Le passage prématuré est refusé. Les sept fichiers du module installé ont été vérifiés sur les deux branches. La création complète par étapes dans le Studio et la reproduction sur un autre ordinateur ne sont pas établies. La portée de cette décision ne change pas REF-31 ni la Gate 9.

Le 28 décembre 2026, Fred clôture [BIB-22 et BIB-23](../../Preuves-et-analyses/suite/BIB-16-22-23/20261228-bilan/RAPPORT.md) et [IA-36](../../Preuves-et-analyses/suite/IA-36-38/20261227-rapprochement/RAPPORT.md) sur les preuves rapprochées. Le contrôle des boîtes réelles distingue la porte de la façade sans modifier la scène. Les dix cibles sont dans les cinq premiers résultats en hybride au niveau natif, huit en lexical. Le repli est testé par MCP sans session hybride complète. La régénération de la rive conserve les trois placements synthétiques. Le trajet exporté a été contrôlé séparément. Ni placement réel de cette porte dans Studio, ni droit sur un nouveau modèle, ni composition complète de cet export depuis ce catalogue ne sont certifiés.

Le 28 décembre 2026, Fred clôture [QUA-14](../../Preuves-et-analyses/suite/QUA-14/20261227-observation/RAPPORT.md) sur le protocole et les contrôles par étape. L’autonomie d’un nouvel auteur et la reprise humaine du lendemain restent non mesurées. Pour [ART-34](../../Preuves-et-analyses/suite/ART-34/20261227-variantes/RAPPORT.md), les quatre profils acceptés en mouvement et les effets actuels sont conservés. Les contrôles de restauration réussissent. Aucune suppression ni validation de performance individuelle par effet.

Le 28 décembre 2026, Fred clôture [REC-35 à REC-37](../../Preuves-et-analyses/suite/REC-35-37/RAPPORT.md) sur les comportements locaux vérifiés. Les réponses se limitent aux faits permis. Les souvenirs concordent avec la version écrite sur quatre reprises avec ou sans témoin. La lecture ou le refus d’un conseil ne modifie pas les faits. L’intérêt comparé pour les joueurs et le coût d’un fournisseur réel restent non mesurés.

Le 28 décembre 2026, Fred clôture [ART-22 et ART-23](../../Preuves-et-analyses/suite/ART-22-23/RAPPORT.md) sur les 21 contrôles de logique et les mesures de trajectoire du clip Interact. Une interruption avant contact laisse la porte fermée et la phase du geste progresse hors champ dans les essais. La cible de contact est simulée. L’alignement main-poignée et l’absence de glissement visible au retour de caméra restent à vérifier en jeu.

Le 28 décembre 2026, Fred clôture [ART-31](../../Preuves-et-analyses/suite/ART-31/20261227-pistes/RAPPORT.md) sur les contrôles d’export et de repli. Le sous-titre anglais reste disponible sans voix et le paquet distribuable est refusé si la diffusion de la piste est interdite. [ART-32 et ART-33](../../Preuves-et-analyses/suite/ART-31-33/RAPPORT.md) restent en revue jusqu’à une écoute en jeu pour apprécier la localisation, le fondu, l’équilibre et la synchronisation à la reprise.

<a id="cloture-154"></a>
### Clôture de la seconde liste · 28 décembre 2026

**154 actions closes sur 154**, dont 122 fiches « Suite » et 32 fiches « Décision ». Les 48 fiches du jalon actif et les 34 maquettes ont leurs propres décomptes. Ces décisions de Fred ne changent aucun verdict de gate. Revue sur Windows x64, branche Rust, base 567b7d9e avec modifications locales. Coordination Codex, contre-vérifications Terra High.

- [ART-32 et ART-33](../../Preuves-et-analyses/suite/ART-31-33/RAPPORT.md) · Fred a entendu et accepté le déplacement, le fondu, la clarté de la voix et sa reprise. Le moteur du jeu a joué le parcours sans fenêtre. Les contrôles du texte sont distincts. Aucune synchronisation audiovisuelle en jeu installé n’est déduite de cette écoute.
- [SAV-34 et LIV-24, LIV-25, LIV-33](../../Preuves-et-analyses/suite/SAV-LIV/RAPPORT.md) · Fin de la garantie sur les anciennes sauvegardes de parties, sans effacement ni retrait de lecteur. Clôture des reports du candidat 063 sur Windows vierge et de Linux sans qualification. Maintien en usage privé. Aucune diffusion publique.
- [REF-11 à REF-14](../../Preuves-et-analyses/suite/REF-11-14/RAPPORT.md) et [REF-21 à REF-23, REF-31 à REF-33](../../Preuves-et-analyses/suite/REF-21-33/RAPPORT.md) · Après vérification croisée des 27 familles et des six parcours prévus, Fred clôture les dix dossiers de décision. Les droits par fichier, la reproduction dans Studio, la comparaison des exports et l’indépendance des deux jeux restent à démontrer en Gate 9. Aucun ancien accès retiré.


Première vague : STU-11, UX-11, SOC-11, SAV-11, SOC-31 et LIV-11 confiées à Luna ; audits des preuves et corrections ciblées avant vérification. Les résultats restent à établir avant clôture.

Rapports initiaux : [STU-11](../../Preuves-et-analyses/suite/STU-11/20261223-reprise/RAPPORT.md), [UX-11](../../Preuves-et-analyses/suite/UX-11/20261223-reprise/RAPPORT.md), [SOC-11](../../Preuves-et-analyses/suite/SOC-11/20261223-reprise/RAPPORT.md), [SAV-11](../../Preuves-et-analyses/suite/SAV-11/20261223-reprise/RAPPORT.md), [SOC-31](../../Preuves-et-analyses/suite/SOC-31/20261223-reprise/RAPPORT.md). SOC-31 a recensé 758 entrées de graphe offline natif/web, avec réserves. Les correctifs et recettes restant ouverts suivent ces rapports. RPG-11 engagé en parallèle de LIV-11.

Lot de vérification Rust commun : 72/72 tests de module_package, zone_archive_wire_contract et game_save_host réussis. Revue indépendante SOC-11/SAV-11 en cours. Corrections UX-11 et LIV-11 prêtes, validation de surface restant à grouper. [Rapport LIV-11](../../Preuves-et-analyses/suite/LIV-11/20261223-reprise/RAPPORT.md). IA-11 engagée.

23 décembre 2026 — SOC-11 vérifié localement : inventaire des contrats, refus API 0 et 19 dans validation/lecture/écriture et contrôle des archives historiques. 72 tests du lot groupé réussis, [revue indépendante SOC-11](../../Preuves-et-analyses/suite/SOC-11/20261223-reprise/REVUE-INDEPENDANTE.md). SAV-11 reste en revue : les tests d’absence de création et de garde de destination passent, l’épreuve des trois espaces configurés reste à rapprocher. [Revue SAV-11](../../Preuves-et-analyses/suite/SAV-11/20261223-reprise/REVUE-INDEPENDANTE.md).

RPG-11 : activation de la progression sur un document neuf corrigée, validation commune et règles existantes préservées, 26 tests creator_contract/progression_contract réussis. Parcours Studio/export à compléter. [Rapport](../../Preuves-et-analyses/suite/RPG-11/20261223-reprise/RAPPORT.md). IA-11 : test de connexion explicite de découverte des modèles, sans contexte projet, à vérifier sur mock local ; [rapport](../../Preuves-et-analyses/suite/IA-11/20261223-reprise/RAPPORT.md). SOC-12 engagé après SOC-11 ; écart de validation d’audit sur rejeu.

REC-11 engagé en parallèle : navigation des références de récit. SAV-11 : garde des racines auteur/sessions de jeu, incluant la comparaison canonique et le refus de chevauchement avant écriture, à tester dans le lot Studio. SOC-12 : refus d’un timbre d’audit invalide même sur rejeu, test ciblé engagé.

23 décembre 2026 — SOC-12 vérifié localement sur la session de zone commune, HEAD 821c47c2 avec diff de travail : cinq tests réussis, rejoués indépendamment par Codex depuis le binaire du lot (5/5). Aperçu, exécution, annulation, rétablissement, rejeu identique et refus de base périmée ou audit invalide ; archive inchangée sur refus et rejeu. Les intégrations graphiques ne sont pas rejouées. [Rapport](../../Preuves-et-analyses/suite/SOC-12/20261223-reprise/RAPPORT.md).

SIM-11 confiée à Luna en parallèle du lot Studio pour examiner les formes visibles, collisions et sols praticables, sans modifier les assets ni ouvrir la Gate 9.

23 décembre 2026 — SIM-11 : absence de projection indépendante des collisions et sols praticables, chantier moteur/viewport identifié. [Rapport](../../Preuves-et-analyses/suite/SIM-11/20261223-reprise/RAPPORT.md). SOC-13 : séparation des documents et projections examinée, recette croisée restant à exécuter. [Rapport](../../Preuves-et-analyses/suite/SOC-13/20261223-reprise/RAPPORT.md). REC-11 : correction de navigation porte/choix par identifiant, conditions imbriquées et retour au choix ; lot de tests Studio en cours. [Rapport](../../Preuves-et-analyses/suite/REC-11/20261223-reprise/RAPPORT.md).

23 décembre 2026 — MON-11 : le croquis existe déjà en mètres ; la calibration mètres/pixel est validée mais ne transforme pas les coordonnées. Convention d’axe et conversion à coordonner avant modification du contrat. [Rapport](../../Preuves-et-analyses/suite/MON-11/20261223-reprise/RAPPORT.md). REC-11 : revue indépendante du correctif favorable sur code, focus et brouillon en interface restant à vérifier ; ajout du cas homonyme par identités. SAV-11 : rejeu indépendant du binaire game_save_host, 12/12 réussis.

23 décembre 2026 — validation Studio ciblée Windows sans feature desktop : 28 tests réussis, rejoués indépendamment (assistant_provider_native 2, game_export_form 1, authoring_gameplay_links 9, launch_configuration 16). Le test fournisseur réel est resté ignoré volontairement. Le refus des racines auteur/essai confondues, les liens de portes homonymes et la découverte locale sans exposition des secrets sont validés au niveau contrat. Les parcours graphiques, les trois espaces de sauvegarde simultanés et les exports effectifs restent en revue.

Fin de la première vague sur le poste unique : 13 fiches de la suite engagées, dont 2 vérifiées, 10 en revue et 1 en cours. Les contrôles ciblés totalisent 131 tests Rust réussis (les rejeux indépendants ne sont pas comptés deux fois). Le contrôle desktop et le contrôle Web/WASM ont été interrompus en raison de la recompilation étendue de Tauri et Bevy ; aucun verdict de compilation complète ou visuelle pour ces surfaces. Les preuves existantes et le cache partagé sont conservés pour une qualification groupée ultérieure. Aucun appel au fournisseur réel ni OpenCode.

23 décembre 2026 — deuxième vague : QUA-22 en revue, inventaire du suivi sécurité du 2 décembre et rejeu 5/5 tests d’intégrité/refus du binaire standalone_install du 22 décembre, H1/H2 toujours risques acceptés. [Rapport](../../Preuves-et-analyses/suite/QUA-22/20261223-reprise/RAPPORT.md). SOC-13, SAV-11 et MON-11 confiées à trois Luna pour corrections et recettes concrètes.

23 décembre 2026 — BIB-11 : lecture du classeur archivé et comparaison des entrées actives du Vault. 26 632 tâches, 4 639 objets ; 16 499 confirmées, 9 333 à convertir, 800 à examiner. Les 9 703 références confirmées distinctes sont présentes, 6 796 pointeurs répétés expliquent le décompte des tâches. [Rapport](../../Preuves-et-analyses/suite/BIB-11/20261223-reprise/RAPPORT.md), revue indépendante en cours. LIV-23 : cas deux jeux/désinstallation-réinstallation ajouté et test DOM du lanceur réussi. SOC-21 : cas capacité/instruction inconnue et quotas ajouté. Tests Rust à grouper après build Web.

23 décembre 2026 — BIB-11 vérifié pour le rapprochement des identités : revue Luna indépendante, 39/39 empreintes des détails actifs conformes. 167 groupes de pointeurs regroupent plusieurs GUID/LOD source, 477/477 identités historiques retrouvées dans les détails actifs ou les sources/variantes consolidées ; les 310 lignes historiques/alias portent explication et provenance. Le contrôle distinct de l’équivalence géométrique et du placement reste dans les fiches suivantes. [Revue indépendante](../../Preuves-et-analyses/suite/BIB-11/20261223-reprise/REVUE_INDEPENDANTE.md). Aucun changement du Vault ni reprise des conversions.

BIB-21 engagée après BIB-11 : contre-épreuve au niveau du contrat de publication d’une texture dérivée, avec source au droit inconnu et empreinte modifiée à taille égale, test ajouté dans governed_import.rs. Validation ciblée à grouper.

BIB-12 : essai synthétique de coexistence préflight/stage, 1/1 réussi ; matériau absent et candidat modifié refusés, vérification du stage sans réécriture. La reprise générique par famille et l’exclusion des variantes déjà qualifiées restent à implémenter. Aucun travail de conversion relancé.

23 décembre 2026 — SAV-11 vérifié localement au niveau des contrats natifs réutilisés par Studio et jeu : 13/13 game_save_host, dont nouvelle recette trois espaces authoring/session_root/saves/manifest.save_namespace sur identités identiques, SHA des sources et de la campagne inchangés à l’abandon et rejeu identique sur copie. 16/16 launch_configuration, dont refus de la collision config réelle S/saves/<module> avant écriture ; Codex a rejoué les deux cas décisifs depuis les binaires du lot (1/1 + 1/1). Les parcours utilisent les services natifs GameStorage et AuthoringHost, sans lancement graphique. [Rapport](../../Preuves-et-analyses/suite/SAV-11/20261223-reprise/RAPPORT.md).

Reprise de la deuxième vague en cours : build Web release démarré dans le cache partagé avec `CARGO_INCREMENTAL=0`, `RUSTFLAGS=-C debuginfo=0`, `cargo build -p forge_studio --lib --no-default-features --features web --target wasm32-unknown-unknown --release --locked --offline` ; session de commande 22332, Cargo PID 23900/57328, moteur terminé et rustc Studio PID 41404 observé le 23 décembre vers 13:18. Aucun verdict avant sortie effective. Tests SOC-13/SOC-21/BIB-21 en lot debug coordonné ; LIV-23 contre-épreuve helper de désinstallation puis rejeu à compléter. MON-11/STU-11 correctifs préparés en attente de fin de compilation, afin de préserver les entrées de ce build.

23 décembre 2026 — SOC-13 vérifié localement : test de projection réelle Mesh3d/Collider avec deux applications Bevy headless, 64 allocations ECS supplémentaires dans la seconde, quatre identités métier inchangées, handles différents, transforms voisines et octets/hash source identiques. Cargo 1/1 réussi, rejeu indépendant Codex 1/1. Le verdict porte sur le contrat de projection/persistance, sans comparaison visuelle GPU. SOC-21 : 12/12 presentation réussis dont refus d’opération/capacité inconnues, quota, refus d’écriture non autorisée atomique ; rejeu indépendant des deux cas décisifs 2/2. Import du module autorisé via paquet restant à couvrir.

LIV-23 : cas deux installations séparées avec gameplay et GameStorage réels, retrait A via helper, refus de réinstallation tant que le helper subsiste, nettoyage vérifié simulé puis réinstallation et reprise A/B, fichier étranger conservé. Cargo 1/1 réussi, rejeu indépendant 1/1 ; test DOM d’annulation réussi. Le nettoyage PowerShell différé du helper réel reste non exécuté dans cette recette. QUA-22 : suite delivery 12/12 réussie et rejouée par Codex (12/12), revue indépendante du bilan demandée. BIB-21 : governed_import 20/20 réussi et rejeu indépendant du cas texture 1/1 ; preuve du modèle placé et notice de paquet à rapprocher.

23 décembre 2026 — QUA-22 vérifié au titre de la revue datée des réserves : inventaire C1/C2/H3/H4/H1-H2/M1 à M10/P2, portée, motif de réexamen et décision H1/H2 du 2 décembre maintenus. Témoin livraison actuel 12/12 réussi et rejoué indépendamment. [Revue indépendante](../../Preuves-et-analyses/suite/QUA-22/20261223-reprise/REVUE-INDEPENDANTE.md). Les réserves natives Aurora, Studio et QUIC, dépendances et mesures Internet persistent ; aucune qualification générale de sécurité n’est attribuée.

23 décembre 2026 — LIV-23 vérifié localement pour le maintien des données personnelles et la réinstallation : recette des services natifs 1/1 + rejeu indépendant 1/1, annulation DOM sans IPC de désinstallation. Le nettoyage différé des trois fichiers du helper est simulé après vérification des empreintes dans ce test. Le parcours de désinstallation graphique et de conservation des données avait été qualifié sur 060/063 en Gate 7 ; `maintenance.rs` est inchangé depuis 97176c19 du 7 novembre. Le service actuel et les deux profils ont été éprouvés avec les fixtures réelles de package et de sauvegarde. Aucun rejeu graphique complet du candidat courant. [Rapport](../../Preuves-et-analyses/suite/LIV-23/20261223-desinstallation/RAPPORT.md), [matrice Gate 7](../evidence/gate7/GATE7_PROGRESS_20261023.md#matrice-dacceptation).

SOC-14 et QUA-23 engagés après vérification de SOC-13 et QUA-22. Le premier prépare le cas de migration aller-retour/refus rétrogradation sur copie ; le second teste les extraits publics synthétiques par le script de staging, sans publication. SOC-21 ajoute une preuve de paquet .orpmod installé avec script déclaré. Debug disponible pour ce lot. MON-11/STU-11 : patchs de reprise conservés sous `.build/tmp/mon11-domain.patch`, `mon11-tests.patch`, `mon11-studio.patch`, `stu11-navigation.patch` en attente du résultat du build Web.

23 décembre 2026 — SOC-14 vérifié localement sur la migration prise en charge : aller terrain historique → zone, réouverture et retour à l’archive originale octet pour octet ; rétrogradation v3 → v2 avec réelle retouche de matériau refusée sans mutation. Test ciblé 1/1 et rejeu indépendant suite zone_migration 2/2. Les contrats et limites des paquets examinés lors de SOC-11 complètent ce périmètre. Aucun nouveau lecteur ni migration descendante destructive ajouté. SOC-21 vérifié pour les extensions déclaratives typées actuellement prises en charge : paquet .orpmod synthétique réel installé, chargé et script déclaré exécuté, capacité retirée refusée, script inconnu refusé et sauvegarde inchangée. Test livraison 1/1 et rejeu indépendant 1/1, plus présentation 12/12. Extension dynamique de code natif externe non admise par le produit.

23 décembre 2026 — BIB-21 vérifié pour la gouvernance locale : 20/20 governed_import et rejeu décisif 1/1. Les quatre modèles placés Tidewater du 049 (7 novembre), 52 entrées sources et 12 fichiers d’instantané, IDs/SHA et notices sont rapprochés dans les reçus de [la passation](../HANDOFF.md) ; l’export privé y est permis et la sélection publique refusée. Le contrat governed_import.rs est inchangé depuis 97176c19, le test actuel refuse la texture source au droit inconnu et l’empreinte modifiée. Aucune nouvelle preuve de redistribution ou du contenu actuel des fichiers. [Rapport](../../Preuves-et-analyses/suite/BIB-21/20261223-reprise/RAPPORT.md). SOC-22 vérifié localement : création native et sauvegarde/réouverture de zone avec bâtiment sans conversion ; import Aurora séparé signale dépendance externe et version inconnue, copie inchangée. Trois tests réussis, rejoués indépendamment 3/3. [Rapport](../../Preuves-et-analyses/suite/SOC-22/20261223-reprise/RAPPORT.md).

Build Web release du checkout avant intégration MON-11/STU-11 : code 0 en 38m42s (session 22332 recueillie), artefact `.build/cargo-target/wasm32-unknown-unknown/release/forge_studio_frontend.wasm`, 140 369 595 octets. Attention aux avertissements de dépendances tierces et compatibilité future proc-macro-error2. Les correctifs Studio du premier lot sont compilés ; pas de verdict graphique, ni compilation du lot suivant inclus. Les patches MON-11/STU-11 sont ensuite appliqués et en validation ciblée.

MON-11 et STU-11 : correctifs appliqués, tests sampled_authoring 13/13 et editor_shortcut 3/3 réussis, rejeu indépendant du cas relief 1/1 et raccourcis 3/3. Check-UX 1 avertissement de texte long préexistant. Les interfaces Web modifiées sont contrôlées par `cargo check` release (session 68976), puis recette graphique et export restent requis.

23 décembre 2026 — SOC-23 vérifié localement sur la passerelle déclarative avec copie synthétique au format M4 : trois allers-retours/six transitions et rechargements sans fuite ni doublon, migration M4→M5 conservant la source, trace antérieure absente explicitement migrée, divergence détectée, refus JSON/PV/version invalide sans mutation. Trois tests réussis, rejeu indépendant 3/3. Oracle NWN réel non exécuté, source M4 produite par le code courant au schéma historique ; aucune parité NWN native ou ancienne campagne réelle revendiquée. [Rapport](../../Preuves-et-analyses/suite/SOC-23/20261223-reprise/RAPPORT.md).

23 décembre 2026 — QUA-23 vérifié pour la projection publique et le staging local : politique d’inventaire et projection documentaire explicites, refus fichiers/liens/empreintes non admises, retrait des annexes et chemins source. 4/4 tests synthétiques, rejeu indépendant 4/4 et empreintes des cinq sources concordantes. Deux sites réels stagés et rejoués localement, empreintes de sortie identiques, scan sans motifs d’accès ou chemins locaux, 68 illustrations exclues par site, sources intactes, sorties retirées. Aucun acte de publication ; revue humaine éditoriale des pins historiques reste nécessaire avant diffusion, et scan de motifs non exhaustif. [Rapport](../../Preuves-et-analyses/suite/QUA-23/20261223-expurgation/RAPPORT.md).

23 décembre 2026 — contrôle Web release du lot MON-11/STU-11 : `cargo check -p forge_studio --lib --no-default-features --features web --target wasm32-unknown-unknown --release --locked --offline`, code 0 en 5m37s (session 68976 recueillie). Production de l’artefact Web complet antérieure à ces deux ajouts ; aucun verdict visuel. MON-11 nécessite encore la provenance persistante de calibration et repères pour la régénération, proposition de champ versionné à ZoneCorrections soumise à arbitrage explicite du propriétaire. La recette graphique et le jeu exporté restent ouverts.

23 décembre 2026 — SOC-24 vérifié pour l’inventaire et la classification des scénarios : 14/14 scripts de la fixture rapprochés aux 32 entrées de trace, scénarios/règles reproduits ou partiels, trois modules historiques explicitement exclus du verdict (audit structurel seulement). M3 2/2, NCS 9/9, règles 46/46, M4 5/5, total 62 ; rejeu indépendant 4/4 dont instruction non prise en charge signalée et scénario déterministe. Matrice historique citée mais introuvable localement, oracle NWN non exécuté ; aucune compatibilité globale historique revendiquée. [Rapport](../../Preuves-et-analyses/suite/SOC-24/20261223-reprise/RAPPORT.md). Studio desktop : `cargo check --locked --offline -p forge_studio --bin forge-studio`, code 0 en 1m23s (session recueillie 6673). Les entrées natives et Web du lot courant sont donc compilées/contrôlées ; exécution visuelle et exports restant à grouper.

23 décembre 2026 — QUA-24 vérifié localement : signalement synthétique de joueur construit à partir du défaut réel SAV-11 (chargement absent crée le dossier). Rejeu extrait du helper Git 821c47c2 et de son correctif, cas négatif historique reproduit, candidat sans création, sauvegarde explicite et voisin inchangé. Rejeu indépendant Codex du pilote MSVC `python -B scripts/replay_qua24.py` et du test natif game_save_host ciblé 1/1 réussis. L’audit du signalement ne prétend pas disposer d’un ticket joueur réel ou d’une recette graphique. [Signalement et rapport](../../Preuves-et-analyses/suite/QUA-24/20261223-rejeu/RAPPORT.md).

QUA-33 : kit solo 1.0.4 épinglé du 22/12, trois empreintes archive/installer conformes, nouvelle restauration CLI dans racine jetable et comparaison 418/418 payloads, refus module manquant, contrôle d’intégrité et plans sur l’installation historique. Les 22 preuves de trajet indépendant du même kit correspondent aux empreintes ; rapprochement en revue. [Rapport](../../Preuves-et-analyses/suite/QUA-33/20261223-reprise/RAPPORT.md).

23 décembre 2026 — QUA-33 vérifié localement pour la restauration du kit 1.0.4 : 418/418 fichiers déclarés restaurés à l’identique, 152 944 431 octets, module requis absent refusé avant écriture. Rapprochement indépendant Luna des trois empreintes du kit, du CLI, de 22/22 preuves historiques et vérification de l’installation exacte du 22/12 révision 1. Le parcours réel positif/refus sur ce kit avait été rejoué indépendamment le 22/12 et est épinglé. Le nouveau plan CLI ne crée pas le raccourci joueur externe `Jouer.exe` (réservé à la routine installateur), aucune nouvelle exécution graphique ; deux racines temporaires supprimées. [Rapport](../../Preuves-et-analyses/suite/QUA-33/20261223-reprise/RAPPORT.md).

23 décembre 2026 — SOC-31 vérifié localement pour l’inventaire et les consommateurs : 758 identités natif/web, complément des verrous indépendants kit 302 identités dont 296 communes et 6 supplémentaires. Rejeux hors réseau `verify_local.py` (0 écart, verrous identiques) et `verify_kit.py` (302/296/6, mêmes résultats) par Codex. Fiches CSV droits déclarés, familles, consommateur, routes et portée runtime/build/dev, taille disponible, état d’entretien/avis datés et pistes de remplacement. 24 sources locales mesurées, tailles variables avec le checkout. RustSec local du 3/12 : avis connus à cette date, pas de sécurité ou activité actuelle revendiquée ; notices et taille d’un kit final restent à contrôler pour distribution. [Rapport](../../Preuves-et-analyses/suite/SOC-31/20261223-reprise/RAPPORT.md). SOC-32 engagé : upstream/cadle absent, build offline ciblé CLI/runtime.

BIB-22 en revue : 59 fiches d’arches/éléments apparentés sur deux packs actifs inspectées, aucune avec placement/runtime qualifiés ; dimensions hors tout présentes mais aucune largeur utile attestée dans les exemples. Le filtre fonction/clearance doit reposer sur les géométries de collision et métadonnées épinglées, sans assimiler absence de mesure à zéro. [Rapport](../../Preuves-et-analyses/suite/BIB-22/20261223-reprise/RAPPORT.md). Aucun Vault ou scène modifié.

Staging local du frontend du premier lot (artefact Web release 23/12 13:34, avant MON-11/STU-11) dans le répertoire partagé existant `.build/frontend/studio`, wasm-bindgen 0.2.127. SHA JS `92a2504c5c983070ce235524c54fa3410cda32daebc13d14c4dec9fc02cb493d`, WASM `a90f7eb84026d5e06c2b318b6b05569ecab254190b6581c2f46670b28be9c1a5`, six SRI de l’index vérifiées. Ancien exécutable local du 16/12 conservé, aucun lancement ni publication. Build du shell natif et qualification groupée du lot à compléter après libération des builds debug.

BIB-24 engagé : test intégré du résolveur de modèle historique, placement/archive, révision B publiée uniquement dans fixture synthétique, réouverture et export A puis remplacement explicite B, refus de résolution historique manquante. SIM-11 : projection de la géométrie installée Rapier/maillage et des triangles de navigation validés publiés, cache borné ; intégration Studio avec demande explicite de tuile diagnostic et trois bascules, aucune surface fictive créant la possibilité de passage. Tests ciblés à coordonner. SOC-32 build offline standard terminé (CLI/runtime natifs), lancement fixture/kit en cours.

23 décembre 2026 — BIB-24 vérifié localement : test intégré du résolveur natif Studio et d’une vraie ZoneEditSession sur fixture synthétique. Placement A épinglé, archive/relecture après mise à jour A→B du registre synthétique, export exact A (triangle largeur 1), sélection de B (largeur 2), remplacement explicite et nouvel export B, voisin réouvert A inchangé ; absence historique refusée sans empêcher B. Test 1/1 réussi, rejeu indépendant 1/1. Aucun Vault, conversion ni scène utilisateur modifié, aucun affichage visuel revendiqué.

Préparation de recette Studio : copie d’essai indépendante `H:/OpenRPG/.build/tmp/studio-suite-20261223/authoring`, sept fichiers (1 187 120 octets) du workspace synthétique RES-11 du 22/12, hash de chaque fichier vérifié, exports et verrous exclus. Dossiers profil, session et temp isolés. Les sources de preuve et l’espace auteur du propriétaire sont préservés. Utilisation seulement pour qualification locale, avec fournisseur IA simulé si nécessaire.

QUA-34 préparation sur pièces : les contrôles d’archive et d’installation couvrent deux régressions distinctes déjà observées. Les alias Cargo complet et courant ont des usages distincts, un éventuel double passage sur le même état peut être évité sans supprimer de protection. Aucun doublon ordonnancé à retirer avec preuve identifié ; [dossier d’arbitrage](../../Preuves-et-analyses/suite/QUA-34/20261223-reprise/ARBITRAGE.md). Décision propriétaire et comparaison spécifique restent nécessaires.

23 décembre 2026 — SOC-32 vérifié localement : upstream/cadle absent, compilation offline verrouillée CLI/runtime standard (11m22), CLI scénario synthétique terminé, runtime standard 2 frames code 0. Kit autonome solo 1.0.4 restauré hors checkout, binaire installé exact historique ; lancement réel 300 frames prêt et code 0. Rejeu indépendant après nouveau dossier de travail et mode identique : même résultat, tick 297, aucune erreur simulation. Premier rejeu avec dossier réutilisé/mode windowed avait échoué et est consigné. Aucun accès réseau requis ni qualification visuelle ou de publication. Retrait de deux racines D:/temp refusé par la politique de l’outil ; pas de contournement. [Rapport](../../Preuves-et-analyses/suite/SOC-32/20261223-reprise/RAPPORT.md).

ART-31 : analyse initiale des contrats audio/langue/texte ; décodage borné et préférences joueur présents, liaisons de pistes localisées et lecture générique à établir. [Rapport](../../Preuves-et-analyses/suite/ART-31/20261223-reprise/RAPPORT.md). Proposition de contrat commun à coordonner avant changement structurel, pas de modification audio à ce stade.

SIM-11 : correctifs moteur et Studio compilés Web en 3m14 (session 3967, code 0). Diagnostics natifs 2/2, géométrie arche/marche/pente 1/1 et suite gameplay_physics 19/19 réussis. Rejeu indépendant direct des trois cas décisifs 3/3. Superpositions bornées indépendantes et navigation publiée à la demande ; la recette graphique aux cinq tailles et la traversée exportée restent ouvertes. BIB-12 : 6/6 tests du planificateur rejoués, deux routes de préflight vérifiées, inventaire de reprise du classeur arrêté (10 133 tâches ouvertes, aucun reçu qualifiant déductible) en rapprochement avec profils actifs. LIV-31 engagé, preuve de droits synthétiques par export à valider.

23 décembre 2026 — BIB-12 vérifié localement pour la planification et reprise lecture seule : 10 133 tâches ouvertes du classeur arrêté, 82 groupes après jointure épinglée à 33 profils actifs, 2 699 tâches associées à des profils concordants, 7 434 familles inconnues, physique non attestée. Tous les sauts restent refusés sans reçu qualifiant ; causes détaillées. Rejeu indépendant : 6/6 tests planificateur (deux routes de préflight), 2/2 tests classeur et 1/1 jointure, regroupement réel SHA `41b62cc27086f4c5f194bc506a419109201b7bfd685871cfcf70a99e324c6311` identique. Les autres routes nécessiteront adaptation sur preuves quand la conversion sera reprise ; aucun lot converti ou publié, Vault intact. [Rapport](../../Preuves-et-analyses/suite/BIB-12/20261223-reprise/RAPPORT.md). LIV-31 vérifié localement : export privé accepté, relabel redistribuable refusé ; image local_use=false puis redistribution inconnue refusées avant sortie, droit Allowed et preuve CC0 synthétique permettent candidat revu et installation vérifiée. Deux cas du lot et rejeu indépendant 2/2 réussis. Aucun droit réel supplémentaire accordé ni publication. [Rapport](../../Preuves-et-analyses/suite/LIV-31/20261223-reprise/RAPPORT.md).

23 décembre 2026 — BIB-25 vérifié localement : révision A conserve identité et historique, variante B obtient une identité distincte et une source durable. Réouverture de la scène épinglée à A, annulation B sans perte de la révision A et refus des noms ambigus. Suite 5/5 et rejeu indépendant du même binaire SHA 6ef417664533c99387778fdb6d1cf702ccab5eb0ca0eb1b7a575d193bb408219 5/5, aucune conversion ni publication. [Rapport](../../Preuves-et-analyses/suite/BIB-25/20261223-reprise/RAPPORT.md).

23 décembre 2026 — IA-11 vérifié localement : exécutable Studio natif construit et frontend WASM embarqué. Serveur factice loopback, exactement deux GET /v1/models déclenchés par le bouton, modèle présent puis erreur HTTP 401, aucune donnée de carte. Reprise sans fournisseur, zéro appel, modification manuelle d'une instance puis sauvegarde persistante par commande Studio. Captures natives inspectées aux cinq résolutions requises. Tests natifs fournisseur et configuration en complément, aucun fournisseur réel. [Rapport](../../Preuves-et-analyses/suite/IA-11/20261223-reprise/RAPPORT.md). LIV-11 : menu et destinations module/jeu observés à 1600×900, recette complète encore ouverte. 

23 décembre 2026 — ART-11 : dossier factuel palettes/matières/repères Visual Valley, Tidewater et Aube, limites des preuves et contrats partagés. 13 liens et 11 empreintes concordantes. Le terrain partagé reste lié à la palette canonique Visual Valley, deux directions persistées sur une construction et revue Studio/jeu encore non démontrées. Aucun asset ni code modifié. [Rapport](../../Preuves-et-analyses/suite/ART-11/20261223-reprise/RAPPORT.md). IA-12 engagé après IA-11.

23 décembre 2026 — REC-11 : le Studio natif a permis de rouvrir le guide renommé, ajouter un effet de porte à un choix qui accepte déjà une quête, appliquer, suivre le choix vers la porte exacte puis revenir par les deux trajets sur le même choix, avec focus correct et sauvegarde. Recette sur copie synthétique, 1600×900. La qualification des variables, des homonymes graphiques et de l’export reste ouverte. [Rapport](../../Preuves-et-analyses/suite/REC-11/20261223-reprise/RAPPORT.md).

23 décembre 2026 — IA-15 : un seul profil local est actuellement chargé au lancement. Proposition de profils locaux rétrocompatibles, test du candidat avant activation atomique et référence de secret propre à chaque profil, réutilisation des reçus contrôlée. Décision structurelle sollicitée ; aucun changement du schéma ni de configuration utilisateur. [Rapport](../../Preuves-et-analyses/suite/IA-15/20261223-reprise/RAPPORT.md).

23 décembre 2026 — MOT-11 : inventaire des écarts entre modes Studio FastEditing/module et jeu, notamment exposition, soleil de travail, ombres, MSAA, compute et preset effectif. Recette synchronisée et comparaison des captures encore ouvertes. [Rapport](../../Preuves-et-analyses/suite/MOT-11/20261223-reprise/RAPPORT.md).

23 décembre 2026 — ART-21 : moteur commun de mélange arrêt/marche/course et repli des clips absents, fréquence adaptée et interpolation de rotation distante sans modifier la translation. Deux tests moteur réussis, cargo check runtime réussi. Association persistante auteur et revue des animations en jeu encore ouvertes. [Rapport](../../Preuves-et-analyses/suite/ART-21/20261223-locomotion/RAPPORT.md).

23 décembre 2026 — LIV-32 : deux tests ciblés réussis. Deux ressources déclaratives en ordres d’inventaire inversés, installation/relecture, graphes et têtes identiques. Cycles, discordances moteur/API/transport et capacité inconnue refusés avant activation, installation intacte. Contrat générique d’extension intermodules et ordre d'activation inexistants ; décision structurelle et qualification complète restent ouvertes. [Rapport](../../Preuves-et-analyses/suite/LIV-32/20261223-reprise/RAPPORT.md). SOC-33 engagé en lecture seule.

23 décembre 2026 — LIV-11 : panneau module inspecté aux cinq tailles natives, création effective 2 cartes avec SHA 48cc0da9c46dddd3d69c10c0e8f0c67f2f799dbe3fddd95bc01e99b180b69fd5 ; vérification module-check réussie et concordance archive REC-11. Panneau jeu observé précédemment à 1600×900 mais matrice après fermeture de carte non concluante, kit absent du shell d’essai, création du jeu et essai nouvel auteur en attente. Aucun verdict supplémentaire.

23 décembre 2026 — SOC-33 : dossier de décision, inventaire des usages hôte/session, workspace v1/v2 et lancement/installation. Duplication locale du choix de schéma résumé/ouverture identifiée, garanties distinctes ; recommandation maintien, factorisation privée conditionnelle avec preuve et retour arrière. Aucun retrait, décision propriétaire ouverte. [Rapport](../../Preuves-et-analyses/suite/SOC-33/20261223-reprise/RAPPORT.md).

23 décembre 2026 — IA-12 vérifié localement : contexte borné des locuteurs liés par identités dans la région et des objets d’inventaire directement référencés. Mara homonyme exclue, document voisin et cible non autorisée absents, proposition mock compilable sur la sélection, cible supprimée et contexte périmé refusés. Aucun chemin de mutation élargi ni fournisseur réel. Suite assistant_planning 7/7 et rejeu indépendant 7/7 réussi. [Rapport](../../Preuves-et-analyses/suite/IA-12/20261223-reprise/RAPPORT.md). IA-13 engagé.

23 décembre 2026 — RES-37 : étude du broker d’indices, défaut désactivé et preuve RES-34 simulée. Texte auteur et sauvegarde conservés, mais la fidélité sémantique du texte libre et sa confidentialité ne sont pas garanties. Recommandation maintien, variantes auteur facultatives à arbitrer ; aucune activation de fournisseur ni modification. [Rapport](../../Preuves-et-analyses/gate8/RES-37/20261223-decision/RAPPORT.md). SAV-34 engagé en lecture seule.

23 décembre 2026 — SAV-34 : compatibilité des lecteurs historiques documentée, recommandation conservation jusqu’à décision explicite et preuve du périmètre retiré. [Rapport](../../Preuves-et-analyses/suite/SAV-34/20261223-decision/RAPPORT.md). RPG-12 : absence de contrat d’équipement/emplacement dans le moteur commun, inventaire quantitatif et effets temporaires existants. Modèle distinct NWN non raccordé ; proposition minimale d’identité, slots, persistance, composition, commandes et édition à arbitrer. [Rapport](../../Preuves-et-analyses/suite/RPG-12/20261223-contrat/RAPPORT.md). RPG-21 et REC-12 en préparation indépendante. 

23 décembre 2026 — IA-13 vérifié localement : contrôleur MCP natif, simulation/lecture/proposition sans changement de la révision, révocation puis application refusée, réautorisation exige un nouveau hash et nouvelle approbation ; le terrain voisin reste inchangé. 8/8 tests assistant_mcp, 295/295 tests lib (20 ignorés préexistants), rejeu indépendant du cas décisif 1/1. Aucun fournisseur réel ni mutation productrice hors fixture. [Rapport](../../Preuves-et-analyses/suite/IA-13/20261223-reprise/RAPPORT.md). IA-21 en préparation.

23 décembre 2026 — contrôle Web commun après ajouts REC-11 (variables et libellés) et IA-12, Build cargo check release wasm32 Studio terminé code 0 en 5m12. Nouvelle qualification graphique à grouper. REC-12 API diagnostics et RPG-21 test moteur lancés, IA-21 correctif de borne de coût en préparation.

23 décembre 2026 — RPG-21 : test moteur ciblé 1/1 réussi, destruction du décor ou ouverture négociée par dialogue, journaux de solutions distincts et récompense unique après reprise. Déplacement géométrique et parcours Studio/export restent à qualifier. [Rapport](../../Preuves-et-analyses/suite/RPG-21/20261223-reprise/RAPPORT.md). RPG-11 : test complémentaire 1/1 réussi sur deux sessions, 15 XP, seuils 10/30 et 20/40, rangs respectifs 2 et 1 après sauvegarde/reprise, récompense unique. Recette Studio en cours. RPG-22 engagé indépendamment.

23 décembre 2026 — STU-12 : dossier d’architecture pour registre local d’identités de projets et racines réattachables, hôte reconfigurable et récupération par empreinte existante. Contrat et décision attendus. [Rapport](../../Preuves-et-analyses/suite/STU-12/20261223-contrat/RAPPORT.md). RPG-22 : test ciblé 1/1 réussi, PNJ témoin dialogue amical→hostile, témoin caché inchangé, fuite face danger puis calme et reprise. Couplage faction/poursuite et navigation réelle ouverts. [Rapport](../../Preuves-et-analyses/suite/RPG-22/20261223-reprise/RAPPORT.md). REC-12 : API lecture seule diagnostics de graphe et panneau Studio, 4/4 tests moteur synthétiques réussis ; REC-11 liens 12/12, contrôle Web REC12 et recette en attente. STU-13 engagé indépendamment.

23 décembre 2026 — RPG-11 vérifié localement : deux profils 10/30 et 20/40 réellement édités et sauvegardés dans Studio, seuil invalide refusé, réouverture et annulation confirmées. Deux exports .orpmod distincts, contrôle des seuils/archives, démarrage graphique jeu exporté 120 images et projection prête pour chacun. Test du moteur commun 15 XP donne rang 2 et 1 après sauvegarde/reprise, récompense unique. La récompense a été exercée au moteur, le lancement réel vérifie les archives exactes et le HUD au rang initial. [Rapport](../../Preuves-et-analyses/suite/RPG-11/20261223-reprise/RAPPORT.md).

23 décembre 2026 — IA-21 : borne calculée par appel exposée par le même calcul que le journal, coût indisponible si calcul invalide et tarifs nuls explicités. Test assistant_jobs 7/7 + rejeu indépendant 7/7 réussis. Contrôle Web et revue du nouveau libellé restent à grouper. [Rapport](../../Preuves-et-analyses/suite/IA-21/20261223-reprise/RAPPORT.md). IA14 analyse comparative et IA22/23/24 en préparation groupée.

23 décembre 2026 — IA-14 : comparaison documentaire du vrai fournisseur Qwen historique Gate6 et des fixtures locales récentes. Reçus bruts historiques non retrouvés aux anciens chemins ; nouveau test synthétique prévu, aucun appel actuel réel ni diffusion de données. [Rapport](../../Preuves-et-analyses/suite/IA-14/20261223-reprise/RAPPORT.md). IA22/23/24 tests groupés préparés.

23 décembre 2026 — BIB-23 : projection lexicale sur 2 packs/2408 fiches et requêtes métier ; variantes proches sans preuve de passage, moteur sémantique non configuré dans l'environnement de test. Correction ciblée : résultat LexicalOnly explicite pour toute requête non vide même sans résultat, navigation sans terme inchangée. Test Studio 1/1 réussi, aucun accès embeddings réel ni mutation Vault. [Rapport](../../Preuves-et-analyses/suite/BIB-23/20261223-reprise/RAPPORT.md). BIB-33 : rapprochement des compteurs datés BIB11/12 et limites de qualification BIB21/22 ; placements jouables et droits actuels inconnus, BIB32 non qualifié. [Rapport](../../Preuves-et-analyses/suite/BIB-33/20261223-reprise/RAPPORT.md). LIV-12 engagé en préparation indépendante.

23 décembre 2026 — IA-22, IA-23 et IA-24 vérifiées localement sur les chemins gouvernés réels du moteur et du journal natif existants. Lot groupé 36/36 (governance 8, jobs 8, planning 9, provider 3, jobs_native 8). Branchement approuvé conserve la ligne non sélectionnée, mélange hors périmètre refusé atomiquement et historique rétabli. Retouche humaine de porte invalide la revue puis recalcul par identité, aucun rebinding d’homonyme. Annulation avant ou après départ, réponse tardive refusée, démarrage durable après perte de processus et réouverture sans nouvel envoi. Rejeu indépendant 4/4 des cas décisifs réalisé ; aucune nouvelle capacité de jeu ni interface modifiée par ce lot. IA-21 libellé/recette graphique reste en revue séparément. [IA-22](../../Preuves-et-analyses/suite/IA-22/20261223-reprise/RAPPORT.md), [IA-23](../../Preuves-et-analyses/suite/IA-23/20261223-reprise/RAPPORT.md), [IA-24](../../Preuves-et-analyses/suite/IA-24/20261223-reprise/RAPPORT.md). IA-25 engagé sur le contrat actuel.

23 décembre 2026 — STU-13 : sélection gameplay centralisée par identité et source courante, homonymes distingués sans ID technique, recherche/filtre, cadrage des PNJ et état du marqueur existant. Test ciblé 2/2 et rejeu indépendant 2/2 réussis. Parcours Web/Studio et cas multi-vues restant à qualifier. SIM12 test de déplacement de collider en préparation.

23 décembre 2026 — SIM-12 : deux tests moteur ciblés réussis (déplacement obstacle fixe x10→40→10, deux tuiles affectées reconstruites, ancien contenu restitué, voisin inchangé, et refus de résultat asynchrone obsolète). Le trajet géométrique complet et undo Studio/export restent à éprouver, SIM11 graphique en revue.

23 décembre 2026 — LIV-12 : contrat natif testé sur deux candidats/installations synthétiques Port/Sommet, identité et profils distincts, droits/notices du kit, refus de module étranger et notice supprimée. Test ciblé 1/1 réussi. Shell de test courant sans kit installateur ; réimport et démarrage hors ligne du jeu courant restent à qualifier. Les preuves installées antérieures sont conservées distinctement.

23 décembre 2026 — SIM-13 : comparaison architecturale historique ADR-0009 et mesures du moteur courant, 3× deux témoins réels (détour et destination inaccessible) réussis. Aucune comparaison nouvelle avec un autre fournisseur intégré. SIM-21 : profils joueur/compagnon rapprochés, témoins moteur de génération et passage de compagnon 2/2 réussis ; trajet identique et seuils mesurés joueur/compagnon restent ouverts. Rapports en Preuves-et-analyses/suite/SIM-13 et SIM-21. SIM22 engagé en lecture indépendante.

23 décembre 2026 — contrôle Web commun IA21, REC12, STU13 réussi (code 0, 2m57), interfaces compilées, recette graphique de cette version à joindre au prochain frontend commun. UX12/13 et SIM22 code en préparation. 


23 décembre 2026 — SIM-22 : constat que les observations faction/menace existantes ne portent pas de mémoire de cible ni délai auteur de poursuite. Contrat session/auteur à arbitrer, aucun schéma modifié. [Rapport](../../Preuves-et-analyses/suite/SIM-22/20261223-perception/RAPPORT.md). UX12/13 : correction du dialogue de fermeture pendant traitement asynchrone, refus maintenu visible et libellé d’indisponibilité actionnable. Tests natifs et contrôle Web groupé à venir. MON21 accrochage de bâtiments et IA31 point d’entrée CLI commun engagés dans les contrats existants.

23 décembre 2026 — UX12 et UX13 : tests isolés de feedback 6/6, Check-UX 0 avertissement, fermeture asynchrone protégée contre Échap/fermeture du dialogue tant que traitement, action sûre conservée et erreur lisible. [UX-12](../../Preuves-et-analyses/suite/UX-12/20261223-reprise/RAPPORT.md), [UX-13](../../Preuves-et-analyses/suite/UX-13/20261223-reprise/RAPPORT.md). UX21 : garde ciblée Échap dans dialogue/sélecteur pour ne pas abandonner l’aperçu sous-jacent. Rejeu Web/interaction réel requis.

23 décembre 2026 — UX22 : catégories du journal présentées textuellement, annonce du statut conservée, liste reconstruite retirée de l’annonce répétitive. Test isolé 7/7, Check-UX un avertissement préexistant. Web et lecteur d’écran/niveaux de gris à grouper. UX23 préparation lecture seule.

23 décembre 2026 — IA-31 vérifié localement : CLI context/preview/apply/history réutilisent AuthoringHost, sélection, révision, identité, audit et approbation par hash. Deux tests en processus réels, autonome et workspace géré, comparaison aux reçus natifs, refus de hash, undo/redo et réouverture ; 2/2 + rejeu indépendant 2/2 réussis. Les preuves MCP/Studio des actions IA13 et SOC12 sont complémentaires. Pas de nouvelle représentation persistante. [Rapport](../../Preuves-et-analyses/suite/IA-31/20261223-reprise/RAPPORT.md). IA25 : nouveau témoin en ajustement, refus de référence invalide vérifié au véritable stade de préparation. UX23 préparation CSS et zoom, contrôle géométrique réel restant. [Rapport](../../Preuves-et-analyses/suite/UX-23/20261223-reprise/RAPPORT.md). REF11 dossier décision d’inventaire par familles Tidewater ; Gate9 non ouverte, aucun développement/conversion. [Rapport](../../Preuves-et-analyses/suite/REF-11/20261223-reprise/RAPPORT.md).

23 décembre 2026 — MON21 : calcul pur d’accrochage faces/toit des bâtiments existants, yaw et joints, contrainte de support, aperçu explicite par SetPose. Test domaine 1/1 réussi, contrôle Web et édition/annulation/export à grouper. Ouvertures/éléments indépendants non ajoutés. UX34 : correction ciblée d’un refus réel de révision de sauvegarde avec indication de reprise et conservation des retouches. MON22 engagé en préparation indépendante.

23 décembre 2026 — IA25 vérifié localement : transaction existante de création de quête avec réponse/objectif/SetDoor cohérents, référence cassée refusée au prepare sans mutation du head/archive, inverse/undo/redo/réouverture et voisin intact. Suite assistant_content 10/10 réussis, 1 ignoré historique ; premier pilote a ciblé un choix sans SetDoor, corrigé et rejeu décisif indépendant 1/1 réussi. Extension de quête existante hors contrat actuel ; aucun nouveau format. [Rapport](../../Preuves-et-analyses/suite/IA-25/20261223-reprise/RAPPORT.md). IA32 : opération actuelle permet texte et ajout de contenu, pas retouche condition d'une réplique existante ; extension contractuelle à arbitrer. IA34 dossier décision engagé.

23 décembre 2026 — IA34 dossier décision lecture seule : identités projet/modèle actuelles, clés déterministes et UUID, compatibilité propositions anciennes, options et retour arrière. Aucun changement de format. [Rapport](../../Preuves-et-analyses/suite/IA-34/20261223-reprise/RAPPORT.md). Préparation IA35/36 en lecture pendant le prochain build partagé.

23 décembre 2026 — REF12 dossier de rapprochement réglages Tidewater/capacités génériques et limites du second univers, en lecture seule. Gate9 non ouverte, aucun développement produit. [Rapport](../../Preuves-et-analyses/suite/REF-12/20261223-reprise/RAPPORT.md). UX34 mapping refus sauvegarde validé sur module isolé 8/8, essai workspace et contrôle Web groupés en attente.

23 décembre 2026 — REF13/14 dossiers de décision lecture seule : capacité commune, paramétrage auteur et lacunes de contrôle de certains profils ; Gate9 non ouverte, aucun développement produit. IA35/36/37/38 préparation en lecture pendant épinglage : références de portes/destinations/récompenses et preuve ancienne du rejeu idempotent, gabarit et collision des ressources à attester, trois quêtes interzones à rejouer, univers indépendant sous décision. Aucun appel fournisseur ni conversion, aucun verdict nouveau.

23 décembre 2026 — MON22 : test de collision réelle du linteau, hauteur basse bloquée et élément de bâtiment identifié. Première fixture avait une orientation différente du trajet, corrigée et binaire recompilé. Rejeu exact 1/1 + indépendant 1/1 réussi, aucun code moteur supplémentaire modifié. Escalier et parcours Studio/export restent nécessaires. Build Web commun en cours.

23 décembre 2026 — UX34 test workspace natif ciblé 1/1 réussi, conflit conservant l’état dirty et le contenu externe, refus de staging puis reprise, mapping d’erreur local testé. Recette message/retour en fenêtre reste à grouper. [Rapport](../../Preuves-et-analyses/suite/UX-34/20261223-reprise/RAPPORT.md). UX31–33 et REF21–22 inventaire lecture seule groupé, traduction et fallback partagés, préférences réellement appliquées et remappage durable restent à arbitrer ; Gate9 non ouverte, aucune reproduction Tidewater actuelle. [Rapport](../../Preuves-et-analyses/suite/UX-31/20261223-reprise/RAPPORT.md).

23 décembre 2026 — MON23/24 : contrats départ/liaisons de zones inventoriés, transition existante et accès orienté à vérifier. MON31/32 : génération/identités déterministes et retouches/verrous existants rapprochés, témoins regroupés à compléter ; MON33 : streaming borné existant, invalidation spatiale dérivée à arbitrer ; MON34 trajet installé non qualifié. Rapports lecture seule sous Preuves-et-analyses/suite/MON-*. RPG13 : capacités et validation portée/coûts/annulation existantes ; aperçu public et délai de récupération par capacité absents, témoin bornes/écriture unique préparé sans changement de schéma. Les sources du build courant restent épinglées.

23 décembre 2026 — STU14 : retour par identités et revalidation des cibles, conservation de brouillon local par identité déjà présents. Deux tests directs de helpers (cible supprimée/masquée, changement d’identité/brouillon) 1/1 chacun, binaire daté antérieurement au dernier raccord navigation ; aucun verdict intégration UI, pile multi-doc/scroll à vérifier. 

23 décembre 2026 — Build groupé Studio Web `release` réussi en 33m34 et shell natif Windows en 2m17, manifeste des entrées compilées inchangé (base Rust `821c47c2`, checkout modifié). WASM assemblé SHA-256 `ABD6644B4D1EA938417ACF7FB0A8555F2B917589D3063B622A628727A1D56A94`, exécutable Studio `B2BD4FA9F9AF02040564C1C9CF2A2980020C40143C4BE84A283A87BBEEF49937`. Première recette native STU11/13 et MON21 exploitable ; les captures suivant une modale restée ouverte sont écartées. Rejeu ciblé sans modale : IA21 et REC12 observés aux cinq tailles, SIM11 superpositions visibles mais panneau comprimé. UX12/21 et UX34 rejoués sur la fixture isolée avec sélection explicite du bâtiment et codes virtuels clavier. LIV33 dossier de décision sur pièces et REC21 trois tests moteur ciblés en revue, parcours auteur/jeu et arbitrages non réalisés. Vérification croisée Codex/Luna en cours. [LIV-33](../../Preuves-et-analyses/suite/LIV-33/20261223-reprise/RAPPORT.md), [REC-21](../../Preuves-et-analyses/suite/REC-21/20261223-reprise/RAPPORT.md).

23 décembre 2026 — IA21 vérifié localement : calcul borné et refus avant accord (tests 7/7 plus rejeu indépendant 7/7), candidat Windows groupé inspecté à cinq tailles, réservation déclarée 0,001152 USD, préparation 3 548 caractères, envoi désactivé puis demande annulée, zéro requête. Le coût réellement facturé dépend d’un fournisseur ; aucun fournisseur réel utilisé. REC12 reste en revue : diagnostics moteur 4/4, diagnostic natif d’une réplique inaccessible et focus réellement récupéré aux côtés des cinq captures. Le trajet d’export n’a pas été rejoué. Vérificateurs Codex et Luna. [IA-21](../../Preuves-et-analyses/suite/IA-21/20261223-reprise/RAPPORT.md), [REC-12](../../Preuves-et-analyses/suite/REC-12/20261223-diagnostics/RAPPORT.md).

23 décembre 2026 — UX12 et UX34 vérifiés localement sur la confirmation de sortie et le refus de sauvegarde. Windows, candidat groupé précité, cinq tailles de confirmation inspectées, actions distinctes, focus Continuer, Échap conserve l’aperçu puis annulable hors contrôle. Le refus de révision est visible dans le journal, retouches et octets externes conservés, reprise réussie après correction synthétique. Test workspace 1/1, tests feedback 8/8. Le rapprochement manuel d’une divergence réelle, le parcours clavier de bout en bout, le lecteur d’écran et le zoom restent à qualifier dans UX21/22/23. Vérificateurs Codex et Luna. [Rejeu](../../Preuves-et-analyses/suite/UX-12/20261223-reprise/REJEU-UI.md), [UX-34](../../Preuves-et-analyses/suite/UX-34/20261223-reprise/RAPPORT.md).

23 décembre 2026 — STU11 et STU13 vérifiés localement sur la navigation d’édition du Studio. Huit raccourcis Ctrl+Maj+1–8 activés dans la fenêtre native, Ctrl+Maj+0 retourne au canvas depuis le document personnage, garde des onglets sans carte contrôlée par test pur 4/4. Sélection par identité (tests 2/2 et rejeu indépendant 2/2, homonymes et cible supprimée/masquée), recherche vide puis filtre de deux résultats, même UUID de personnage dans arbre et marqueur, focus du marqueur et cadrage observés. Captures inspectées aux cinq tailles et complément 1600 × 900. Candidat Windows groupé précité. Le parcours des autres catégories et le registre multi-projets (STU12) restent distincts. Aucune règle de jeu touchée. Vérificateurs Codex et Luna. [STU-11](../../Preuves-et-analyses/suite/STU-11/20261223-raccourcis/RAPPORT.md), [STU-13](../../Preuves-et-analyses/suite/STU-13/20261223-selection/RAPPORT.md).

23 décembre 2026 — RPG13 témoin ajouté de portée exacte et refus hors portée sans débit, coût et interruption au moteur, 1/1 réussi ; IA35 témoins de porte hors portée, récompense unique et diagnostics 6/6 réussis (session Cargo 65699, code 0). Délais par capacité et aperçu public RPG13, traversée géométrique et parcours auteur/jeu IA35 restent à qualifier. RPG14 dossier de décision sur le RulesProfile persistant et la proposition de réglages par défaut ; aucun changement de contrat. [RPG-14](../../Preuves-et-analyses/suite/RPG-14/20261223-decision/RAPPORT.md).

23 décembre 2026 — Compléments natifs STU11/13 et MON21. Les deux pièces 8 × 6 ont été retrouvées après réouverture aux identités attendues, orientations 0° et 90°, contact extérieur mesuré sur 6 m, intervalle nul et pas de recouvrement volumique. Le cadrage 3D confirme les volumes jointifs, le mur plein limite le passage intérieur. Export témoin en préparation. SIM11 trois superpositions réellement visibles sur le rejeu, compteur 73 maillages/19 collisions/2 triangles, affichage limité et défaut de lisibilité du panneau étroit, correction CSS ciblée en cours de qualification. [STU-11](../../Preuves-et-analyses/suite/STU-11/20261223-qa-wave-suivi/RAPPORT.md), [STU-13](../../Preuves-et-analyses/suite/STU-13/20261223-qa-wave-suivi/RAPPORT.md), [MON-21](../../Preuves-et-analyses/suite/MON-21/20261223-qa-wave-suivi/RAPPORT.md), [SIM-11](../../Preuves-et-analyses/suite/SIM-11/20261223-qa-wave-suivi/RAPPORT.md).

23 décembre 2026 — REC22 : rejeux ciblés des binaires existants présentation 4/4, scripts 6/6, calendrier 6/6 réussis sans compilation. Studio expose les limites d’exécution et la cause de refus. Scénario combiné d’événements simultanés/interruption et trajet Studio/export non rejoués. [REC-22](../../Preuves-et-analyses/suite/REC-22/20261223-reprise/RAPPORT.md).

23 décembre 2026 — REC31 à REC37 et RPG25 : dossier commun de huit arbitrages sur pièces, hypothèses de mémoire limitée, village et économie, événements et autonomie, narration et pause tactique. Options, risques, critères manquants et repli décrits ; aucune ouverture du bonus, changement de contrat, simulation ni fournisseur. Décisions propriétaire en attente. [Dossier](../../Preuves-et-analyses/suite/REC-31/20261223-decision/RAPPORT.md).

23 décembre 2026 — MON21 vérifié localement : alignement calculé et testé 1/1, deux pièces créées, tournées, appliquées puis sauvegardées dans Studio et retrouvées après réouverture ; intervalle 0 m, contact 6 m, sans recouvrement. Export commun `2ef2949611733a4e3c03382a4fc5141e986abaa98d2d32ad4133db23ad45dd7c` vérifié, lancement 120 images sur Camp des éclaireurs `651d5f09-dce7-5121-a36e-98438f537a55`, deux bâtiments, 16 parties projetées, gameplay et projection prêts. Source bâtiment `c8ade7bffcaa3953929cdfc680128e3416c3220db4bd17d431d2e51db833a234`. Le fonctionnement d’une ouverture reliant deux pièces et les escaliers restent dans MON22/23. Vérificateurs Codex et Luna. [MON-21](../../Preuves-et-analyses/suite/MON-21/20261223-qa-wave-suivi/RAPPORT.md).

23 décembre 2026 — SIM11 vérifié localement : tests moteur diagnostics 2/2 (arche creuse et séparation géométrie/navigation) et arche/marche/pente 1/1, tous trois rejoués indépendamment, physique 19/19. Studio montre les trois couches indépendantes. Après correction CSS ciblée, shell Windows réemballé en 47,95 s avec même WASM, exécutable SHA-256 `9B013399AD93F315868395286AC8F2489D9C79630CFC8B2DF11BE6CC038BBAF1`. Cinq tailles exactes, 3 cases visibles cochées chacune, compteur pleine largeur et couches projetées, 73 maillages/19 collisions/2 triangles, limite d’affichage explicite. Arche et marche synthétiques éprouvées au moteur ; capture Studio sur Camp des éclaireurs. Aucun changement de règle physique. Vérificateurs Codex et Luna. [SIM-11](../../Preuves-et-analyses/suite/SIM-11/20261223-qa-wave-suivi/RAPPORT.md).

23 décembre 2026 — REC12 vérifié localement : 4/4 diagnostics moteur (références, cycles fermés, sortie conditionnelle et boucle avec sortie inconditionnelle), diagnostic de la réplique inaccessible en Studio puis focus récupéré, cinq tailles inspectées. Une boucle facultative sans effet a été réellement ajoutée au dialogue du Guide, le choix terminal avec quête et porte conservé ; export commun accepté, package contrôlé et lancement Camp réussi. Test de quête jouée et récompense 1/1 sur fixture moteur distincte. La boucle exportée n’a pas été sélectionnée au clavier du jeu ; l’export et l’analyse du graphe attestent la sortie disponible, aucun changement de règle gameplay. Vérificateurs Codex et Luna. [REC-12](../../Preuves-et-analyses/suite/REC-12/20261223-diagnostics/RAPPORT.md), [Export](../../Preuves-et-analyses/suite/REC-12/20261223-diagnostics/REJEU-EXPORT.md).

23 décembre 2026 — MOT12 : mécanismes de préchauffage existants moteur et Studio rapprochés, rejeux ciblés 6/6 et 4/4 réussis sur binaires existants, aucun nouveau build. Échecs, timeout et restauration du profil distincts du succès. Comparaison GPU réelle à froid/à chaud et effet indisponible restent à mesurer. [MOT-12](../../Preuves-et-analyses/suite/MOT-12/20261223-reprise/RAPPORT.md).

23 décembre 2026 — Nouveau lot code : REC23 projection lecture seule d’explication des réactions de faction depuis les reçus retenus, cause, témoin enregistré et ordre, test ciblé 1/1 réussi (25396). L’accès aux reçus d’une partie d’essai depuis Studio reste à déterminer ; aucun format persistant modifié. REC13 témoin interzone via jeton transféré et condition de dialogue/porte dans le contrat existant, test préparé. STU21 présentation des origines et valeurs effectives des modèles de personnage en développement. UX13/34 retour de refus près de la sauvegarde, correction en cours de revue. Aucun nouveau candidat Web revendiqué.

23 décembre 2026 — REC13 test moteur ciblé 1/1 : choix en B conditionné au sceau transféré d’A, porte ouverte et quête active après reprise ; sans sceau refus atomique. REC23 test ciblé 1/1, cause et témoin corrélés à deux reçus ordonnés puis repris, lecture sans mutation. Studio/export restent à éprouver, aucune donnée persistante ajoutée. STU22/23 évolution groupée avec STU21 : décompte d’impact par champ modifié et protection locale, actions de retour/détachement liées à la sélection valide. Tests ciblés en cours. Feedback sauvegarde 10/10 sur module pur isolé, nouvelle recette du message en barre d’actions à grouper. [REC-13](../../Preuves-et-analyses/suite/REC-13/20261223-reprise/RAPPORT.md), [REC-23](../../Preuves-et-analyses/suite/REC-23/20261223-reprise/RAPPORT.md).

23 décembre 2026 — STU21–23 : tests ciblés de valeurs et décompte d’impact 3/3 réussis, édition des modèles existants sans extension persistante, pin égal au modèle conserve sa provenance. MON31 test identité végétale 1/1 (trois secteurs inversés après réouverture), MON32 zone_regeneration 4/4 (retouches, refus, undo/redo et réouverture). Références de quête promues, rive/personnage/chemin verrouillés restent à qualifier. Build Web commun lancé (session 55649), source compilée 3 623 entrées, manifeste SHA-256 `eef8027240fc83d54470529f3f716752c74029c611cf77ffc197755ef176a825`. [MON-31](../../Preuves-et-analyses/suite/MON-31/20261223-rejeu/RAPPORT.md), [MON-32](../../Preuves-et-analyses/suite/MON-32/20261223-rejeu/RAPPORT.md).

23 décembre 2026 — RPG34 dossier de décision : échange pair-à-pair commun avec quantités/capacités, règles NWN de prix marchands distinctes, intégration et contrat auteur à arbitrer. ART12/13 et MOT13 dossier commun sur pièces : éclairage de travail temporaire, documents environnement/météo sans commande auteur identifiée, porte ouverte/fermée mais verrou absent ; comparaison effective native/Web de mêmes entrées requise. Pilote de rapprochement temporaire préparé et refuse correctement un rapport sans statistiques. Aucun parcours graphique revendiqué. [RPG-34](../../Preuves-et-analyses/suite/RPG-34/20261223-decision/RAPPORT.md), [ART-12/13 et MOT-13](../../Preuves-et-analyses/suite/ART-12/20261223-reprise/RAPPORT.md).

23 décembre 2026 — BIB13–16/31/32/34 et LIV24/25 : dossier de préparation commun sur pièces, preuves historiques rapprochées, conversion en pause, autorisations de publication/mutualisation et postes/plateformes requis restent distincts. Aucune conversion ou installation. SIM23/ART22/ART23 : inventaire moteur porte/détour, contact et animations existantes, témoins manquants de franchissement à trois, gestes synchronisés et retour visuel. Aucun nouveau contrat ni test/build. [BIB/LIV](../../Preuves-et-analyses/suite/BIB-13/20261223-preparation/RAPPORT.md), [SIM/ART](../../Preuves-et-analyses/suite/SIM-23/20261223-analyse/RAPPORT.md).

23 décembre 2026 — MOT21–24/31–33 : rapprochement des mesures historiques Gate7 015/017/062/063, streaming 291 m, HLOD aller-retour, quatre profils même pose 1080p, cadence trajet Medium, limites de métriques explicites. Le protocole commun reprend les outils de mesure existants et exclut une compilation concurrente. Aucun benchmark courant ni optimisation déclarés. [Dossier](../../Preuves-et-analyses/suite/MOT-21/20261223-preparation/RAPPORT.md).

23 décembre 2026 — REF23/31/32/33 et MOT34 dossier de décision sur pièces : second auteur et deux univers/installs, reprise de retouche, critères de comparaison par capacité et restauration avant retrait. Gate9 non ouverte ; retrait renderer dépend de MOT33 et approbation. Aucun développement ni retrait, installation ou nouvelle preuve distante. [Dossier](../../Preuves-et-analyses/suite/REF-23/20261223-preparation/RAPPORT.md).

23 décembre 2026 — QUA14/IA33 : protocole comparatif auteur inédit, mesures de temps/attente/corrections/abandons et qualité à l’aveugle, preuves IA Gate6 et limites. Nouvel auteur et accord fournisseur réel restent nécessaires pour cette comparaison. ART32/33/34 : contrats audio existants et arbitrages liés à la spatialisation, aux transitions, à la reprise et aux préférences, aucun rendu ni publication. [QUA/IA](../../Preuves-et-analyses/suite/QUA-14/20261223-protocole/RAPPORT.md), [ART32–34](../../Preuves-et-analyses/suite/ART-32/20261223-analyse/RAPPORT.md).

23 décembre 2026 — STU24/31–34 dossier commun : usages modèles et refus suppression liés, récupération du stockage existante, brouillons UI en mémoire, lancement séparé et retour, diagnostic statique de dialogue et exports. Pilote temporaire préparé pour usages/refus modèle et renvoi statique, sans lancement. STU35 décision conditionnelle, aucun retrait. MON12–14 dossier brosses/courbes/masques sur les témoins existants, révision et preuves du gué en jeu/Studio à qualifier, MON11 contrat en attente. Aucun nouveau verdict. [STU24–34](../../Preuves-et-analyses/suite/STU-24/20261223-suite-preparation/RAPPORT.md), [STU35](../../Preuves-et-analyses/suite/STU-35/20261223-decision/RAPPORT.md), [MON12–14](../../Preuves-et-analyses/suite/MON-12/20261223-dossier/RAPPORT.md).

23 décembre 2026 — Nouveau candidat groupé : Web `release` 32m25 et shell Windows `dev` 2m17, manifeste compilé inchangé, WASM `6925F1255E1CE3B30962CF9666EBA4F31F2AB9799EC40265DCAC21FC07B65AB9`, exécutable `D367F71BC6AA852EE154EB1A778F481D6AF8D2F7FC1AA2FC4620ED49E1CF0B7A`. Rejeu indépendant direct des tests actuels STU21–22 3/3, MON31 1/1, MON32 4/4, REC13 1/1 et REC23 1/1 réussi, aucun ignoré. Recettes Studio modèles et refus de sauvegarde en cours. Aucun nouveau verdict de ces dix témoins isolés.

23 décembre 2026 — UX34 réépreuve du candidat groupé D367F71B… : conflit externe simulé, journal replié, refus visible près de Sauvegarder et annonce polie, conservation après aperçu/abandon indépendant, octets externes préservés, reprise après restauration des octets et disparition du message. Les cinq tailles exactes sont observées, sans appel réseau. UX13 reste en revue pour les états projet vide/indisponible et réponse tardive. STU21–24 première exécution sans erreur : modèle à 100, valeur locale égale puis modèle révisé à 110 ; Guide garde 100, Sentinelle hérite 110, réouverture et retour à l’héritage réussis, deux usages retrouvés par identité, suppression liée refusée. Suivi d’impact et détachement/export en cours.

23 décembre 2026 — STU21–23 vérifiés localement pour les révisions groupées de modèles de personnages. Deux occurrences liées : valeur égale épinglée explicitement, modèle 100→110 puis 110→120 ; Guide conserve 110 locale tandis que Sentinelle hérite 120 ; décompte visible 2 liées, 1 modifiée, 1 valeur locale conservée, conforme aux valeurs constatées. Test pur 3/3 et rejeu indépendant 3/3, dont trois cibles et deux champs protégés. Rétablissement d’héritage et détachement chacun annulé/rétabli, sauvegarde et réouverture ; détachement conservant 120. Cinq tailles inspectées. Export `.orpmod` SHA-256 `061c8c2c9da5f7290e5aa020001a10b21b7b2a1ace33fa85a3b070447846c055`, package contrôlé : Guide 120 lié au modèle v3 sans surcharge, Sentinelle 120 détachée, joueur 100. Lancement Camp exact 120 images, source `d1397f8365d2dcc639563a8c045f4bfb51a8b66a0b921dd0ad0aab870374bc0f`, prêt et sortie code 0. La révision groupée arbitraire d’autres catégories reste hors du chemin des modèles ; les usages de porte multi-quêtes STU24 restent en revue, malgré deux liens de modèles localisés et un refus de suppression confirmé. Vérificateurs Codex et Luna. [STU-21](../../Preuves-et-analyses/suite/STU-21/20261223-origines/RAPPORT.md), [STU-22](../../Preuves-et-analyses/suite/STU-22/20261223-modele/RAPPORT.md), [STU-23](../../Preuves-et-analyses/suite/STU-23/20261223-heritage/RAPPORT.md).

23 décembre 2026 — LIV11 vérifié localement sur la présentation préalable des deux résultats d’export : formulaire module annonce `.orpmod` réutilisable, contenu et destination `exports/module-…/module.orpmod` ; formulaire jeu annonce launcher/installateur et `exports/game-…`. Le module est déjà créé et vérifié réellement (archive REC12 et STU23, cinq tailles module antérieures). Les cinq tailles du formulaire jeu courant D367F71B… sont désormais mesurées et visibles. Le kit de jeu courant absent du shell de test ne permet pas une nouvelle création/install du jeu ; le parcours historique Gate7 reste distinct et LIV12/STU34 demeurent en revue. Vérificateurs Codex et Luna. [LIV-11](../../Preuves-et-analyses/suite/LIV-11/20261223-reprise/RAPPORT.md).

23 décembre 2026 — LIV32 vérifié localement sur les extensions déclaratives de ressources du format livré. Le parcours réel de transport, installation isolée et relecture donne le même graphe et la même tête dans les deux ordres d’inventaire. Cycle, versions moteur/API/transport incompatibles et capacité inconnue refusés avant activation, installation active préservée. Tests 2/2 et deux rejeux directs indépendants 2/2 chacun, sans ignoré. Le registre générique d’extensions/plans de plugins intermodules reste un arbitrage préalable à tout nouveau contrat, aucun changement de cette portée. Vérificateurs Codex et Luna. [LIV-32](../../Preuves-et-analyses/suite/LIV-32/20261223-reprise/RAPPORT.md).

23 décembre 2026 — SIM23 vérifié localement sur la navigation avec attente bornée : `gameplay_navigation::three_patrols_wait_at_a_closed_door_and_resume_after_reopening`, trois agents réels, porte initialement fermée (NoPath), ouverture, fermeture après premier passage, 60 ticks observés sans franchissement de la porte fermée ni demandes hors budget, réouverture puis passages. Test 1/1 et rejeu indépendant 1/1 réussis. Aucun nouveau comportement de simulation ajouté. La priorité déterministe et le détour par issue secondaire ne sont pas démontrés ; le cas évalué est l’attente quand il n’y a pas d’issue alternative. Vérificateurs Codex et Luna. [SIM-23](../../Preuves-et-analyses/suite/SIM-23/20261223-analyse/RAPPORT.md).

23 décembre 2026 — MOT31/32 : cinq exécutions graphiques réelles sur le même export Camp synthétique, 420 intervalles par processus, quatre profils puis Medium répété, toutes sorties code 0 et profil demandé appliqué. 292 échantillons stables par profil ; moyennes ~16,67 ms, p95 17,55–18,31 ms, 1 % low 49,82–54,95 ips. Première projection prête 37–42 images ; Medium deux fois image 39. Captures inspectées, 20 preuves hashées. Mesures de boucle plafonnée à pose fixe, pas de test à froid contrôlé, déplacement, GPU timestamp ou mesures par effet. Statuts en revue maintenus. [Mesures](../../Preuves-et-analyses/suite/MOT-21/20261223-preparation/RAPPORT.md).

23 décembre 2026 — STU32 essai réel : le Studio lance un processus enfant `forge-module` distinct et met le rendu auteur en pause. `CloseMainWindow` a retourné vrai mais le jeu est resté actif plus de 60 s au deuxième essai ; retour non établi, cleanup ciblé des seuls PID de recette. REC11 rejeu du lien porte non confirmé dans le délai. STU24 index lecture seule des conditions de quêtes/échec et permissions/opérations SetDoor dans scripts imbriqués ajouté, tests natifs d’index 13/13 réussis, Web candidat à grouper. UX13 dossier vide et refus de racine invalides observés, délai artificiel non conclu, message technique corrigé sur source, test pur 11/11. UX23 zoom réel non démontré : accélérateurs WebView désactivés dans ancienne configuration, réglage natif ciblé en préparation. REC21 test moteur caméra intersegments 1/1 réussi, parcours auteur en cours. Aucun nouveau verdict pour ces cas.

23 décembre 2026 — Nouveau lot Studio (session Web 68229) : 3 623 entrées source compilées, manifeste `a9446045d2d83ef32d5d19507f5b1b0bc2df401732b5223709731481b9224463`. Index STU24 13/13, textes de refus UX13 12/12, configuration zoom Windows typée 2/2 (main et configuration partagée ; aucun droit supplémentaire), mise en forme décimale française et pluriels STU22 ciblés. MON11 sur carte synthétique procédurale créée dans module de recette : échelle nulle refusée, échelle 2 m/pixel, trois retouches sauvegardées aux indices (128,128)=12 m, (138,128)=18 m, (128,118)=24 m, pas 2 m, tête `4902b5e905120548c8b7a46c6011c32af7707121ad52dc19578a9bddea28f5e3`. Repères à 20 m en X/Z, parcours réouverture et export non réalisés, calibration transitoire. REC21 deux segments dont caméra puis absence de caméra appliqués et sauvegardés dans une copie isolée, reprise UI/export non confirmés ; test moteur 1/1 réussi. SIM21/22 rejeux 4/4 et 3/3, gabarits multiples et mémoire temporisée restent à arbitrer. [MON11](../../Preuves-et-analyses/suite/MON-11/20261223-calibration/RAPPORT.md), [SIM21/22](../../Preuves-et-analyses/suite/SIM-21/20261223-rejeu/RAPPORT.md), [REC21](../../Preuves-et-analyses/suite/REC-21/20261223-reprise/RAPPORT.md).

23 décembre 2026 — Wave3 Web `release` 15m22 (Studio seul recompilé) et shell Windows `dev` 1m16 réussis, manifeste inchangé. WASM SHA-256 `E4F7A3D5D20EA586F83FF173140B50CF289E68E96FA725B6D100F5878744696C`, exécutable `389DE171D844DB08D9CA24641C06F3AB33BC67F583B042F27C708A252A5C2F98`. Test natif ciblé `blueprint_values` 4/4 (pluriels français, régression origines/impact), aucun ignoré, 31,46 s. Recettes UX13/23 et STU24/REC11/MON11/RPG21 coordonnées sur ce candidat, aucun nouveau verdict avant leur résultat.

23 décembre 2026 — UX13 vérifié localement sur les états d’entrée et de sauvegarde : dossier vide affiche initialisation, ouverture valide et chargement observés dans les recettes de Studio, refus de révision conserve les retouches et permet la nouvelle tentative, racine indisponible sur copie synthétique affiche désormais « L’espace de travail est inaccessible. Vérifiez son emplacement, puis réessayez. » au journal/barre et au panneau avec Réessayer réellement activé. Candidat Windows 389DE171… et test pur 12/12. La simulation d’une réponse tardive lors d’un changement de sélection et les parcours lecteur d’écran/zoom des surfaces concernées restent distincts et non démontrés. Vérificateurs Codex et Luna. [UX-13](../../Preuves-et-analyses/suite/UX-13/20261223-reprise/RAPPORT.md), [UX-34](../../Preuves-et-analyses/suite/UX-34/20261223-reprise/RAPPORT.md).

23 décembre 2026 — REC11 vérifié localement sur la copie synthétique équivalente du Camp des éclaireurs. Candidat Windows 389DE171… : porte `d87c8e90-4260-5baa-a35c-dbd3cdbbf993` → choix « Je m’en occupe. » de la conversation du Guide → retour à la même porte, et accès au script qui la référence par permission et commande. Tests d’index 13/13, ancien parcours dans les deux sens et nouveau rejeu guidé sans erreur. Vérification du relevé par Codex et Luna. Export commun de 3 cartes SHA `a770973fbb6da0bdb367b33d88eb93610f85954cf2bc3db82f3bec4891122735` ; l’archive de la carte MON11 contient les trois deltas et passe module-check, sans mesure du déplacement en jeu. Le scénario privé Mara/gué et l'ensemble des liens variables/solutions en interface restent distincts ; STU24 reste en revue pour les usages non couverts et le remplacement atomique. [REC-11](../../Preuves-et-analyses/suite/REC-11/20261223-navigation/RAPPORT.md), [MON-11](../../Preuves-et-analyses/suite/MON-11/20261223-calibration/RAPPORT.md).

23 décembre 2026 — REC22 vérifié localement : 16/16 tests de budgets, calendrier et scène interrompue, puis vérification dans le Studio Windows 389DE171… d’un brouillon comportant deux répétitions de 16. Le budget d’événements refuse avec cause, conseil de correction et lien vers l’instruction. Après réduction de la boucle interne à 2, vérification réussie sur une partie temporaire, application et sauvegarde (`9072EB2A…F2761`). Relevé DOM vérifié par Codex et Luna. Le diagnostic moteur est encore en anglais, physique et jeu installé ainsi que la combinaison de scènes et d’événements simultanés restent non démontrés. [REC-22](../../Preuves-et-analyses/suite/REC-22/20261223-reprise/RAPPORT.md), [relevé](../../Preuves-et-analyses/suite/REC-22/20261223-reprise/rec22.json).

23 décembre 2026 — MOT32 complément sans compilation : cache de paquet neuf puis réutilisé, Medium 1280×720, candidat C6CB4049… et même scène/pose. Deux sorties 0, première projection à l’image 40 à chaque fois, durée 13,019 puis 13,973 s, 292 intervalles stables, p95 17,779 puis 17,820 ms, 1 % low 52,79 puis 52,87 ips. Captures inspectées. Cache GPU/OS conservé, compilation initiale et parcours de secteur non isolés ; statut en revue. [Mesures](../../Preuves-et-analyses/suite/MOT-21/20261223-preparation/RAPPORT.md).

23 décembre 2026 — Wave4 Studio : manifeste source 3 624 entrées inchangées avant/après, SHA `9C149FDE1AE124DAFE76A3BD04EEB74992CA9813A42C358EDFC81E039881A3B9`, Web release réussi en 15m46. WASM `13852778A7F815F7920D4FC8E442BB9B0B1D1EA795988878E59C109C7587A626`. Premier shell dev construit avec succès mais sans protocole embarqué, recettes interrompues à l’ouverture faute de serveur de stage. Assemblage corrigé avec `tauri/custom-protocol` en 1m35, candidat Windows `E9E922F5AF13C93798EBFBEAFAE5129DCA42327041590A96808B59FF25B6CB5C`. MON24 diagnostic de passage nommant source, porte et destination, 1/1 test natif ciblé et 2/2 lors du rejeu indépendant complet de la suite. Le Studio ne permet pas de retirer le document gameplay d’une carte ni le joueur obligatoire, donc le cas de retrait direct du point d’arrivée reste en revue. STU14 défilement par type/zone et REC22 localisation, 2/2 tests purs de traduction, recettes Studio sur candidat corrigé en cours. [MON-24](../../Preuves-et-analyses/suite/MON-24/20261223-contrats/RAPPORT.md), [STU-14](../../Preuves-et-analyses/suite/STU-14/20261223-contexte/RAPPORT.md), [REC-22](../../Preuves-et-analyses/suite/REC-22/20261223-reprise/RAPPORT.md).

23 décembre 2026 — Wave4 recette : STU14 sur shell embarqué `E9E922F5…` a échoué à l’attente du marqueur Guide sélectionné au retour carte ; le relevé ne distingue pas un problème de sélection d’un sélecteur du pilote. Défilement et lien non évalués, aucune sauvegarde. REC22-fr sur le même shell a dépassé le délai d’attente du libellé français exact ; le DOM à l’échec n’a pas été conservé, localisation non qualifiée graphiquement. Le verdict REC22 de la recette Wave3 sur refus/correction/sauvegarde est conservé. PID 38228 et 47480 fermés. STU14, MON24 et UX11 demeurent en revue. [STU-14](../../Preuves-et-analyses/suite/STU-14/20261223-contexte/RAPPORT.md), [REC-22](../../Preuves-et-analyses/suite/REC-22/20261223-reprise/RAPPORT.md).

23 décembre 2026 — Analyse après recette Wave4 : `tauri.conf.json` cible `apps/forge_studio/dist`, dont le WASM `4AAC4EFE3551DD9656AC6941E7B7E1521C9F497BC7B1996CE102806419675ED4` ne contient pas la nouvelle traduction REC22. Le shell E9E922F5… a été construit sans la surcharge `tauri.shared.conf.json`, et son protocole embarqué a donc repris ce dossier au lieu du stage Wave4 `13852778…`. Les deux recettes Wave4 ne qualifient pas les changements Web. Le build Web réussi et les tests natifs/purs restent valables pour leur périmètre. À partir du lot suivant, assembler explicitement via `TAURI_CONFIG` et vérifier par empreinte le WASM effectivement servi au démarrage avant de jouer les recettes. Aucun verdict modifié.

23 décembre 2026 — MON31 et MON32 vérifiés localement sur le contrat auteur et le moteur de génération existants, sans modification de produit. Test `vegetation_identity_replay::same_recipe_replay_keeps_quest_links_and_moving_river_keeps_locked_path_and_actor` 1/1 et rejeu indépendant complet 2/2 (0,27 s). Recette synthétique avec quête, dialogue et personnage Mara, sentier verrouillé et départ près de la rive. Déplacement de 2 m de la rivière, retouches de sentier et document gameplay conservées, tentative de déplacement du sentier verrouillé refusée. Deux sessions rouvertes régénèrent une graine temporaire puis la même recette, conservent références de quête/dialogue et produisent les mêmes instances dans trois secteurs parcourus en ordre inverse. Le contrat associe les quêtes aux entités gameplay authorées, aucun lien direct quête→instance végétale générée. Rejeu graphique et traversée physique du sentier restent distincts et non démontrés. Vérificateurs Codex et Luna. [MON-31](../../Preuves-et-analyses/suite/MON-31/20261223-regeneration/RAPPORT.md), [MON-32](../../Preuves-et-analyses/suite/MON-32/20261223-verrous/RAPPORT.md).

23 décembre 2026 — MON33 vérifié localement pour les retouches de hauteur et matériau, pipeline existant Studio → projection des retouches → transaction moteur. Quatre tests lib forge_world du 23 décembre 4/4 et rejeu indépendant 2/2 : à la frontière (31,31), 3 meshes et 1 collider actualisés, 61 secteurs intacts avec allocations conservées, résultat identique à la reconstruction complète, normales unitaires et bit-à-bit identiques aux raccords. Plans obsolètes et structuraux refusés sans mutation, contrôle de cache avant commit atomique. Aucune modification du produit ; chemins, rivières et végétation ne disposent pas de ce même pipeline d’invalidation et leur projection partielle reste distincte. [MON-33](../../Preuves-et-analyses/suite/MON-33/20261223-secteurs/RAPPORT.md).

23 décembre 2026 — Wave5 Web release 15m27, manifeste 3 625 entrées inchangé SHA `388FE02FADC2C580F5F76AC86A09D06A173D95034B0F6595B5D7D1046EC88D77`. Shell Windows assemblé avec configuration partagée `TAURI_CONFIG` et custom-protocol 1m33, SHA `1C3872719DA0E8A19CA5B51E5096F219D03BF4CF8FED39A11BD1A4AAD3567074`, WASM réellement servi `CE7A9BFDB4378664531D6299577068BB89317C4C3186695934DB99DB7798DFBD` vérifié dans les quatre pilotes.

STU14 vérifié localement : sur la copie Camp, personnage Guide sélectionné, retour dialogue après onglet quête conserve le défilement 114→114 et le texte du brouillon non appliqué. Depuis la réplique vers la porte d87c8e90… l'identité et le focus correspondent ; retour à la réplique conserve le brouillon. Retour carte conserve même marqueur sélectionné, cap 329°, axes et position projetée 509/238 px. La pose complète de caméra, lien cassé et réouverture d'un brouillon durable restent hors preuve. Relevés vérifiés par Codex et Luna. [STU-14](../../Preuves-et-analyses/suite/STU-14/20261223-contexte/RAPPORT.md).

STU24 : index des usages 14/14 + rejeux indépendants ciblés 2/2. Le Studio refuse réellement la suppression de la porte avant application, nomme autorisation et commande du script ainsi que le choix dialogue ; identité de sélection conservée. Le remplacement de porte compatible/incompatible dans deux quêtes et l'annulation groupée ne sont pas démontrés, statut en revue. REC22 localisation : refus budget en français, lien d’instruction présent, correction et sauvegarde locale réussies, même WASM. RPG13 aperçu temporaire réussi à 3,5 m, coût 7 endurance, ancien résultat invalidé, refus à 1 m avec cause française. Le délai de réutilisation et les coûts dans le jeu exporté restent ouverts. [STU-24](../../Preuves-et-analyses/suite/STU-24/20261223-suite-preparation/RAPPORT.md), [REC-22](../../Preuves-et-analyses/suite/REC-22/20261223-reprise/RAPPORT.md), [RPG-13](../../Preuves-et-analyses/suite/RPG-13/20261223-reprise/RAPPORT.md).

23 décembre 2026 — MON12 vérifié localement sur la recette moteur et les commandes de terrain existantes. `terrain_border_replay::brush_crosses_two_chunks_and_undo_redo_preserve_seam` 1/1 + rejeu indépendant 1/1. Trait de −12 à +12 m à z=−32, hausse, lissage et matériau au travers des secteurs (3,3)/(4,3). Les deux bordures ont positions, normales et poids matériaux identiques après chaque modification, annulation et rétablissement ; reconstruction partielle égale à la complète, secteur distant intact et document rouvert identique. Aucun geste pointeur Studio ni traversée du jeu exporté supplémentaire, aucune modification produit. [MON-12](../../Preuves-et-analyses/suite/MON-12/20261223-dossier/RAPPORT.md).

23 décembre 2026 — MON14 vérifié localement sur la génération existante. `vegetation_reserved_areas::reserved_path_building_and_zero_density_band_survive_replay` 1/1 + rejeu indépendant 1/1. Le témoin synthétique suffisamment large contient avant exclusions de la végétation sur sentier, bâtiment et bande ; après exclusions, aucune instance dans les emprises et après le masque de densité nulle, aucune dans la bande. Générations répétées identiques, végétation extérieure présente. Masque canonique directement préparé par le test, pas de nouveau geste de pinceau Studio ni contrôle graphique. Vérificateurs Codex et Luna pour les deux actions. [MON-14](../../Preuves-et-analyses/suite/MON-14/20261223-dossier/RAPPORT.md).

23 décembre 2026 — MOT13 exécution réelle sur `world-sketch-visual-valley` natif/WebGPU, même niveau High et 5 empreintes de sources/politique identiques, GPU et application du plan prêts, aucun écart de capacités effectives, bloqueurs/substitutions/domaines. Soumissions observées différentes (natif 501 maillages/8 matériaux/79 pipelines, Web 502/9/68). Captures inspectées, natif vue aérienne 1920×1080, Web vue au sol 1600×900 : caméra/heure non alignées, différence de rendu non attribuable à la seule plateforme, parité visuelle non qualifiée. PID 11040 et 64476 fermés, statut en revue. [MOT-13](../../Preuves-et-analyses/suite/ART-12/20261223-reprise/RAPPORT.md).

23 décembre 2026 — REC13 vérifié localement sur la conséquence interzone existante via inventaire. Le test `linked_solo::transferred_seal_unlocks_destination_choice_and_door_after_resume` est renforcé pour comparer le journal (quête active, texte non vide), le dialogue après choix et la reprise de checkpoint. Sans sceau, choix et porte refusés sans mutation ; avec sceau transféré, porte ouverte et quête active, choix initial consommé, journal et dialogue identiques après reprise, inventaire conservé. Test 1/1 et rejeu indépendant 1/1, 0,02 s chacun, aucune modification produit propre à REC13. Le transfert général de faits/variables entre cartes et le trajet graphique du scénario exporté restent distincts et non démontrés. [REC-13](../../Preuves-et-analyses/suite/REC-13/20261223-reprise/RAPPORT.md).

23 décembre 2026 — RPG13 vérifié localement : l’aperçu auteur Wave5 affiche la portée 3,5 m, le coût de 7 endurance et la durée d’incantation, efface le résultat après retouche, puis explique le refus hors portée à 1 m. Après sauvegarde réelle de la carte (tête `270a1e951afb48061c50b0712d1f153468e5e324355ed19f4b4888bf4b20fbba`), l’export du Studio réussit, 3 cartes, paquet SHA `37ab8f6b32e4568d6dd9db05fc914a08fefbd2a241d5257763d6f250550adb61`, archive Camp `bd1108fc85d864610200e8732bccd61aa306848828ec3d796aaaa888eec1a132`. Admission module-check puis `forge_delivery::module_runtime::load` du même paquet et `GameSession::execute(UseAbility)` sur le document admis : receipt AbilityUsed et endurance 100→93, portée 3,5 m et coût 7 confirmés. Test opt-in 1/1 + rejeu indépendant 1/1 (3,73 et 3,57 s). Paquet exact préservé. Le jeu graphique installé et le cooldown par capacité, absent du contrat, restent distincts. Vérificateurs Codex et Luna. [RPG-13](../../Preuves-et-analyses/suite/RPG-13/20261223-reprise/RAPPORT.md), [module](../../Preuves-et-analyses/suite/RPG-13/20261223-reprise/module-rpg13.orpmod).

26 décembre 2026 — Reprise STU24, branche Rust, Windows. Le manifeste du lot 6 correspond aux 3 629 entrées de compilation, build Web réutilisé avec succès et shell Windows recompilé avec la configuration partagée. Exécutable `0C2227DF86C25C1DFBE0CF22AE65E379651466D120D1159420EE93070285A1AA`, WASM servi `FC1F39A8424DDCBED1823DA642F8EA7ABE553C8939D5A3F1CD8EFAD3F825C9C5`. Domaine, deux tests de remplacement et de refus réussis, rejeu 2/2. Fixture synthétique via AuthoringHost, deux quêtes et quatre objets. Dans le Studio, la liste des cibles exclut les objets incompatibles, abandon de l’aperçu sans perte, quatre conditions transférées, annulation et rétablissement, sauvegarde puis réouverture. Le dialogue référence toujours la porte d’origine. La comparaison stricte du document a révélé un changement d’ordre de required_capabilities malgré les mêmes éléments. Les deux PID 31180 et 66148 ont été fermés. STU24 reste en revue avant correction et contrôle du document complet.

26 décembre 2026 — MON13 vérifié localement sur le moteur Windows et les commandes auteur existantes. Déplacement du point de contrôle de la rivière de x=6 à x=8 m, annulation, rétablissement, réouverture et refus des points confondus. La projection modifie le lit et préserve le point témoin à x=−8 m. La patrouille traverse le gué sur les colliders Rapier réels, avec contact au fond du lit et arrivée au-delà de x=15 m. La première fixture manquait de la ressource TerrainRuntimeBindings, corrigée dans le test seulement. Test 1/1 (1,29 s) et rejeu indépendant 1/1 (1,24 s), Luna et Codex. Aucun changement de code produit pour MON13. Geste graphique et trajet dans le jeu installé non démontrés. [MON-13](../../Preuves-et-analyses/suite/MON-13/20261226-franchissement/RAPPORT.md), [STU-24](../../Preuves-et-analyses/suite/STU-24/20261226-retarget/RAPPORT.md).

26 décembre 2026 — STU24 vérifié localement sur la carte synthétique à deux quêtes. Studio Web 21m31, Windows 1m24, manifeste 3 629 entrées `2294517BA9B0D8333A0EAC9683529E27251C3795EAB60648B36A5E433A04814F`, seule évolution constatée après lancement dans le test MON13 hors produit. Shell `2A747861B3004C04B960F4C57CC7CE3F1212554A27F187BF9E1DCF5E5B9BC007`, WASM servi `93754D75DB6A68CDD3A36EE91CD576570F0CC4797E58DE92DC3B465AA6DE945D`. Abandon et annulation sans perte, rétablissement puis sauvegarde et réouverture des deux quêtes. Les cibles incompatibles sont exclues et refusées par le domaine. L’ordre des capacités est désormais conservé. Comparaison stricte indépendante des deux archives et de leurs empreintes : seules quatre références de conditions changent, le dialogue et les autres données sont identiques. La nouvelle condition de destruction de porte est visible, prévisualisée puis abandonnée. Remplacement limité aux conditions de quête de la carte, sans modification de la porte d’origine, des scripts ou des passages entre cartes. Aucun test de jeu installé pour ce lot. Vérificateurs Luna et Codex. [STU-24](../../Preuves-et-analyses/suite/STU-24/20261226-retarget/RAPPORT.md).

26 décembre 2026 — LIV12 en revue. Le constructeur de deux jeux distincts, leurs profils et notices a passé le test natif 1/1. Le Studio Wave7 a réimporté le module historique Camp/Cour 1.0.6 dans un espace neuf et sauvegardé les deux cartes. L’original 8b74e5e5… et les têtes et archives des deux cartes correspondent. Le lanceur installé a démarré Camp en solo dans le profil isolé D:/temp/g8c6-2212, runtime prêt, projection image 64, fermeture normale à la deuxième demande, PID 59936/49492/49128 terminés. Relevé ponctuel sans connexion TCP externe du runtime, réseau du poste disponible. Il reste à qualifier le second jeu et l’essai en coupure réseau. [Réimport](../../Preuves-et-analyses/suite/LIV-12/20261223-reprise/RAPPORT.md), [Solo](../../Preuves-et-analyses/suite/LIV-12/20261226-solo/RAPPORT.md).

26 décembre 2026 — MON24, correction dans workspace/export.rs du caractère parasite dans le message localisant le passage. Le test vérifie maintenant le texte complet. Deux tests workspace_game_export réussis, build Windows 2m20 sur 3 629 entrées, shell `0F51931C3D802FCA25AB828CC17019D54D58FB847AA9D4C0D3375182A38436EE`, WASM Wave7 conservé (module export natif uniquement). Recette auteur en cours.

26 décembre 2026 — MON24 vérifié localement, Studio Windows 0F51931C… et WASM Wave7 93754D75… . Sur copie de recette, retrait du document gameplay de Cour par commande auteur autorisée. Export depuis Camp refusé avec « Camp · Arche → Cour » et indication Modules > Passages. Sélection explicite de la liaison, alerte de passage périmé, état sauvegardé préservé. Réactivation des règles de jeu sur Cour dans le Studio, sauvegarde puis export réussi du module à sens unique. Camp et la liaison restent identiques. SHA paquet `2c253543444bfb2c991b74181f6ef2e6262ccbe4960cde320188744ce12d3bf7`. Deux tests natifs et rejeu indépendant du défaut réussis, contrôle module-check des deux cartes avec correspondance exacte des têtes et archives. Luna et Codex. L’essai couvre l’arrivée absente et la réparation de la liaison existante, sans conclusion sur toutes les zones orphelines ni traversée en jeu installé. [MON-24](../../Preuves-et-analyses/suite/MON-24/20261226-reparation/RAPPORT.md).

26 décembre 2026 — RPG21 vérifié localement. Studio Wave7b, création sur copie Camp d’une caisse lançable de 10 kg, porte à 30 J, deux solutions et choix distincts. Annulation, rétablissement, sauvegarde révision 50, réouverture et export admis. Paquet `efbe0177a44fdd9c999f8f37b591e094bc3ee1e1ff106adc2eae546501973bad`, tête `96f519a238f7cc413733fbb529036c5f62030b9b5d9c530a06db7421a2217dce`, archive `2c6958f84b2643f2dae82a810d5de5c6729f583008d9f07a491f6fdd4a8c5beb`. Test opt-in du paquet exact avec le moteur commun, 1/1 en 4,74 s et rejeu indépendant 1/1 en 5,27 s. Lancer et observation de contact à 3 m/s : porte détruite et solution physique au journal. Négociation : porte ouverte et solution distincte. Après reprise, deux insignes dans chaque cas, seconde récompense refusée sans mutation. Contact fourni au domaine, sans preuve de collision graphique ni traversée du jeu installé. Vérificateurs Luna et Codex. [RPG-21](../../Preuves-et-analyses/suite/RPG-21/20261226-export/RAPPORT.md), [paquet](../../Preuves-et-analyses/suite/RPG-21/20261226-export/module.orpmod).

26 décembre 2026 — LIV12 vérifié localement pour le lancement solo sans service distant ni environnement de création. Deux projets distincts, Camp/Cour 1.0.6 et Jeu de qualification, parcs de ressources et profils Medium/High distincts, kit historique vérifié. Le second module e7c49b… a été réimporté et sauvegardé dans Studio Wave7b. Le premier lancement direct après installation CLI a échoué avec « unknown path ». Reprise via l’installateur original dans le profil neuf D:/temp/liv12-q-2612, Jouer.exe puis lanceur et runtime, projection prête image 65, tick 680, fermeture normale. Vérification indépendante des deux réimports sur les rapports des jeux installés : têtes et archives identiques, ready=true et exit_success=true, aucun arrêt forcé. Aucune connexion TCP externe établie au relevé des deux runtimes ; le réseau du poste est resté disponible, sans coupure matérielle ni contrôle continu de tous les protocoles. Le kit de livraison reste celui du 22 décembre. Luna et Codex. [Second projet](../../Preuves-et-analyses/suite/LIV-12/20261226-synth/RAPPORT.md), [Camp](../../Preuves-et-analyses/suite/LIV-12/20261226-solo/RAPPORT.md).

26 décembre 2026 — STU32 : retour depuis le jeu autonome observé sans nouvelle sélection, même cap 322°, mêmes axes, position de marqueur, révision et empreinte de workspace. Le focus est revenu sur BODY, d’où une correction ciblée dans authoring_native_game.rs en attente de recette. REC23 : essai temporaire de réaction de faction ajouté avec visibilité explicite, même tick, choix de dialogue et reçus. Test natif 1/1 réussi, contrôle du Studio en attente. [STU-32](../../Preuves-et-analyses/suite/STU-32/20261226-retour/RAPPORT.md).

26 décembre 2026 — MON11 vérifié localement sur la mesure du relief exporté. À partir du module Wave3 SHA A770973F… et de la carte procédurale admise (archive 4902B5E9…), le moteur de jeu génère les maillages et colliders. Les sommets et les rayons Rapier concordent à toutes les jonctions : X/Z (0,0), (20,0), (0,−20), altitudes 12, 18 et 24 m. Les deux distances horizontales mesurent 20 m et le nord pointe vers −Z. Test opt-in `exported_landmarks_match_mesh_and_heightfield` 1/1 en 0,52 s et rejeu indépendant sur cache neuf 1/1 en 0,62 s. Saisie transitoire, corrections métriques conservées. Pas de mesure de trajet joueur ni de rendu GPU dans cet essai CPU. Vérificateurs Luna et Codex. [MON-11](../../Preuves-et-analyses/suite/MON-11/20261223-calibration/RAPPORT.md).

26 décembre 2026 — SIM12 vérifié localement au niveau du moteur. Déplacement du mur de x=50 à x=10 m, annulation et rétablissement par commandes auteur, injection de la projection dans l’adaptateur existant et vérification de la synchronisation Rapier. Les deux tuiles affectées sont retirées puis reconstruites, les empreintes antérieures sont retrouvées à l’annulation et la tuile voisine conserve révision, jeton et empreinte. Le personnage franchit le trajet rouvert avec contact au sol. Rejet du calcul périmé 1/1, trajet 1/1 en 0,73 s et rejeu indépendant 1/1 en 2,86 s. Projection manuelle dans le test, sans contrôle du geste Studio ni jeu installé. Vérificateurs Luna et Codex. [SIM-12](../../Preuves-et-analyses/suite/SIM-12/20261226-annulation/RAPPORT.md).

26 décembre 2026 — Wave8 Studio, Web 25m49 et shell Windows 8m44 avec attente du verrou Cargo du test SIM12. Manifest 3 632 entrées SHA `19C009B30DD39754CE631C18E3C6FFE3BCD2D23FEF44FC18C58CB6FA733609C0`, seul delta constaté dans le test gameplay_navigation.rs. Shell `FB06B8C5B3C0E3F8B8D0D18C29965A7EC3C0C21A617F13006FA6ECFC616084F5`, WASM `94AA6F02CCE8B0607881CFCD5A4260111B19F9CAE74FB89192AAE99AE272D5CF`. Recettes STU32, REC23 et UX21 prévues sur ce candidat.

26 décembre 2026 — REC23 vérifié localement sur la simulation temporaire Studio Wave8. Test natif de l’essai de faction 1/1 et rejeu indépendant 1/1. Dans Camp, même tick, le Guide témoin de l’attaque du joueur contre la Sentinelle passe de 0 à −30. Le choix de dialogue sous condition d’opinion ≤ −1 devient disponible. Témoin masqué, aucun témoin retenu ni nouveau choix. Rejeu visible identique, carte révision 34 et empreinte du workspace identiques avant/après. PID 57208 fermé. Visibilité et contact fournis à la simulation, sans preuve de la fuite, de la perception physique ni de la séquence exportée. Vérificateurs Luna et Codex. [REC-23](../../Preuves-et-analyses/suite/REC-23/20261226-essai/RAPPORT.md).

26 décembre 2026 — STU32 vérifié localement pour lancement séparé et retour au Studio Wave8. Le jeu lancé depuis le personnage sélectionné (PID 60656) s’est fermé normalement. Le Studio (PID 65628) retrouve automatiquement le bouton « Lancer le jeu » avec le focus, le même Guide, le cap 329°, les axes, la position projetée 509/238 px, la révision 29 et la même empreinte du projet. Aucune resélection ni arrêt forcé. Rejeu du défaut avec un exécutable absent (PID 30852) : refus explicite, bouton disponible et focus rétabli. Luna et Codex. L’essai couvre le retour des contrôles, pas une traversée du gué : projection prête entre les images 19 et 87, bilan final ready=false malgré exit_success=true, motif « The native simulation or physical/visual projections are not ready ». Cet écart moteur reste à examiner. [STU-32](../../Preuves-et-analyses/suite/STU-32/20261226-retour/RAPPORT.md).

26 décembre 2026 — UX21 vérifié localement sur la WebView Studio Windows Wave8, PID 34160 terminé. Initialisation d’un espace neuf, création du projet, module et carte, activation des règles, application via Ctrl+Entrée et sauvegarde Ctrl+S, fermeture puis réouverture sur la même révision 2. Sélecteur atteint au clavier, Échap et retour par Shift+Tab puis Tab. Le premier pilote ne déclenchait pas l’initialisation avec Enter brut ; contrôle repris avec Espace et événements clavier CDP, sans clic, déplacement de focus programmatique ni clavier physique. Vérificateurs Luna et Codex. Lecteur d’écran, zoom et parcours complet sur les autres surfaces restent séparés. [UX-21](../../Preuves-et-analyses/suite/UX-21/20261226-clavier/RAPPORT.md).

26 décembre 2026 — STU32, diagnostic complémentaire. Le jeu se ferme normalement avec une simulation prête des images 22 à 159. À l’image 160, la simulation est suspendue au tick 1030 avec le motif host_simulation. La trace confirme l’activation initiale. La perte du contexte de rendu à la fermeture reste une hypothèse. [Diagnostic](../../Preuves-et-analyses/suite/STU-32/20261226-diagnostic-runtime/RAPPORT.md).

26 décembre 2026 — UX22 en revue. Dans le Studio Wave8 à 1600 × 900, sélection, refus de sauvegarde et succès après reprise restent distincts en gris et dans l’arbre d’accessibilité. Après refus, le focus se trouve sur BODY. Le lecteur d’écran réel, le zoom et les autres surfaces restent à contrôler. [UX-22](../../Preuves-et-analyses/suite/UX-22/20261226-accessibilite/RAPPORT.md).

26 décembre 2026 — MOT13 en revue. Sur la vue human_bridge à 0 s, les deux cibles High ont fourni des captures 1920 × 1080. Luna et Codex ont retrouvé sur 23 647 points hors surimpressions un écart moyen absolu de 0,366 sur 255 par canal. Sur 0,127 % des points, un canal diffère de plus de 16. Les plans incluent la génération de l’adaptateur et l’empreinte des capacités. Le trajet en mouvement et la comparaison des performances restent ouverts. [Comparaison](../../Preuves-et-analyses/suite/MOT-13/20261226-human-bridge/comparaison.json).

26 décembre 2026 — UX23 en revue. À 200 % sur les cinq dimensions, le focus de la propriété est masqué après réduction à 1920 × 1080 et 1280 × 720. À 720p, la barre inférieure recouvre aussi la prévisualisation. Le correctif CSS réserve la hauteur de l’inspecteur par défilement des commandes à partir de 540 px CSS et en dessous. [Essai initial](../../Preuves-et-analyses/suite/UX-23/20261226-zoom/RAPPORT.md).

26 décembre 2026 — UX32 et UX33 en revue. Le locuteur est déjà identifiable en solo et coopération. La cinématique sans locuteur affiche une ponctuation isolée. La persistance des préférences de sous-titres et le remappage de commandes exigent des choix de contrat. [Locuteur](../../Preuves-et-analyses/suite/UX-32/20261226-locuteur/RAPPORT.md) · [Profils](../../Preuves-et-analyses/suite/UX-33/20261226-profils/RAPPORT.md).

26 décembre 2026 — Wave9 Studio, 3 632 entrées, manifeste EEF795C28D5F71DA0EB0B8FAF7AAC9297EAF29CCEBE6AD0DC8D27E85D4F7AA6F. Shell 69DB3CAC5069C9FEB35D01C47AE859CAF4D8E73FA3E79AAA088DB3F74976F123, WASM Wave8 réutilisé. UX23, le centre du bouton de prévisualisation est accessible sur les cinq dimensions. À 720p son bord inférieur reste couvert. Le champ reste masqué après réduction à 1080p et 720p. Le pilote utilisait Alt au lieu de Maj pour le retour clavier. Reprise avec le modificateur corrigé.

26 décembre 2026 — ART22 en revue. Le changement de porte est immédiat, sans contact de la main. ART33 en revue. La reprise du texte à 50 ms est couverte. Les canaux indépendants et la synchronisation audio restent à établir. [ART-22](../../Preuves-et-analyses/suite/ART-22/20261226-contact/RAPPORT.md) · [ART-33](../../Preuves-et-analyses/suite/ART-33/20261226-reprise/RAPPORT.md).

26 décembre 2026 — MOT22 et MOT23 en revue. Les séries Camp présentent une transition chacune. Les témoins de trois allers-retours et de collision sur un objet masqué utilisent un acquittement graphique simulé. [MOT-22](../../Preuves-et-analyses/suite/MOT-22/20261226-reprise/RAPPORT.md) · [MOT-23](../../Preuves-et-analyses/suite/MOT-23/20261226-reprise/RAPPORT.md).

26 décembre 2026 — Moteur, 7 tests ciblés réussis sous Windows avec physics-rapier. UX11 utilise la virgule dans les métriques et distingue zéro de l’indisponibilité. UX32 affiche une réplique sans ponctuation orpheline en l’absence de locuteur. MOT22, trois allers-retours libèrent à chaque cycle 42 puis 24 entités et maillages, pour 191 832 puis 292 488 octets de maillage CPU. Le demi-tour pendant la préparation abandonne la demande sans publication. MOT23, le groupe reste visible lors du pivot et le même collider Rapier reçoit les rayons avant, pendant et après masquage. Mesures graphiques en mouvement et revue visuelle encore ouvertes. Binaire forge_engine-f7fc47b788790417.exe SHA-256 6FF911098C662E48919FDF4B68BE4FA88D554D40C967EF718B6686885DD30E8B.

26 décembre 2026 — STU33 en revue. Le diagnostic d’une sortie conditionnelle ouvrait la bonne réplique sans sélectionner le choix. Le correctif moteur identifie la sortie unique lorsque le trajet peut ensuite finir sans autre condition. Le rejeu Studio et jeu reste requis. [STU-33](../../Preuves-et-analyses/suite/STU-33/20261226-diagnostic/RAPPORT.md).

26 décembre 2026 — UX23, le pilote corrigé utilise Maj+Tab et contrôle les quatre coins. L’essai temporaire a réussi aux cinq tailles avec une réserve du dock et une remise en vue du champ après redimensionnement. Wave10 en compilation, manifeste B37E940D65509B88DAF92122F5EE3F9FCC8ED3EB12F3484E673241D62A042160, 3 632 entrées. Le retour de focus de Sauvegarder et Lancer le jeu utilise le même contrôle. [UX-23](../../Preuves-et-analyses/suite/UX-23/20261226-zoom/RAPPORT.md).

26 décembre 2026 — MOT22 et MOT23, rejeu indépendant Luna 2/2 sur le même binaire. Les quantités libérées, les maillages résidents et le contact à 8,5 m sont retrouvés. MOT24 en revue, mesures historiques et profils globaux, sans isolation actuelle des effets. [MOT-24](../../Preuves-et-analyses/suite/MOT-24/20261226-reprise/RAPPORT.md).

26 décembre 2026 — ART13 en revue. Dans Camp, la porte ouverte perd son volume visible et son collider. L’action devient « Fermer Porte ». Le modèle distingue ouvert et fermé. La lisibilité de jour et de nuit, en gris et sans audio, reste à contrôler. [ART-13](../../Preuves-et-analyses/suite/ART-13/20261226-camp/RAPPORT.md).

26 décembre 2026 — STU33, 6/6 tests moteur réussis puis rejoués par Codex. L’assertion de suppression vérifie les deux diagnostics par identité indépendamment de leur ordre. Le diagnostic reste structurel. La preuve réelle exige le refus du choix en jeu puis son acceptation après correction. [Moteur](../../Preuves-et-analyses/suite/STU-33/20261226-moteur/RAPPORT.md).

26 décembre 2026 — ART23, 1/1 test réussi et rejoué après initialisation du groupe de tâches Bevy. La phase, les poids et les cycles des animations restent identiques au témoin durant le masquage et au retour du maillage. La visibilité commandée par la caméra et le contrôle visuel des pieds restent ouverts. [ART-23](../../Preuves-et-analyses/suite/ART-23/20261226-visibilite/RAPPORT.md).

26 décembre 2026 — MON22 en revue. Quatre essais de passage réussis et rejoués. Sous 1,85 m, le gabarit de 1,80 m passe et celui de 1,90 m s’arrête au linteau au tick 34. Trois marches de 0,15 m sont franchies par les deux joueurs après recul de la première de 0,60 m et retrait du sol synthétique superposé. La cause de l’échec initial reste à isoler. L’escalier est une fixture physique. [MON-22](../../Preuves-et-analyses/suite/MON-22/20261226-gabarits/RAPPORT.md).

26 décembre 2026 — Wave10 compilée sur le checkout partagé. Web release 33 min 08, shell Windows 2 min 28. Shell CFDD7BF1D7B288DA0D725851C783CF95EBE115FD3760AB13E4E4028EBA57C75C, WASM 2CD472A635A4825485DF685ED209E7C1EA5B31F24893B91084595F5D2F9DC8B8. Depuis le manifeste de départ, formatage du dock, assertions de dialogue, tests de passage et d’avatar. La nouvelle matrice de qualification commence à 1080p. Les 47 contrôles de capture et de mise en page passent, ainsi que l’autotest PowerShell de la fenêtre Studio. [Matrice](../tooling/UX_UI_SYSTEM.md#résolutions-de-test-du-projet).

26 décembre 2026 — UX22 et UX23, Wave10. Les neuf captures en gris confirment les trois états de sélection, refus et succès sur les trois formats. Le focus revient à Sauvegarder après le refus et la reprise. Un premier essai UX22 avait utilisé la taille initiale de la fenêtre, puis le pilote a été corrigé pour imposer les trois dimensions. Le lecteur réel reste à éprouver. UX23, les quatre coins du champ actif et de la prévisualisation sont visibles à 200 % en émulation CDP, clavier aller et retour et empreinte inchangée. Le zoom natif est resté à 100 % et la saisie longue reste à contrôler. [UX-22](../../Preuves-et-analyses/suite/UX-22/20261226-accessibilite/RAPPORT.md) · [UX-23](../../Preuves-et-analyses/suite/UX-23/20261226-zoom/RAPPORT.md).

26 décembre 2026 — MOT31 en revue. Premier trajet High, écran 1920 × 1080, plan stable, 326 intervalles sur 360 ticks. Moyenne 18,302 ms, p95 17,688 ms, 1 % low 6,77 images/s. La capture externe a échoué. Les pointes de 264 et 207 ms restent à caractériser. [MOT-31](../../Preuves-et-analyses/suite/MOT-31/20261226-high/RAPPORT.md).

26 décembre 2026 — STU33 vérifié localement sur la correction du dialogue. Le Studio Wave10 sélectionne le choix exact. La révision 40 refuse le choix au terme du trajet, quête disponible et porte fermée. Après correction de la seule condition, annulation et rétablissement, la révision 43 est sauvée et rouverte avec le choix voisin intact. Le même trajet active la quête et ouvre la porte. Rejeu indépendant Luna réussi, reçu unique et sortie normale. Les deux exports ont été lancés directement. La navigation via le launcher, le contrôle du brouillon et le cas de suppression dans le Studio restent hors de cette preuve. [STU-33](../../Preuves-et-analyses/suite/STU-33/20261226-wave10/RAPPORT.md) · [Rejeu](../../Preuves-et-analyses/suite/STU-33/20261226-rejeu/observations.jsonl).

26 décembre 2026 — STU34 en cours. L’annulation est demandée par identifiant de session. Le paquet est préparé dans un dossier temporaire, puis publié par renommage après contrôle de la demande. Le dernier module et son reçu sont conservés. Une écriture commencée peut se terminer avant le nettoyage. Deux tests natifs passent, dont annulation après écriture, refus d’un identifiant périmé, nettoyage, rejeu et demande tardive. Check-UX sans avertissement. Wave11, 3 633 entrées, manifeste 1DF17320658E0206D93CD635EF95004645767524883D4A1A92744DF99660B229. La compilation Web et la recette des deux parcours restent à confirmer.

26 décembre 2026 — MOT31, aucune nouvelle mesure au deuxième départ. Les cinq préparations ont les mêmes nombres de pipelines, mais la génération finale est passée de 22 à 21. Le pilote a arrêté la mesure sur divergence d’empreinte. [Diagnostic](../../Preuves-et-analyses/suite/MOT-31/20261226-high/RAPPORT.md).

26 décembre 2026 — STU34 Wave11. Compilation Web réussie, WASM C84A4AFDBE2E02FDC25FAF018CBFA388ED1615995F1C9D6A54120EE7A1B4311E. L’appel implicite de Lancer le jeu a été raccordé à l’opération d’export après l’erreur de compilation native. Shell 1731BD4453A4B7B4A510BFC5C161A1E360B9C092BCB094AFCA17A7AE6226D1CA, manifeste natif 5F892B59D705A99C4E92DCE441767CFEF44453C85EA1801E04622A40776F612E. Le test d’annulation est rejoué indépendamment. Les trois cartes du module STU33 sont réimportées et réexportées avec les mêmes têtes. Le premier pilote s’est arrêté avant l’annulation faute d’import de readFile.

26 décembre 2026 — STU34 en revue. Le premier clic sur Annuler l’export a publié un paquet supplémentaire. Le manifeste Tauri et la capacité locale manquaient pour cancel_export. Après correction, le test ACL réussit et la commande répond true. Les 136 entrées du dossier d’export restent identiques, le reçu reste actif et aucun dossier temporaire ne subsiste. Le préfixe Tauri affichait un refus devant la confirmation. Wave12, traitement du message exact commun aux deux panneaux, 3/3 tests natifs et Check-UX sans avertissement. Manifeste 4271ABC170F4AF797EEFA8594FF92455738ED4858D752C9D3A695083147A26C4. [Annulation](../../Preuves-et-analyses/suite/STU-34/20261226-wave11-acl/RAPPORT.md).

26 décembre 2026 — STU34 Wave12, shell E167D83E67D24D1DCD0A8B49F22259D3CF2EB9480B66C4F9F6B511D189587BDC, WASM D8818CC3EBCA4EE7256BFB3B0DBFDD4D1683763670E139BD53649A9EBE52563A. Le Studio confirme l’annulation du second export du module et conserve le reçu. Les 170 entrées du dossier, le workspace et le module importé sont identiques avant et après. Confirmation visible aux trois résolutions entre 1080p et 4K. L’export du jeu sur cette même révision, l’installation et la fermeture du jeu restent en revue. [STU-34](../../Preuves-et-analyses/suite/STU-34/20261226-wave12/RAPPORT.md).

26 décembre 2026 — UX-23 en revue. Le zoom natif à 200 % fonctionne sur Wave12. Le champ actif, les quatre étapes au clavier jusqu’à la prévisualisation et le retour depuis Sauvegarder restent visibles lors de la réduction de 4K à 1080p. [Mesures et captures](../../Preuves-et-analyses/suite/UX-23/20261226-zoom/wave12/RAPPORT.md).

26 décembre 2026 — IA-32 en revue. Les propositions nouvelles dont les conditions empêchent de terminer une quête sont refusées avant application. Après réouverture, les deux solutions antérieures et la variante qui les combine fonctionnent séparément. 11 tests réussis, un essai sur archive fournisseur ignoré. Reste la correction ciblée d’une condition déjà enregistrée. [Essai sans fournisseur](../../Preuves-et-analyses/suite/IA-32/20261226-conditions/RAPPORT.md).

26 décembre 2026 — MOT-13 en revue. Les deux empreintes de la vue fixe High sont reproduites à partir des mêmes réglages effectifs. L’identité et la génération de l’adaptateur expliquent leur différence. Les cinq substitutions sont communes. [Comparaison](../../Preuves-et-analyses/suite/MOT-13/20261226-human-bridge/RAPPORT.md). La [revue indépendante IA-32](../../Preuves-et-analyses/suite/IA-32/20261226-conditions/REVUE-INDEPENDANTE.md) confirme les 11 essais locaux.

26 décembre 2026 — STU-34 vérifié localement sur la copie 44. La sélection des trois cartes dans le Studio lève le refus d’export partiel sans modifier leur contenu. La normalisation du dossier temporaire Windows rétablit la publication locale. Le module réimporté et celui du jeu sont identiques, SHA-256 88a255a56131a1d3bfbad704374680af8eb306406c334dc3cf6eace5d6c2e7cc. Les 419 fichiers installés sont conformes. Depuis Jouer, projection prête à l’image 67, 638 pas et sortie normale en Ultra sur le profil court D:/temp/s34/p. Réserve ouverte sur le premier profil, où le jeu quitte après détection Vulkan, y compris en High. Le changement simultané du chemin et du profil empêche d’isoler la cause. [Revue des deux exports](../../Preuves-et-analyses/suite/STU-34/20261226-jeu/REVUE-INDEPENDANTE.md) et [annulation](../../Preuves-et-analyses/suite/STU-34/20261226-wave12/RAPPORT.md).

26 décembre 2026 — MON-22 en revue. Les deux tailles de personnage rencontrent l’obstacle invisible du seuil au pas 30 et s’arrêtent au pas 31, sans contact avec le linteau. Le retrait du seul obstacle rétablit le passage. Cinq essais moteur réussis et contre-épreuve rejouée indépendamment. [Mesures](../../Preuves-et-analyses/suite/MON-22/20261226-gabarits/RAPPORT.md).

26 décembre 2026 — UX-23 vérifié localement sur les panneaux du Studio, zoom natif 200 % à 1920 × 1080, 2560 × 1440 et 3840 × 2160. La saisie de 110 caractères est préservée, le focus et les commandes de prévisualisation et de validation restent visibles, le dernier des 131 objets est accessible. Aperçu abandonné sans mutation. À 1080p les repères PNJ recouvrent partiellement la boussole et les axes dans la vue 3D. La lecture vocale reste ouverte en UX-22. [Rejeu Wave13](../../Preuves-et-analyses/suite/UX-23/20261226-zoom/wave13/RAPPORT.md).

26 décembre 2026 — UX-11 en revue. Les valeurs d’inspection et de prévisualisation d’un bâtiment utilisent des virgules et distinguent chaque axe en mètres. Contrôle du zéro sur la porte et d’un décalage fractionnaire dans les tests Rust. Le contrôle des quatre parcours reste ouvert. [Bâtiment](../../Preuves-et-analyses/suite/UX-11/20261226-batiment/RAPPORT.md).

Candidat Wave13 du 26 décembre. Web release 44 min 57 s, WebAssembly A3AD7C601FB939C67CB5CB0B60192007872B7182F1CD0935EB90D9522D1DB4B4. Shell ADEEE3659C6E271FD5A6FED8E893035267F6E7DBB9BFC1A404B91610DD6626F9. Manifeste final AA4FCEAB323DE94DD7F4AB876F8A9A4E4C977FE7AC4F6AA4B327EB4917C6D523, 3 634 entrées identiques au contrôle final. Depuis le démarrage du build Web, seuls le fichier natif game_export_native.rs et le test moteur authoring_buildings_passage.rs ont changé, tous deux exclus du build Web. Cinq tests Studio ciblés réussis, dont annulation, refus d’un répertoire extérieur et valeurs du bâtiment. Check-UX signale une aide longue préexistante conservée dans Construire. [Rapport STU-34 sur le shell corrigé avec interface Wave12](../../Preuves-et-analyses/suite/STU-34/20261226-jeu/RAPPORT.md).

26 décembre 2026 — MOT-31 en revue. Les quatre profils ont été mesurés en mouvement à 1920 × 1080 après compilation. Les 48 transitions de plan concordent et les positions et la caméra sont identiques aux 322 pas communs. Aucune durée supérieure à 33,3 ms dans ces quatre séries. Les captures en mouvement et la comparaison complète des plans fixes restent ouvertes. [Mesures des profils](../../Preuves-et-analyses/suite/MOT-31/20261226-high/RAPPORT.md).

26 décembre 2026 — Charge GPU. Le propriétaire signale une saturation par le serveur IA. Les observations graphiques en charge non contrôlée ne permettent pas d’attribuer les temps au seul jeu. Les nouveaux essais 3D lourds sont suspendus. Aucun réglage du serveur n’a été modifié.

26 décembre 2026 — MOT-21 et MOT-24 en revue. Les 24 tronçons des quatre parcours existants donnent un maximum de p95 de 20,340 ms en Ultra entre les pas 61 et 120. Le relevé de réflexion Low précédait le trajet et a été écarté. La mémoire et les appels de dessin par tronçon restent inconnus. [Relevés](../../Preuves-et-analyses/suite/MOT-21/20261226-trajet/RAPPORT.md). MOT-31 reste en revue après invalidation temporaire pendant la [capture Low](../../Preuves-et-analyses/suite/MOT-31/20261226-high/RAPPORT.md).

26 décembre 2026 — UX-23, correction de la réserve de superposition. La boussole et les axes sont repositionnés dans la vue compacte. Six contrôles géométriques sans accélération réussis. Shell intégré 15E2163F… avec le WebAssembly Wave13, manifeste 17A6E4255D246F183C5953D8A1BE66E286F1AB29FDEB411F62093E93D0EBB7F1. Le clic et la scène intégrée restent à vérifier quand la charge le permettra. [Repères](../../Preuves-et-analyses/suite/UX-23/20261226-zoom/hud/RAPPORT.md). UX-22 en revue, sélection, refus et succès observés en gris via Windows à 1080p. Les tailles supérieures et les annonces vocales restent à établir. [Lanceur](../../Preuves-et-analyses/suite/UX-22/20261226-launcher/RAPPORT.md).

26 décembre 2026 — IA-35 en revue. Sur un même scénario, trois défauts isolés sont refusés et leur correction manuelle redonne les 3 809 octets du témoin. Rejeu indépendant réussi. La référence de destination est vérifiée, le franchissement physique et la correction guidée dans le Studio restent ouverts. [Cas isolés](../../Preuves-et-analyses/suite/IA-35/20261226-cas/RAPPORT.md).

26 décembre 2026 — IA-32 et IA-35 en revue. Les propositions qui terminent deux fois la même quête dans un seul choix sont bloquées avant revue. Les choix distincts restent possibles. Trois tests ciblés réussis et rejeu indépendant du doublon. [Prévention](../../Preuves-et-analyses/suite/IA-35/20261226-cas/RAPPORT.md).

26 décembre 2026 — IA-37 en revue. Deux branches de trois quêtes, deux cartes relues depuis les documents JSON à chaque reprise et deux résultats finaux distincts reproduits hors ligne. Le premier choix consomme un objet et l’autre objet détermine la troisième quête au passage de zone. Aucun ramassage de remplacement en B. Rejeu indépendant confirmé. La composition guidée par révisions, le refus d’un résumé périmé et le parcours exporté restent ouverts. [Scénario moteur](../../Preuves-et-analyses/suite/IA-37/20261226-deux-zones/RAPPORT.md).

26 décembre 2026 — Studio natif compilé après les corrections des repères et de la validation des propositions. SHA-256 DF349A139257198B09EA9A951CEB9DDE9632AA7E22A73CECC6FDE6F2933158AC. Manifeste 9D5D1CB03AFF4AC92F9287E4C2B29470F7094A7679944C8361D21BF3FDD14EE7. Code WebAssembly Wave13 réutilisé. Le contrôle des quêtes s’exécute dans le service natif. Aucun essai 3D supplémentaire.
