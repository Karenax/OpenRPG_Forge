# Responsabilités — sauvegardes, réseau et livraison

Annexe de travail au [registre des actions](ACTIONS_FORGE.md) : les colonnes décrivent les responsabilités et les compléments à examiner, sans affirmer que chaque capacité manque ni modifier les résultats déjà obtenus. Le moteur inclut les services communs et le runtime. Les fonctions destinées au joueur ou à l’hôte passent par le launcher du jeu, celles de l’auteur par Studio. Le module fournit des données et réglages, jamais une implémentation spécifique du moteur. Les contrôles proposés complètent les preuves existantes. Ils ne changent aucun statut ni verdict de gate.

Les reports SAV-34, LIV-24, LIV-25 et LIV-33 restent en vigueur. REF est une préparation technique : Gate 9 n’est pas ouverte au développement. Les décisions structurelles et les retraits restent soumis à leurs conditions propres.

## SAV — Sauvegardes et campagnes

Points d’appui — [tests de sauvegarde](../../crates/forge_gameplay/tests/save_integrity.rs), [runtime](../../apps/forge_runtime/), [launcher](../../apps/forge_launcher/src/).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| SAV-11 | Isoler les espaces | Distinguer stockage projet, essai et campagne. Écriture explicite. | Lancer l’essai sur état isolé et indiquer son contexte. | Données initiales, sans dossier de sauvegarde imposé. | Abandonner l’essai et comparer sources et campagne. |
| SAV-12 | Identifier la reprise | Vérifier identités et versions avant écriture. | Signaler incompatibilité en test et à l’export. | Identités et versions déclarées des zones et dépendances. | Refuser une révision incompatible sans mutation. |
| SAV-13 | Exclure les ouvertures simultanées | Verrou de campagne et refus explicite au second hôte. | Éviter qu’un playtest prenne la campagne réelle. | Aucun rôle propre. | Deux ouvertures simultanées, puis libération contrôlée. |
| SAV-21 | Confirmation durable | Journal, identifiant d’opération et déduplication avant confirmation. | Présenter les erreurs de sauvegarde en essai. | Récompenses et effets identifiés par données. | Coupures avant et après confirmation et répétition. |
| SAV-22 | Reprise après panne | Écriture atomique, intégrité, dernière copie saine et erreur réelle. | Montrer l’échec en essai. | Aucun mécanisme de réparation propre. | Disque plein, interruption et corruption. |
| SAV-23 | Migration sur copie | Lecteurs versionnés, validation et migration sans écraser l’original. | Prévisualiser les écarts et refus lors de la migration. | Versions et références migrables déclarées. | Comparer références et récompenses. Original intact. |
| SAV-24 | Transfert durable | Préparer destination, enregistrer état et confirmer une seule arrivée. | Définir les passages et points d’arrivée. | Zones, points et conditions d’arrivée. | Couper le transfert d’un groupe dispersé puis reprendre. |
| SAV-31 | Réconciliation invité | Autorité serveur sur identité, position et inventaire. Retirer présence périmée. | Tester un retour avec état ancien. | Contenus référencés par la campagne. | Reconnecter une copie ancienne sans doublon. |
| SAV-32 | Restauration hôte | Autoriser l’hôte, arrêter proprement et identifier le point restauré. | Tester le scénario de reprise. | Aucun rôle propre. | Comparer les effets confirmés avant et après arrêt. |
| SAV-33 | Retour de version | Vérifier compatibilité jeu, modules et sauvegarde avant ouverture. | Montrer les dépendances de version lors de l’export. | Déclarer versions et compatibilités. | Protéger la campagne récente et ouvrir la compatible. |
| SAV-34 | Lecteurs historiques | Conserver les lecteurs jusqu’à décision et preuve de remplacement. | Expliquer les formats refusés. | Archives et versions effectivement prises en charge. | Relire les archives. Documenter le refus et la restauration. Report maintenu. |

## RES — Coopération et serveur

