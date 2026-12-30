# ADR-0097 — Choix local d’une réponse de village

Le 28 décembre 2026. Mise en œuvre autorisée au titre de REC-35, dans le périmètre des préférences joueur et de la mémoire des habitants. L’évaluation de la qualité des réponses reste distincte.

## Décision

Le jeu solo produit toujours une réponse locale à partir des faits du village. Le scénario, les répliques protégées et les intentions autorisées restent définis par l’auteur selon [ADR-0081](ADR-0081-memoire-activite-village.md). Le Studio permet de comparer les possibilités sans contacter le service du joueur. Un jeu peut être créé, installé, joué et repris sans modèle.

Le profil joueur de [ADR-0080](ADR-0080-player-accessibility-preferences.md) accepte en version 1 une section facultative `narrative`. Elle contient le mode, un port local facultatif entre 1 et 65 535 et un nom de modèle limité à 128 octets ASCII. Un profil ancien ou réinitialisé utilise la réponse locale. La section par défaut est omise à l’écriture. Ces préférences restent propres au jeu et au joueur. Elles ne sont ni extraites du projet ni copiées des [profils de création](ADR-0074-assistant-local-provider-profiles.md). Aucun secret Studio n’est transmis.

Dans F3, le joueur peut autoriser le choix d’une intention ou d’une phrase. L’activation de l’option ne lance aucune requête. Le joueur doit ensuite solliciter le service dans le dialogue ouvert. Seuls les choix correspondant à un fait public et au locuteur présent sont admis. La requête contient au plus trois codes d’intention ou trois formulations déjà approuvées, le modèle et une instruction de sélection. Le journal des faits, les identités internes et la sauvegarde restent dans le jeu. Une proposition de texte libre serait incompatible avec la priorité des répliques protégées.

## Admission et repli

Le client natif réutilise `reqwest` 0.13.4 déjà présent dans le graphe du Studio. Sa création, la requête bloquante et sa destruction ont lieu sur un fil de travail. La destination est fixée à `http://127.0.0.1:{port}/v1/chat/completions`, sans mandataire, redirection ou clé d’accès. Les charges utiles sont limitées à 8 192 octets. La file est bornée et le budget de 1 500 ms commence à la préparation de la proposition.

Le jeu vérifie l’appartenance de la réponse à la liste envoyée, la partie, la séquence de commandes, le locuteur, le fait, la langue et la demande en cours. Un changement de contexte, une annulation ou un délai dépassé rendent la réponse inutilisable. Une requête déjà transmise peut finir sur le service local. Son résultat tardif est écarté et aucune nouvelle requête ne part sans nouvelle action.

Le résultat ne change que la présentation du dialogue. Il ne valide aucune commande, ne donne aucun objet et ne déclenche aucune quête. Un refus, un modèle absent ou un service indisponible laissent la réponse locale lisible.

## Vérification attendue

Vérifier l’ancien profil et sa réécriture, les saisies invalides, une sélection approuvée, une invention, la révocation, la fermeture du dialogue et la protection des faits privés. Séparer la preuve par service local contrôlé, l’essai sur le jeu installé et l’appréciation de joueurs. Un serveur de test ne permet pas de conclure à l’intérêt narratif d’un modèle.
