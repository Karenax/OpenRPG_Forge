# ADR-0079 — Effet de fin de scène

27 décembre 2026 · Extension autorisée par le propriétaire pour
[REC-21](../planning/travaux/REC-21.md).

## Décision

Une séquence peut référencer un script borné du même document par
`finish_script`. Si une telle référence existe, la bibliothèque cinématique
utilise la version 2 et les sauvegardes la version 9. En son absence, le
contrat de [l’ADR-0033](ADR-0033-bounded-scripts-and-skippable-cinematics.md)
conserve son encodage et le comportement de présentation existant.

La fin naturelle et la commande de saut libèrent la caméra et préparent
une action liée à l’identité de démarrage de la scène. L’interruption
n’ouvre aucun droit d’exécution. Le moteur rejoue la commande ordinaire
`RunScript` avec une identité déterministe. Les permissions, limites de
distance, quotas, changements de variables et ouverture de porte restent
ceux du script. Les transitions de quête et récompenses gardent leurs propres
commandes. Le joueur ne peut plus exécuter librement un script lié à une fin.

Le moteur enregistre le reçu du script séparément de la commande de saut ou
de la trame physique. Une répétition du saut ou de la trame ne redéclenche
aucun effet. Si le script échoue, ses écritures sont rejetées ensemble.
Le contrôle du personnage est rétabli. L’action en attente est conservée
à la sauvegarde et peut être réessayée par le joueur. Une autre séquence
ne peut pas écraser cette attente. Le journal de fin est rapproché des
commandes conservées et de l’horloge lors de la reprise. En cas de défaite
pendant la scène, le jeu conserve aussi l’identité du démarrage interrompu.
La disparition de la trame d’impact ne peut donc pas déclencher le script
lorsque l’horloge dépasse la durée prévue.

## Vérification

Les essais confrontent fin, saut, interruption, sauvegarde en cours et
après effet, référence absente et refus suivi d’une nouvelle tentative.
Le rejeu du moteur, l’édition dans le Studio et le parcours installé
restent des preuves séparées.
