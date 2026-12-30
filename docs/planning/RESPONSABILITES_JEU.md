# Responsabilités des actions de jeu

Annexe de travail au [registre des 202 actions](ACTIONS_FORGE.md). Les cellules précisent les responsabilités et les compléments à examiner, sans conclure qu'une capacité existante est absente ni modifier un statut. Les études et retraits conditionnels restent soumis aux décisions et preuves du registre. Toute évolution de jeu doit être éditable, sauvegardée et vérifiée dans l'export. Les données et sauvegardes existantes doivent rester lisibles.

## RPG — personnages et règles

Points d'entrée existants — [règles de personnage](../../crates/forge_nwn_rules/src/character.rs), [combat de groupe](../../crates/forge_gameplay/src/party_combat.rs), [échanges](../../crates/forge_gameplay/src/trade_runtime.rs), [réglages de combat Studio](../../apps/forge_studio/src/authoring_gameplay/editor/temporal_controls/party_combat.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| RPG-11 | Profils et progression | Valider et calculer caractéristiques, plafonds et progression versionnés. | Modifier les profils et prévisualiser leur évolution. | Définit origines, valeurs et règles. | Deux profils distincts après réouverture et export. |
| RPG-12 | Équipement et effets | Composer les bonus et retirer chaque effet une fois, sans modifier la base. | Associer emplacements, objets et effets. | Fournit équipements et paramètres. | Équiper, retirer, sauvegarder et comparer les valeurs. |
| RPG-13 | Capacités | Valider cible, distance, coût et délai. Exposer le motif de refus. | Régler et prévisualiser les conditions et coûts. | Définit capacités et ressources. | Refus expliqué puis coût identique dans l'export. |
| RPG-14 | Constantes du jeu | Charger des réglages versionnés avec migration compatible. | Éditer les valeurs propres au projet. | Porte ses propres règles, sans identité dans le moteur. | Ancien module conservé. Second profil indépendant. |
| RPG-21 | Solutions d'exploration | Appliquer les interactions et enregistrer leurs conséquences. | Lier obstacles, interactions et effets alternatifs. | Fournit situations et conséquences. | Deux solutions laissent des traces distinctes après reprise. |
| RPG-22 | Factions et rencontre | Calculer relations, détection et retour à la routine. | Régler factions, réactions et conditions de sortie. | Définit relations et comportements. | Choix, réaction puis retour au calme. |
| RPG-23 | Combat partagé | Arbitrer cible, menace, interruption et mort dans l'état commun. | Régler les paramètres de combat. | Définit acteurs, capacités et effets. | Actions simultanées et interruption concordent entre clients. |
| RPG-24 | Groupe et expérience | Attribuer une seule fois les gains malgré départ et retour. | Régler règles de groupe et partage. | Définit valeurs et règles de récompense. | Reconnexion pendant rencontre sans doublon. |
| RPG-25 | Pause tactique à étudier | Comparer contrôle du temps et contraintes coopératives avant adoption. | Étudier les commandes et leur lisibilité. | Fournit une rencontre courte de comparaison. | Décrire limites et alternatives, sans activer la pause. |
| RPG-31 | Ramassage concurrent | Arbitrer l'objet unique et rendre les reprises idempotentes. | Placer et configurer l'objet. | Fournit objet et placement. | Un gagnant, un refus, même après répétition. |
| RPG-32 | Transaction et refus | Valider capacité et coûts atomiquement, conserver quantités. | Régler objets, échanges et capacités. | Définit prix et inventaires. | Interruption et refus sans perte ni duplication. |
| RPG-33 | Récompenses et reprise | Dédupliquer les effets durables et synchroniser le journal. | Configurer succès, échec et récompenses. | Définit quête et conséquences. | Rejouer la demande après reconnexion. |
| RPG-34 | Règles d'un second module | Résoudre coûts et limites depuis le profil actif. | Modifier et tester les profils séparément. | Porte ses propres prix et limites. | Deux modules restent indépendants. |

