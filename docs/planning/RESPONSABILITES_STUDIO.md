# Responsabilités — Studio, monde, bibliothèque et assistance

Annexe de travail au [registre des actions](ACTIONS_FORGE.md). Les cellules décrivent le partage cible et les compléments à vérifier, pas une affirmation d'absence ou de réalisation. Les statuts et preuves restent dans le registre. « Aucun » signifie qu'aucune donnée propre au module n'est nécessaire à cette action. Les préférences joueur appartiennent au profil, pas au module. Les services communs incluent domaine, commandes, persistance et runtime selon leur rôle. Toute mutation auteur passe par les commandes, avec validation, révision, aperçu et annulation. Les formats persistants sont versionnés.

## STU — Studio et projets

Repères existants — [projets récents](../../apps/forge_studio/src/recent_projects_native.rs), [export jeu](../../apps/forge_studio/tests/game_export_native.rs), [registre et preuves](ACTIONS_FORGE.md#stu).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
|---|---|---|---|---|---|
| STU-11 | Cartographier les accès | Exposer commandes et capacités communes | Inventorier destinations, raccourcis et retour par profil | Aucun | Comparer chaque accès par profil |
| STU-12 | Création, récents, récupération | Ouverture sûre, identité et révisions des projets | Réunir parcours, rattacher projet déplacé, choisir brouillon | Contenu du projet conservé | Déplacer, récupérer sans écraser un brouillon récent |
| STU-13 | Sélection synchronisée | Identités stables et résolution des occurrences | Synchroniser recherche, arbre, scène et inspecteur | Identités des objets | Sélection filtrée depuis chaque vue |
| STU-14 | Documents liés | Résoudre références et contexte | Ouvrir puis revenir en gardant vue et modifications | Références entre documents | Parcours personnage, dialogue, quête, porte et retour |
| STU-21 | Valeurs héritées | Calculer source et exceptions | Montrer provenance et valeur locale | Modèles et dérogations | Comparer deux occurrences après réouverture |
| STU-22 | Édition groupée | Calculer cibles, protections et aperçu | Présenter nombre et exceptions avant application | Occurrences et valeurs | Comparer aperçu et diff appliqué |
| STU-23 | Détacher ou rétablir | Commandes inversibles d'héritage | Exposer détachement et restauration | Références et valeurs locales | Annuler, rétablir et rouvrir |
| STU-24 | Usages avant retrait | Rechercher références, valider remplacement | Montrer chaque usage et permettre abandon | Liens des contenus | Abandon sans perte et remplacement compatible |
| STU-31 | Reprise après interruption | Sauvegarde atomique, révision valide et brouillon distinct | Restaurer documents et historique disponible | Documents du projet | Interrompre, reprendre et comparer révisions |
| STU-32 | Essai séparé | Lancement isolé sans mutation des sources | Retrouver sélection, caméra et focus au retour | Contenu essayé. Partie séparée | Comparer vue et empreinte projet après essai |
| STU-33 | Erreur vers propriété | Diagnostic avec identité et chemin de cause | Naviguer vers propriété et corriger par commande | Conditions et contenu concernés | Rejouer dialogue bloqué puis corrigé |
| STU-34 | Deux exports | Export, validation, installation et import communs | Réunir réglages, état, annulation et reçus | Paquet du jeu et ressources sélectionnées | Réimporter module et installer jeu sans changer sources |
| STU-35 | Retrait des anciens accès | Préserver services et contrats requis | Comparer commandes et raccourcis puis retirer avec repli | Aucun | Projet neuf et existant, chaque profil et retour |

## UX — Ergonomie et accessibilité

Repères existants — [système UX](../tooling/UX_UI_SYSTEM.md), [commandes Studio](../../apps/forge_studio/src/workspace_controls/), [launcher](../../apps/forge_launcher/).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
|---|---|---|---|---|---|
| UX-11 | Lexique commun | Unités, états et erreurs cohérents | Employer termes et unités cohérents | Libellés de contenu propres au jeu | Comparer les quatre parcours |
| UX-12 | Actions et pertes | Valider opérations et préserver retour possible | Hiérarchiser action, annulation et confirmation | Aucun | Cible claire, abandon sans perte |
| UX-13 | États distincts | Distinguer erreurs d'accès, absence et chargement | Présenter état et reprise sans perdre saisie | Aucun | Provoquer chaque état et reprendre |
| UX-21 | Clavier et focus | Exposer actions sans dépendance souris | Ordre, raccourcis, sortie des fenêtres et retour focus | Aucun | Créer puis reprendre au clavier |
| UX-22 | Indices accessibles | Exposer états structurés aux surfaces | Doubler couleurs, noms et annonces accessibles | Textes et symboles de contenu si concernés | Gris et lecteur réel sur surfaces affectées |
| UX-23 | Densité et zoom | Fournir états et données sans imposer taille | Panneaux adaptatifs et focus visible | Aucun | 1080p, 1440p, 4K à 200 % |
| UX-24 | Commandes hôte | États de session, refus et reprise | Accès auteur pertinent. Launcher et jeu présentent le parcours joueur | Configuration de session du jeu | Refus invité et retour hôte au clavier |
| UX-31 | Traductions | Résolution des clés, variables, pluriels et langue de secours | Éditer et vérifier textes et traductions | Ressources linguistiques du jeu | Traduction longue et clé absente |
| UX-32 | Sous-titres | Affichage et préférences persistantes, identification du locuteur | Auteur renseigne locuteurs et textes | Répliques, voix et identité du locuteur | Deux voix sans son après relance |
| UX-33 | Commandes et confort | Profil joueur versionné, conflits et valeurs par défaut | Configurer actions disponibles si nécessaire | Actions et éventuels réglages par défaut | Conflit, relance et restauration du profil |
| UX-34 | Remède à l'erreur | Erreur typée, cause et possibilité de reprise | Présenter remède avant détails, garder saisie | Aucun | Refuser sauvegarde puis corriger et renouveler |

## MON — Terrains, bâtiments et zones

Repères existants — [génération terrain](../../crates/forge_world/src/terrain_generation/mod.rs), [brosses](../../crates/forge_world/src/terrain_brush.rs), [passages de bâtiment](../../crates/forge_engine/src/authoring_buildings_passage.rs), [eau](../../crates/forge_engine/src/water/authoring.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
|---|---|---|---|---|---|
| MON-11 | Croquis à l'échelle | Conversion métrique et génération déterministe | Calibrer repères et prévisualiser relief | Recette terrain et échelle | Mesurer mêmes repères dans jeu exporté |
| MON-12 | Brosses | Mutation multi-secteurs, raccords et inverse | Régler hauteur, lissage et matériaux | Modifications terrain | Trait sur frontière, annulation et réouverture |
| MON-13 | Courbes éditables | Générer eau, routes et collisions depuis courbes | Éditer points et prévisualiser | Courbes, profils et placements | Déplacer point et traverser gué exporté |
| MON-14 | Biomes et exclusions | Appliquer masques et densités à génération | Peindre et inspecter masques | Recette, graines et zones réservées | Sentier et bâtiment libres après reconstruction |
| MON-21 | Assemblage | Règles d'accrochage et transformations | Poser, tourner et assembler les pièces | Bâtiment, étages et pièces | Alignement après rotation et réouverture |
| MON-22 | Gabarits | Collisions et test de franchissement selon personnage | Visualiser limites, escaliers et alertes | Géométrie, collision et gabarits | Comparer personnages adaptés et trop grands en jeu |
| MON-23 | Liaisons aller-retour | Résoudre arrivée, cap et étage. Refuser obstacle | Éditer les deux sens et indiquer erreurs | Passages et points d'arrivée | Aller-retour, arrivée bloquée et reprise |
| MON-24 | Accessibilité avant export | Valider références et destinations | Naviguer vers liaison à réparer | Liens et destinations | Retirer arrivée, refuser export puis réparer |
| MON-31 | Identités de génération | Graine, version et identités stables | Afficher et gérer recette | Recette et références de quête | Reconstruire deux fois, comparer identités |
| MON-32 | Retouches protégées | Respecter masques et verrous | Verrouiller et visualiser exceptions | Masques, placements et retouches | Régénérer rive sans déplacer objets verrouillés |
| MON-33 | Recalcul local | Invalidation bornée et raccords de secteurs | Afficher périmètre affecté | Recette et retouches conservées | Comparer secteurs intacts et bordures |
| MON-34 | Rejeu complet | Restaurer, exporter et exécuter même état | Annuler, rouvrir et lancer parcours | Terrain, bâtiments et passages exportés | Franchir gué et moulin après reprise |

## BIB — Assets et bibliothèque

Repères existants — [politique du Vault et index](../ASSET_STORAGE_POLICY.md), [bibliothèque native](../../apps/forge_studio/src/asset_library_native.rs), [recherche sémantique](../../apps/forge_studio/src/asset_library_native/semantic.rs), [contrôles assets](../../crates/forge_assets/tests/governed_import.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
|---|---|---|---|---|---|
| BIB-11 | Rapprocher tâches et objets | Identités, variantes et LOD du catalogue | Consulter correspondances et manques | Aucun | Réconcilier tâches et objets sans double compte |
| BIB-12 | Lots et sources incomplètes | État de reprise et dépendances des lots | Montrer blocage et pièce manquante | Aucun | Reprise ignore éléments vérifiés |
| BIB-13 | Géométrie et pivots | Import et validation des unités, axes et assemblages | Prévisualiser, poser et corriger | Référence à la version retenue | Pose au sol et articulation aux dimensions attendues |
| BIB-14 | Matériaux et LOD | Transport et rendu des variantes et matériaux | Comparer rendu proche et distant | Versions d'assets retenues | Trajet et vues révélant manques |
| BIB-15 | Collisions en éditeur | Collisions et exécution dans jeu exporté | Poser et rouvrir dans éditeur existant | Placement et asset épinglé | Contacts en jeu sans altérer scène initiale |
| BIB-16 | Reprendre échecs | Classer défauts et reprendre traitements | Signaler famille et cause | Aucun | Rejouer familles en échec et compter placements jouables |
| BIB-21 | Provenance et droits | Manifeste, hash, dépendances et contrôle de diffusion | Montrer provenance et refus | Notices et dépendances des ressources livrées | Droit inconnu bloque diffusion |
| BIB-22 | Description des usages | Métadonnées de dimensions et contraintes | Saisir et rechercher par usage | Aucun | Distinguer arche traversable et décor plein |
| BIB-23 | Recherche sémantique | Index actif et classement explicable | Requête métier, variantes et absence de résultat | Aucun | Jeu de requêtes et couverture de l'index |
| BIB-24 | Révision épinglée | Résoudre version immuable et dépendances | Choisir révision et proposer mise à jour | Référence précise à l'asset | Ancienne scène inchangée après nouvelle révision |
| BIB-25 | Variante ou révision | Identités distinctes et historique | Exposer choix et filiation | Référence à variante et révision | Comparer identités après réouverture |
| BIB-31 | Publication par pilote | Publication atomique et reprise idempotente | Montrer état et erreurs de publication | Aucun | Interrompre puis reprendre sans doublon |
| BIB-32 | Index complet | Reconstruire et contrôler catalogue actif entier | Montrer résultat et erreurs | Aucun | Comparer fiches actives et résultats, exclure retraits |
| BIB-33 | Compteurs distincts | Agréger tâches, objets, placements et droits datés | Présenter indicateurs et date | Aucun | Réconcilier avec registre source |
| BIB-34 | Mutualisation | Déduplication vérifiée et restauration des références | Présenter usage et impact avant retrait | Références historiques préservées | Restaurer, vérifier retouches et mesurer volume |

## IA — Création assistée

Repères existants — [assistant natif](../../apps/forge_studio/src/native_assistant.rs), [tests fournisseur](../../apps/forge_studio/tests/assistant_provider_native.rs), [tests coordinateur](../../apps/forge_studio/tests/assistant_coordinator.rs), [recherche d'assets](../../apps/forge_studio/tests/assistant_asset_provider.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
|---|---|---|---|---|---|
| IA-11 | Fournisseur facultatif | Configurer secrets locaux, tester et gérer indisponibilité | Réglages, désactivation et parcours manuel | Aucune dépendance au fournisseur | Couper fournisseur puis continuer manuellement |
| IA-12 | Contexte ciblé | Résoudre sélection et ressources autorisées | Montrer et réduire contexte proposé | Seuls documents sélectionnés et autorisés | Inspecter données envoyées sans documents voisins |
| IA-13 | Droits des outils | Séparer lecture, mutation et autorisations | Présenter droit manquant | Données ciblées seulement | Lecture sans changement de révision, refus explicite |
| IA-14 | Réel et simulateur | Instrumenter fournisseur et données transmises | Identifier mode d'essai | Aucun | Comparer exécutions autorisées et traces |
| IA-15 | Changement fournisseur | Migration récupérable des profils et secrets locaux | Choisir fournisseur et restaurer réglages | Aucun | Interrompre migration et récupérer profil précédent |
| IA-21 | Périmètre avant envoi | Calculer contexte, budget et durée estimée | Montrer données, plafond et annulation | Contenu sélectionné pour contexte | Réduire puis annuler avant envoi |
| IA-22 | Simulation des commandes | Dry-run, droits, révision et verrous | Diff par objet et acceptation sélective | Objets proposés. Verrous respectés | Accepter une branche, comparer objets verrouillés |
| IA-23 | Proposition périmée | Revalider identités, révision et conflits | Expliquer conflit et relancer aperçu | Références et valeurs courantes | Retoucher entre aperçu et application. Refuser puis recalculer |
| IA-24 | Coupure et budget | Annulation, échéance, idempotence et reprise explicite | Montrer progression et état de reprise | Aucun | Réponse tardive sans application ni renvoi doublés |
| IA-25 | Groupe annulable | Transaction, validation des références et inverse | Revoir et appliquer le groupe | Réponse, objectif et porte | Référence absente bloque tout. Annuler et rétablir |
| IA-31 | Commandes communes | Même contrat validation, audit et inverse | Utiliser commandes partagées | Identités et données modifiées | Comparer Studio, CLI et IA sur même changement |
| IA-32 | Correction ciblée | Diagnostic et validation des chemins de quête | Proposer diff limité et conserver solutions | Conditions et branches concernées | Corriger cause enregistrée et rejouer les anciennes solutions |
| IA-33 | Mesurer bénéfice | Fournir mesures et parcours comparables | Accompagner les deux parcours auteur | Deux aventures équivalentes | Revue aveugle, temps actif, attente, corrections et qualité |
| IA-34 | Identifiants du projet | Résoudre identités canoniques et anciennes propositions | Montrer correspondances et conflits | Identifiants existants | Relire anciennes propositions sans doublon |
| IA-35 | Détecter défauts | Diagnostiquer liens, accessibilité et récompenses | Relier chaque défaut à sa cause et correction | Portes, destinations et récompenses | Trois défauts isolés. Témoin intact après correction |
| IA-36 | Composer gué et moulin | Vérifier compatibilité, droits, collisions et régénération locale | Présenter substitutions et périmètre avant application | Ressources et recette retenues | Changer rive seule en conservant retouches |
| IA-37 | Trois quêtes liées | Lire faits et révisions réels, valider dépendances | Composer par étapes et revoir les changements | Quêtes, décisions et deux zones | Reprise hors ligne. Première décision affecte troisième quête |
| IA-38 | Univers indépendant | Exécution et export autonomes sans fournisseur | Créer second jeu avec outils génériques | Identité, contenu et ressources propres | Exporter et lancer sans Tidewater ni fournisseur |
