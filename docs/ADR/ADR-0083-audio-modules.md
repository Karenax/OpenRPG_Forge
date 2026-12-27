# ADR-0083 — Voix et ambiance dans les jeux exportés

27 décembre 2026 · Extension facultative autorisée par le propriétaire pour
[ART-31](../planning/travaux/ART-31.md),
[ART-32](../planning/travaux/ART-32.md) et
[ART-33](../planning/travaux/ART-33.md).

## Décision

Le document de jeu peut contenir un bloc `audio` de version 1. Son absence
conserve les anciens fichiers. Il associe une réplique, un lieu ou un objet
à une révision du catalogue par identifiant et SHA-256. Les droits, les
notices, les octets et la provenance restent ceux du catalogue. La WebView
choisit une révision et propose une modification à l’éditeur de zone.
L’auteur peut l’examiner, l’appliquer, l’annuler, la rétablir et sauvegarder.
Un changement de traduction ou de mixage conserve l’identité fonctionnelle
de la partie. Les cibles manquantes, les doubles affectations et les
révisions incompatibles sont refusées.

Pour une voix, le choix suit la langue du profil, sa langue de base puis la
langue de secours de la carte. Une traduction sans voix reste prioritaire
sur une voix dans une autre langue. Faute de traduction, la réplique auteur
est disponible. La voix et la préférence de sous-titres ne doivent pas faire
disparaître une information quand le lecteur est absent, muet ou en attente.
La langue et les quatre volumes appartiennent au profil local. L’horloge et
les répliques en cours appartiennent au jeu.

## Transport et lecture

Le Studio, le constructeur et l’admission du module vérifient les ressources
actives. La publication impose les droits de redistribution et leurs pièces
justificatives. Une déclaration n’établit pas à elle seule la propriété.
Un transfert local ne confère aucun nouveau droit. On limite une zone à 256
liaisons, chaque fichier à 32 Mio et les octets audio distincts à 128 Mio.
Le lecteur utilise les octets du paquet vérifié. Il ne consulte aucun chemin
de l’auteur ni service distant.

Le client Windows utilise les interfaces sûres du paquet `windows` 0.62.2
déjà présent dans le graphe (MIT ou Apache-2.0). La dépendance directe
facultative appartient à `module-game` sous Windows. Elle n’ajoute pas de
moteur graphique ni d’API de plateforme aux documents. Le décodage dépend des
formats pris en charge par le poste. Une erreur de décodage est signalée
et laisse le texte disponible. Les autres plateformes conservent le repli
textuel et le diagnostic. Ce choix ne qualifie pas de diffusion sur Linux.

Le mixeur limite les lectures simultanées à huit, fondus sortants compris.
La voix précède la musique la plus présente, puis les effets et ambiances
selon leur niveau. La parole réduit les autres niveaux à 55 % le temps de
sa lecture. L’atténuation linéaire s’annule à la portée choisie. Le panoramique
suit l’axe droit horizontal de la caméra, la musique reste centrée.
Une coupure explicite l’emporte sur le fondu. Un effet est consommé depuis
la projection d’un événement courant, jamais depuis le journal de sauvegarde.
Les lecteurs sont fermés quand la scène est libérée.

La reprise d’une cinématique suit le temps écoulé dans sa réplique. Un écart
supérieur à 150 ms entraîne un recalage si la piste le permet. Une piste déjà
terminée reste silencieuse. Un dialogue interactif sans horloge reprend au
début de la réplique courante. Il ne rejoue aucune action de quête.

En coopération, l’auditeur correspond à la place du joueur admis. La vue
de dialogue fournit la réplique effectivement présentée. Une porte ou une
collecte produit un son sur un changement confirmé entre deux états de
la même session. Le premier état après reconnexion sert de référence.
Une répétition du même état reste silencieuse.

## Vérification

Les contrôles de contrat, de transport, du lecteur et d’écoute sont distincts.
Le test Windows emploie deux secondes de silence PCM pour vérifier le curseur,
le panoramique et le volume de l’instance sans changer le volume du poste.
Il ne mesure ni la perception du son ni l’intelligibilité d’un doublage.
Le registre des travaux conserve les limites de chaque essai.