## REC — récit et monde vivant

Points d'entrée : [mémoire des habitants](../../crates/forge_gameplay/src/village_memory.rs), [stocks](../../crates/forge_gameplay/src/village_stock.rs), [réactions](../../crates/forge_gameplay/src/village_response.rs), [édition des quêtes](../../apps/forge_studio/src/authoring_gameplay/editor/quest_flow_controls.rs), [habitants dans Studio](../../apps/forge_studio/src/authoring_gameplay/editor/village_controls.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| REC-11 | Liens narratifs | Résoudre références et conditions dans les deux sens. | Naviguer entre répliques, objectifs et conséquences. | Définit dialogues, variables et portes. | Retrouver choix et porte dans les deux sens. |
| REC-12 | Validation du graphe | Détecter références rompues et cycles sans issue. | Localiser les erreurs et distinguer refus volontaire. | Définit branches et issues. | Une impasse involontaire est signalée. Le refus reste jouable. |
| REC-13 | Conséquences entre zones | Persister les faits et les projeter dans chaque zone. | Relier choix, journal et décor. | Définit les conséquences différées. | Sauvegarde et reprise dans une autre zone. |
| REC-14 | Progression partagée | Arbitrer choix et droits personnels ou communs. | Régler portée des objectifs et récompenses. | Définit ces portées pour ses quêtes. | Nouvel arrivant reçoit uniquement ses droits. |
| REC-21 | Scènes interruptibles | Ordonner les séquences et appliquer l'effet final une fois. | Composer dialogue, caméra et déclencheurs. | Fournit scène et effet final. | Passer et reprendre sans doublon. |
| REC-22 | Scripts bornés | Limiter durée et boucles, diagnostiquer l'arrêt. | Régler conditions et durée et afficher l'erreur. | Fournit événements et limites. | Boucle invalide interrompue sans bloquer la partie. |
| REC-23 | Réactions explicables | Ordonner événements et exposer leur cause. | Configurer et rejouer les conditions de faction. | Définit décisions et réactions. | Même entrée, même réaction et cause identifiable. |
| REC-31 | Mémoire des habitants | Borner et persister les faits connus, isoler les faits privés. | Régler connaissances et inspecter les faits. | Définit habitants et informations initiales. | Témoin et absent ne connaissent pas les mêmes faits. |
| REC-32 | Économie du village | Simuler stocks et échanges avec limites et causes. | Régler métiers, ressources et échanges. | Définit village et besoins. | Plusieurs journées traçables sans bloquer la quête. |
| REC-33 | Émergence à étudier | Prévoir scénario déterministe de secours sans modèle. | Préparer et comparer scénario et secours. | Fournit événements et repli écrit. | Campagne jouable sans modèle ni conséquence dépendant du texte généré. |
| REC-34 | Autonomie des habitants | Appliquer objectifs, secrets et limites. Conserver les corrections. | Régler limites et rejouer avec explication. | Définit objectifs et secrets. | Correction conservée et cause visible. |
| REC-35 | Modes de dialogue à comparer | Filtrer intentions et connaissances selon les règles. | Comparer modes libre, assisté et sans modèle. | Définit intentions permises et savoirs. | Refuser intentions et informations interdites. |
| REC-36 | Cohérence du village | Conserver provenance des faits, rumeurs et réactions. | Rejouer et inspecter la chaîne causale. | Fournit vol, restitution et acteurs. | Plusieurs sessions explicables. Comparer coût et intérêt. |
| REC-37 | Direction narrative à étudier | Détecter contradictions sans modifier les faits. | Présenter suggestions et permettre leur refus. | Fournit faits et récit de référence. | Refuser une suggestion sans changer l'issue. |

## MOT — rendu et performance