Points d’appui — [coopération du launcher](../../apps/forge_launcher/src/cooperative.rs), [invitations](../../apps/forge_launcher/src/cooperative/invitation.rs), [métriques](../../apps/forge_launcher/src/cooperative/metrics.rs), [plan Gate 8](GATE8_IMPLEMENTATION_PLAN.md).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| RES-11 | Référence solo | Exécuter simulation et sauvegarde sans dépendance au rendu serveur. | Préparer le trajet reproductible. | Marche, rencontre, quête et passage configurés. | Chronométrer le trajet et sa reprise sur candidat fixé. |
| RES-12 | Choisir le transport | Comparer transports et interaction sur serveur autoritaire. | Fournir un jeu exportable pour l’essai. | Même scénario et versions sur les postes. | Deux clients installés distincts, latence et maintenance. |
| RES-13 | Mouvement distant | Anticipation, correction et interpolation paramétrées. | Préparer parcours et obstacles. | Géométrie et données identiques. | Mesurer affichage local, confirmation, distant et écart. |
| RES-14 | Charge à quatre | Borner simulation, réplication et persistance. | Préparer rencontre reproductible. | Rencontre et sauvegarde de référence. | Mesurer budgets par poste à quatre. |
| RES-15 | Capacité à huit | Mesurer saturation sans relever la capacité garantie. | Préparer scénario de charge. | Même contenu de référence. | Distinguer essai à huit et verdict à quatre. |
| RES-16 | Charge répartie | Mesurer simulation et réplication selon proximité. | Placer les situations concentrée et dispersée. | Zones et objets identiques entre essais. | Comparer joueurs simulés et graphiques. |
| RES-21 | Admission | Contrôler identité serveur, invitation, version et places. Refus typés. | Déclarer compatibilités du jeu. | Identité et versions des modules. | Code invalide, complet et module différent. |
| RES-22 | Retour autorisé | Lier joueur, personnage et invitation. Expiration et révocation. | Configurer les paramètres de session exposés. | Identités de personnages et données de campagne. | Refuser invitation expirée. Reprendre en cours. |
| RES-23 | Droits et quotas | Valider messages, tailles, débit et rôles avant effet. | Tester erreurs et permissions en essai. | Capacités et données déclarées. Aucun droit système implicite. | Messages invalides bornés et administration réservée. |
| RES-24 | Commandes hôte | Présence, expulsion, arrêt explicite et sauvegarde via services communs. | Tester les parcours d’hébergement. | Aucun rôle propre. Launcher expose les commandes à l’hôte. | Fermer la fenêtre, puis arrêter et avertir les joueurs. |
| RES-25 | Mesures hôte | Exposer compteurs et indisponibilité explicite. | Accès aux diagnostics de test. | Aucun rôle propre. Launcher présente les mesures utiles. | Comparer aux relevés système. |
| RES-26 | Invitations | Gérer renouvellement, anciennes adresses et compatibilité des codes. | Tester les parcours et refus. | Aucun rôle propre. | Ancienne adresse refusée. Invitation valide encore lisible. |
| RES-31 | Réseau dégradé | Déduplication, ordre, reprise et convergence. | Préparer un scénario reproductible. | Même scénario partagé. | Perte, désordre, doublon et coupure. |
| RES-32 | Deux accès Internet | Documenter routes et limites réellement prises en charge. | Produire le jeu et les configurations d’essai. | Version identique sur les deux installations. | Entrée, jeu, départ, retour. Horloges et incertitude. Blocage maintenu. |
| RES-33 | Hôte et dédié | Fournir mode sans rendu et mesurer coût d’administration. | Configurer et exporter les options utiles. | Même contenu et charge. | Deux heures stabilisées, CPU, mémoire et délais. |
| RES-34 | Fournisseur défaillant | Service facultatif borné et asynchrone. Simulation indépendante. | Prévoir texte local et test fournisseur simulé. | Texte auteur local disponible. | Latence, absence, concurrence et réponse périmée. |
| RES-35 | Parcours installé complet | Cohérence identité, sauvegarde et état autoritaire. | Exporter une version unique. | Quêtes, objets et zones de l’essai. | Séparation, reconnexion et reprise après arrêt. |
| RES-36 | Charge et renouvellement | Réserver et renouveler places sans perdre les droits valides. | Préparer le scénario de charge. | Même jeu et données. | Reprise sous charge et invitations valides. |
| RES-37 | Étude d’indice facultatif | Étudier service sous contrôle hôte sans dépendance de sauvegarde. | Auteur définit texte et éventuelles variantes. | Indice local autorisé. | Vérifier confidentialité et fidélité avant décision. Aucune activation implicite. |

