# ADR-0075 — Identité et reprise des brouillons Studio

**Statut** — décision autorisée par le propriétaire le 27 décembre 2026 ; raccordement et qualification en cours. Cette décision ne clôture pas STU-12 ni STU-31.

## Besoin

Une interruption ne doit pas confondre une saisie non appliquée avec la dernière version enregistrée. Un projet déplacé doit être identifié par ses identifiants persistants, sans substituer un dossier homonyme et sans remplacer un brouillon non examiné. Le propriétaire autorise un registre local de projets récents et une reprise des brouillons avec contrôle d'identité et choix explicite.

## Contrat retenu

Un brouillon de formulaire est distinct des documents du projet et de leur historique de commandes. Il comporte un identifiant de projet, une zone, une portée stable de formulaire et une identité métier de l'objet ; il conserve aussi l'empreinte de la révision source, la source observée, la baseline des champs et les saisies. Le chemin du fichier est dérivé côté natif de cette identité ; le frontend ne choisit pas de chemin. Le service vérifie que le projet et la zone correspondent à la carte native ouverte. Une écriture exige la révision source courante et l'empreinte exacte du brouillon précédemment examiné.

Le journal est borné et utilise le stockage atomique et le verrou existants. Un brouillon existant n'est pas remplacé automatiquement avant son examen. Un fichier illisible ou une écriture interrompue est conservé. La revue d'une tentative interrompue identifie les deux versions par leurs empreintes ; une promotion invalide ou incompatible avec l'identité est refusée. La tentative rejetée est archivée lors d'un choix explicite. Une restauration renseigne des champs de présentation : elle ne modifie pas les documents et ne rejoue pas les commandes.

Les écritures de formulaire sont sérialisées par identité ; des saisies successives ne doivent pas se dépasser. Le choix de reprendre un ancien brouillon ne doit pas effacer silencieusement une saisie courante. Une divergence de source reste visible pour comparaison et passe par les commandes normales d'aperçu et d'application.

Le registre local vérifie l'identité effective du projet dans le dossier désigné avant de mettre à jour son chemin. Un nom ou un chemin seul ne constitue pas une identité. La sélection est préparée pour le prochain démarrage : la racine reste unique durant le processus. Une racine imposée par `FORGE_AUTHORING_ROOT` conserve la priorité et bloque explicitement la sélection d'un autre projet. La résolution d'un projet déplacé et la prise en charge d'une sauvegarde interrompue préservent les fichiers examinés. L'interface candidate expose l'ajout du projet ouvert enregistré, l'association d'un dossier et la sélection au prochain démarrage. Un dossier inconnu est d'abord examiné en lecture seule ; la confirmation est liée à l'identifiant choisi et à l'empreinte de l'archive examinée, revalidés sous verrou avant l'inscription.

## Limites et validation

La primitive native a des essais ciblés de verrouillage, d'empreintes et de corruption. Les parcours des formulaires, de la récupération interrompue et des récents sont des candidats non qualifiés ; la continuité multi-onglets, la revue visuelle aux trois résolutions et le rejeu indépendant restent ouverts. Le contrôle de chemins réutilisé refuse les chemins UNC sous Windows. Un test du journal ne prouve ni l'accès dans Studio ni la conservation de chaque dernière frappe lors d'une coupure brutale.