Points d'entrée : [mesures de rendu](../../crates/forge_engine/src/render_timing.rs), [inventaire de rendu](../../crates/forge_engine/src/render_inventory.rs), [préchauffage Studio](../../apps/forge_studio/src/render_warmup.rs), [métriques Studio](../../apps/forge_studio/src/authoring_render_metrics.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| MOT-11 | Parité des vues | Partager réglages et rendu entre vues. | Exposer caméra, lumière et matériaux. | Définit scène et ambiance. | Même heure et position, écarts expliqués. |
| MOT-12 | Préchauffage et replis | Préparer pipelines et signaler les effets indisponibles. | Afficher les replis et régler les effets. | Déclare effets utilisés. | Premier passage mesuré sans écran vide. |
| MOT-13 | Natif et navigateur | Exposer capacités et replis selon la cible. | Signaler les différences utiles à l'auteur. | Définit scène commune de comparaison. | Même scène et écarts observés. |
| MOT-21 | Mesures par secteur | Collecter CPU, GPU, mémoire et appels disponibles. | Présenter mesures et localisation du trajet lent. | Fournit parcours reproductible. | Identifier le secteur le plus lent. |
| MOT-22 | Chargement des zones | Charger et libérer progressivement sans trou ni fuite. | Régler zones et prévisualiser transitions. | Définit zones et liens. | Trois allers-retours et mémoire stable. |
| MOT-23 | Détails et visibilité | Grouper, masquer et restaurer les détails sans perdre les collisions. | Régler distances et apercevoir les transitions. | Définit végétation et placements. | Retour proche sans disparition brutale. |
| MOT-24 | Budget par profil | Adapter ombres, transparence, volumétrie et eau. | Régler profils et comparer leur coût. | Définit effets et limites artistiques. | Comparer gain mesuré et différence visible. |
| MOT-31 | Quatre profils | Mesurer moyenne, p95 et 1 % le plus lent. | Sélectionner profils et parcours. | Fournit caméras et scène identiques. | Plans fixes et mouvement sur mêmes conditions. |
| MOT-32 | Froid et chaud | Distinguer compilation, chargement et saccades. | Présenter les mesures comparables. | Fournit scène et parcours constants. | Même matériel et réglages, froid puis chaud. |
| MOT-33 | Revue visuelle | Rendre relief, végétation, eau et atmosphère en mouvement. | Permettre comparaison et réglages. | Fournit scène et intentions visuelles. | Revue humaine des défauts par profil. |
| MOT-34 | Variantes redondantes | Inventorier consommateurs et préserver le repli avant retrait. | Vérifier toutes les vues concernées. | Fournit scènes représentatives. Aucun retrait de contenu implicite. | Même qualité et cadence, restauration vérifiée avant retrait. |

## ART — identité, animation et son

Points d'entrée : [environnement](../../crates/forge_gameplay/src/environment.rs), [animation de déplacement](../../crates/forge_engine/src/locomotion_animation.rs), [audio commun](../../crates/forge_gameplay/src/audio.rs), [commandes audio Studio](../../apps/forge_studio/src/authoring_gameplay/editor/audio_controls.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| ART-11 | Identité visuelle | Appliquer palettes et matières paramétrables. | Composer styles et aperçus. | Définit palette et repères propres. | Une construction dans deux univers indépendants. |
| ART-12 | Météo et lumière | Appliquer heure, météo et éclairage intérieur. | Régler ces paramètres et prévisualiser. | Définit ambiances et lieux. | Rivage et pièce lisibles jour et nuit. |
| ART-13 | Lisibilité des objets | Fournir signaux visuels et accessibles aux interactions. | Régler et contrôler les indices. | Définit apparence et état des objets. | Porte reconnaissable sans son ni couleur seule. |
| ART-21 | Déplacements animés | Associer squelette et transitions sans saut de position. | Associer animations et profils. | Fournit squelettes et animations autorisés. | Marche, course, rotation et arrêt fluides. |
| ART-22 | Geste et contact | Synchroniser contact, interruption et changement d'état. | Régler événement de contact et séquence. | Fournit geste et objet. | Interruption avant contact laisse la porte fermée. |
| ART-23 | Animation à distance | Conserver état et phase lors du changement de détail. | Régler transitions et tester distance. | Fournit animations et profils de détail. | Retour caméra sans répétition ni glissement. |
| ART-31 | Voix et droits | Valider langues, droits et inclusion au paquet. Garder sous-titres. | Associer sons, langues et licences. | Fournit médias et provenance. | Son manquant sous-titré. Média non autorisé exclu. |
| ART-32 | Spatialisation sonore | Gérer portée, direction et transitions musicales. | Régler sources et ambiances par lieu. | Fournit sources et musiques. | Source localisable et fondu à l'entrée. |
| ART-33 | Mixage et reprise | Persister volumes et position de dialogue synchronisée. | Régler mixage et tester reprise. | Fournit dialogue, texte et sons. | Reprise synchronisée avec volumes conservés. |
| ART-34 | Effets à revoir | Mesurer coût et préserver les signaux accessibles. | Comparer et retoucher la version allégée. | Définit effets et signaux de jeu. | Budget, accessibilité et édition vérifiés avant retrait. |

