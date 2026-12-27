# ADR-0081 — Souvenirs et activité des habitants

27 décembre 2026 · Extension facultative de la simulation autorisée par le
propriétaire pour les comportements des PNJ. Travaux
[REC-31](../planning/travaux/REC-31.md) à [REC-37](../planning/travaux/REC-37.md).

## Décision

Une zone peut activer un village de version 1 sur son horloge existante.
L’auteur choisit un coffre, une ressource et jusqu’à seize personnages
amicaux. Chaque fiche règle l’objectif, les droits séparés sur les retraits
et les dépôts, la portée, la durée de mémoire, une éventuelle source de
rumeurs, sa latence et une réplique protégée. La commande ordinaire de
modification du gameplay porte l’ensemble. La suppression de la dernière
fiche enlève le village et conserve les autres réglages de simulation.

Les anciennes données ne reçoivent aucun champ obligatoire. Seules les
zones équipées du nouveau contrat utilisent la sauvegarde 10. Les noms de
métiers et les répliques sont retouchables sans invalider une partie. Les
règles qui changent le sens des observations restent liées à la sauvegarde.

## Connaissances

Le transfert accepté est un fait de la partie. Les observations personnelles
gardent l’identité des témoins, leurs positions et celles des deux cibles au
moment de l’action. L’adaptateur Rapier contrôle les deux lignes de vue.
L’identité, la distance, le type d’action et les droits sont revérifiés dans
le domaine. Un retrait ne vaut pas preuve de culpabilité. Un dépôt ne vaut
pas quittance et n’efface aucun retrait encore mémorisé.

Chaque habitant se rappelle au plus huit observations pendant sept jours
de jeu au maximum. Un fait interdit n’est pas enregistré pour lui. Un
secret n’est jamais transmis ni proposé au dialogue. Un témoignage simple
est racontable par son témoin. Une rumeur nécessite une source directe,
le droit de partage aux deux extrémités et un délai inférieur à la durée du
souvenir de la source. Si huit faits plus récents ont évincé le souvenir
avant la transmission, la rumeur n’arrive pas. Après réception, le souvenir
du destinataire suit sa propre durée. Une rumeur tardive ne remplace jamais
une restitution plus récente dans le dialogue. Les rumeurs ne sont pas
retransmises en chaîne. Les vues
se reconstruisent depuis les reçus et l’horloge à chaque reprise.

## Métiers et secours

Chaque métier produit une quantité fixe à l’heure choisie. À 21 h, les
livraisons dues sur cette production sont versées avant les besoins du jour.
La consommation ne descend pas sous la réserve. Le calcul distingue le
premier jour incomplet et regroupe les jours entiers à bilan constant. Sa
durée ne croît pas avec l’âge de la partie. La comptabilité des ateliers est
distincte du coffre jouable et ne débite jamais les objets de quête.
Un seul événement est retenu à chaque clôture. Les besoins non satisfaits
ont priorité, puis vient le marché. La graine départage les candidats.
En leur absence la journée reste calme.

## Suggestions

Le dialogue local reste jouable sans service. Une formulation proposée
n’est réutilisée que si elle figure parmi les formulations permises pour
le fait connu. Une décision assistée choisit parmi les intentions de la
fiche. Après 1 500 ms, sur une mauvaise révision, un autre témoin, un fait
différent ou une intention impossible, le jeu reprend la réponse locale.
Une réplique protégée garde toujours priorité sur une suggestion. Les avis
de rythme, répétition et contradiction se consultent en lecture seule.
Ils ne modifient ni les quêtes, ni leurs récompenses, ni les stocks.

## Limites de preuve

Les propositions injectées dans les essais représentent des réponses
contrôlées. Elles ne mesurent pas la qualité d’un modèle ou l’appréciation
d’un joueur. Les essais du moteur, de la fiche du Studio, de l’export
installé et les retours humains doivent être distingués.