## LIV — Export, lanceur et mises à jour

Points d’appui — [export jeu Studio](../../apps/forge_studio/tests/game_export_native.rs), [formulaire d’export](../../apps/forge_studio/tests/game_export_form.rs), [installation](../../apps/forge_launcher/src/installer.rs), [maintenance](../../apps/forge_launcher/src/maintenance.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| LIV-11 | Deux exports | Produire module réutilisable et jeu installable par services communs. | Présenter format, contenu et destination avant export. | Identité et contenu sélectionnés. | Vérifier les deux parcours et leurs sorties distinctes. |
| LIV-12 | Jeu autonome | Résoudre dépendances, profils et notices. Installer sans Studio. | Saisir identité et réglages, réimporter le module. | Contenu, identité, profils et droits propres. | Deux jeux indépendants, réimport et démarrage hors ligne. |
| LIV-13 | Installation hôte | Distribuer runtime et serveur sans rendu, avec prérequis. | Configurer options et exporter. | Même jeu compatible sur chaque machine. | Installer sur deux machines. Serveur sans 3D. Blocage maintenu. |
| LIV-14 | Erreurs de connexion | Fournir erreurs typées et actions possibles au launcher. | Tester les messages dans le parcours exporté. | Aucun rôle propre. | Port occupé, adresse inaccessible et réseau absent. |
| LIV-21 | Mise à jour interrompue | Vérifier version, espace et reprise avant bascule. | Définir les métadonnées de version. | Version et dépendances déclarées. | Coupure et disque plein préservent l’installation jouable. |
| LIV-22 | Réparer et restaurer | Vérifier intégrité, réparer et restaurer version précédente. | Produire paquet et notices cohérents. | Versions et compatibilités des données. | Mise à jour incomplète. Campagnes et réglages conservés. |
| LIV-23 | Désinstaller | Séparer fichiers installés et données personnelles. | Déclarer identité stable du jeu. | Identité de jeu pour retrouver ses données. | Réinstaller et retrouver les sauvegardes conservées. |
| LIV-24 | Windows vierge | Installer et lancer sans dépendance implicite à l’atelier. | Fournir candidat identifié et entrées d’export. | Paquet du candidat exact. | Rejeu 063 distinct du 060. Report maintenu. |
| LIV-25 | Linux | Adapter et qualifier installation et maintenance selon plateforme. | Exporter les métadonnées et ressources utiles. | Contenu portable et droits. | Installer, lancer, maintenir et préciser limites. Report maintenu. |
| LIV-31 | Droits | Contrôler droits et provenance transitifs avant diffusion. | Exposer source du refus et choix de destination. | Déclarations de droits et notices par ressource. | Refuser une dépendance non autorisée avant sortie. |
| LIV-32 | Extensions | Valider capacités, versions, graphe et ordre avant activation. | Déclarer dépendances et signaler conflits. | Extensions déclaratives et versions. | Inversion d’ordre, cycle et capacité inconnue. |
| LIV-33 | Diffusion publique | Préparer intégrité, support et restauration pour décision. | Présenter droits et dépendances. | Autorisations et notices vérifiées. | Revue explicite avant diffusion. Report maintenu. |

## SOC — Architecture, formats et extensions

Points d’appui — [passerelle Aurora](../../crates/forge_aurora_bridge/), [contrats de commandes](../../PROJECT_CONTEXT.md), [plan de migration](MIGRATION_ROADMAP.md).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| SOC-11 | Formats | Inventorier schémas, lecteurs et versions. Refuser l’inconnu avant écriture. | Afficher compatibilité et erreur actionnable. | Identités et versions déclarées. | Ouvrir formats acceptés et refuser version inconnue. |
| SOC-12 | Commandes | Validation, aperçu, révision, inverse, audit et déduplication communs. | Utiliser ces commandes pour chaque mutation. | Données et paramètres métier. | Commande périmée ou répétée sans deuxième effet. |
| SOC-13 | Séparation des couches | Documents persistants indépendants de la représentation graphique. | Manipuler documents via commandes. | Données sérialisables indépendantes du rendu. | Rouvrir sans session graphique d’origine. |
| SOC-14 | Migration des modules | Migrer les versions prises en charge et signaler toute perte. | Montrer aperçu et demander l’opération explicite. | Valeurs, versions et références à préserver. | Aller-retour et refus avant écriture si perte. |
| SOC-21 | Capacités des extensions | Contrôler droits, dépendances et limites déclarées. | Éditer ou présenter les déclarations. | Manifeste de capacités et dépendances. | Refus d’accès ou capacité non déclarés. |
| SOC-22 | Import historique | Garder les importeurs séparés de l’exécution normale. | Présenter les éléments non importables. | Contenu importé converti en données Forge. | Projet neuf sans outils historiques. |
| SOC-23 | Passerelle Aurora | Migrer sur copie et isoler les écarts. | Lancer l’import et montrer son rapport. | Données migrées et références identifiées. | Comparer parcours de référence et reprise. |
| SOC-24 | Règles historiques | Classer chaque comportement reproduit, partiel ou exclu. | Rendre visibles les limites d’import. | Scénarios de référence et données converties. | Un scénario vérifiable par comportement. Pas de compatibilité globale implicite. |
| SOC-31 | Dépendances | Inventorier consommateurs, licences, plateformes et risques. | Aucune interface métier supplémentaire requise. | Licences des contenus distinctes de celles des bibliothèques. | Comparer inventaire et verrous du kit. |
| SOC-32 | Indépendance des références | Compiler et exécuter sans checkout de référence. | Créer/exporter sans dépendance implicite. | Ressources autorisées et autonomes. | Build et lancement hors référence, sans ressources exclues. |
| SOC-33 | Chemins redondants | Comparer contrats avant factorisation ou retrait. | Préserver comportements des parcours affectés. | Données et compatibilités conservées. | Équivalence et retour arrière avant décision. |

## QUA — Qualité, sécurité et performances

Points d’appui — [registre et matrice Gate 8](ACTIONS_FORGE.md#gate-8-ouverte--matrice-de-reprise), [plan Gate 8](GATE8_IMPLEMENTATION_PLAN.md), [tests d’intégrité](../../crates/forge_gameplay/tests/save_integrity.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| QUA-11 | Protocole | Identifier candidat, mesures, instrumentation et budgets. | Figer version et parcours de création. | Figer contenu et données d’essai. | Matériel, observateur, entrées et seuils identifiés. |
| QUA-12 | Rejeu indépendant | Exposer diagnostics et résultats reproductibles. | Vérifier parcours humains avec jeu exporté. | Version identique au candidat. | Onze scénarios, version et preuve par exigence. Blocage maintenu. |
| QUA-13 | Revue des réserves | Fournir résultats et limites sans les transformer en succès. | Présenter écarts du parcours auteur. | Périmètre des données qualifiées. | Décision propriétaire explicite ou réserve ouverte. Blocage maintenu. |
| QUA-14 | Essai nouvel auteur | Mesurer sans imposer de fournisseur. | Parcours manuel et assisté accessibles. | Deux aventures comparables et critères de qualité. | Relever aide, temps, abandons et qualité à l’aveugle. |
| QUA-21 | Permissions et entrées | Vérifier droits, validation et diagnostics expurgés. | Présenter les refus sans fuite de secrets. | Droits et données partagées déclarés. | Entrées invalides sans mutation ni fuite. |
| QUA-22 | Risques acceptés | Identifier révision, correctifs et réserves avec leur portée. | Appliquer les corrections pertinentes au parcours. | Identifier données concernées. | Revoir dates et motifs sans déclarer les risques acceptés corrigés. |
| QUA-23 | Preuves privées | Séparer données sensibles et extraits diffusables. | Éviter les secrets dans diagnostics exportés. | Contenus privés exclus des extraits. | Revue des extraits et autorisation avant diffusion. |
| QUA-24 | Signalement joueur | Permettre reproduction sur version identifiée. | Reproduire si le défaut touche la création. | Scénario minimal et données autorisées. | Rejeu indépendant du défaut et du correctif. |
| QUA-31 | Ressources d’essai | Prévoir espace, données et durée de conservation. | Identifier entrées de projet. | Données communes et versions épinglées. | Bilan volumes temporaires et résiduels. |
| QUA-32 | Comparaison | Mesurer sur mêmes conditions avant/après. | Préparer trajet identique. | Même scène et profil. | Dispersion, fréquence, conditions et limites. |
| QUA-33 | Restauration kit | Vérifier empreintes, installation et dépendances. | Fournir export et projet de référence. | Module et données exacts. | Restauration puis parcours positif et refus. |
| QUA-34 | Contrôle redondant | Comparer défauts détectés et périmètre avant retrait. | Préserver contrôles auteur concernés. | Fixtures nécessaires aux régressions. | Même régression détectée et restauration possible. Décision préalable. |

## REF — Jeux de référence et indépendance

Points d’appui — [roadmap Gate 9](MIGRATION_ROADMAP.md), [contexte produit](../../PROJECT_CONTEXT.md), [exemple Studio Tidewater](../../apps/forge_studio/examples/tidewater_quest.rs). Préparation et inventaire seulement tant que la gate est fermée.

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| REF-11 | Inventaire | Recenser comportements et adaptateurs communs. | Recenser outils et parcours auteur. | Inventorier contenus, droits et propriétaires Tidewater. | Relier chaque élément à usage, responsable et preuve manquante. |
| REF-12 | Séparer réglages et capacités | Définir paramètres génériques à étudier. | Identifier champs et commandes nécessaires. | Conserver identité, règles et ressources propres au jeu. | Exemple distinct dans un autre univers pour chaque capacité. |
| REF-13 | Mécanismes communs | Préparer raccord générique sans nom ni chemin Tidewater. | Prévoir commandes correspondantes. | Fournir paramètres et ressources propres. | Noms, chemins et ressources différents. Développement différé. |
| REF-14 | Édition commune | Prévoir validation et persistance des réglages. | Prévoir création, édition, sauvegarde et réouverture sans édition manuelle de fichiers. | Valeurs et contenu du jeu. | Parcours auteur complet. Développement différé. |
| REF-21 | Reconstitution | Prévoir mécanismes communs pour zones, personnages et quêtes. | Prévoir création et retouche dans Studio. | Fournir données Tidewater et droits associés. | Recenser toute intervention extérieure bloquante. |
| REF-22 | Comparaison exportée | Prévoir comportement, rendu et sauvegarde reproductibles. | Préparer export depuis le projet. | Scène et parcours de référence. | Comparer image, cadence, comportement et reprise à conditions égales. |
| REF-23 | Deuxième retouche | Prévoir mise à jour compatible et sauvegardes protégées. | Modifier, sauvegarder et réexporter. | Révision du contenu et compatibilités. | Installer, reprendre puis retrouver la retouche sans perdre les parties compatibles. |
| REF-31 | Autre jeu | Prévoir services communs indépendants du jeu témoin. | Prévoir création complète d’un second jeu. | Identité, contenu et ressources distincts. | Jeu autonome sans dépendance Tidewater ni checkout. |
| REF-32 | Deux installations indépendantes | Prévoir chargement par identités et références déclarées, sans sources ni projets témoins. | Contrôler les dépendances de chaque export. | Ressources, licences, notices et identité propres à chaque jeu. | Installer les deux jeux séparément. Vérifier lanceurs et reprises sans fichiers de l’autre. |
| REF-33 | Bilan et retraits approuvés | Définir contrat et limites de chaque capacité. Prévoir restauration des anciens accès. | Prévoir édition et réouverture de chacune. | Cas distincts dans deux univers, notices conservées. | Comparer les deux jeux après retrait approuvé et vérifier la restauration. |