## SIM — physique et comportements

Points d'entrée : [physique](../../crates/forge_engine/src/physics/mod.rs), [navigation](../../crates/forge_navigation/src/lib.rs), [navigation moteur](../../crates/forge_engine/src/navigation/mod.rs), [édition navigation](../../apps/forge_studio/src/authoring_gameplay/navigation.rs).

| ID | Action | Moteur et services communs | Éditeur Forge | Module de jeu | Contrôle ciblé |
| --- | --- | --- | --- | --- | --- |
| SIM-11 | Visualisation physique | Exposer géométrie visible, collision et sol praticable. | Afficher chaque couche séparément. | Fournit arche et marche. | Écarts entre modèle et obstacle visibles. |
| SIM-12 | Recalcul local | Invalider collisions et navigation affectées, restaurer à l'annulation. | Déplacer mur et annuler par commande. | Définit géométrie de la zone. | Seule la zone touchée change. Ancien trajet rouvert. |
| SIM-13 | Comparaison navigation | Mesurer solutions existantes sur entrées identiques. | Fournir accès aux résultats utiles. | Fournit zone de comparaison. | Temps, échecs et limites reproductibles. |
| SIM-21 | Gabarits et obstacles | Calculer franchissement selon taille et pente. | Régler gabarits et inspecter passages. | Définit compagnons et terrain. | Passage ou refus explicite selon gabarit. |
| SIM-22 | Perception et poursuite | Calculer visibilité, poursuite et délai de perte. | Régler et tester ces paramètres. | Définit perception des acteurs. | Obstacle opaque provoque la perte au délai choisi. |
| SIM-23 | Déplacement en groupe | Trouver détour ou attente bornée sans traversée. | Régler et rejouer scénario de porte. | Définit groupe et obstacles. | Porte fermée : détour ou attente bornée. |
| SIM-31 | Simulation sans fenêtre | Séparer état, horloge et simulation du rendu. | Aucun rôle spécifique : fournir les données de scénario. | Fournit entrées et scène reproductibles. | Même état avec et sans fenêtre. |
| SIM-32 | Autorité serveur | Valider vitesse, portée et contacts côté autorité. | Régler valeurs autorisées du jeu. | Définit règles et limites. | Valeurs incohérentes refusées sur clients installés. |
| SIM-33 | Ouverture concurrente | Arbitrer commandes et synchroniser état et collision. | Configurer ouverture et interaction. | Fournit porte et règles. | Un état cohérent sur deux clients après reprise. |
| SIM-34 | Trajectoires partagées | Corriger positions sans franchir les obstacles. | Préparer parcours et réglages de simulation. | Fournit angles et pentes de test. | Convergence après perte puis retour de visibilité. |
