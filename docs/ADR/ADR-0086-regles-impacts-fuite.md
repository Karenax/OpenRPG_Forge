# ADR-0086 — Dégâts d’impact et distance de fuite du profil

27 décembre 2026 · [RPG-14](../planning/travaux/RPG-14.md) ·
Extension de données autorisée par le propriétaire.

## Décision

Le profil de jeu peut contenir un bloc `environment` version 1. Les écrans
de règles du Studio, la commande de zone, la définition partagée du module
et le moteur utilisent les mêmes descripteurs. Une sauvegarde qui dépend de
ces réglages emploie la version 11. Sans réglage, les versions précédentes
restent applicables. L’édition d’un profil crée une proposition, conserve
l’historique puis exige l’application et la sauvegarde habituelles.

- Les dégâts physiques peuvent varier de 0 à 1 000 % de l’énergie en joules.
  Le moteur applique le coefficient avant l’arrondi inférieur et la protection.
  La valeur 100 conserve le calcul historique sans conversion intermédiaire.
  La masse, l’énergie physique rapportée, le seuil minimal de contact et
  la résistance à la rupture des objets restent inchangés.
- La distance de fuite cible est exprimée en mètres, jusqu’à 100 m. La valeur
  0 garde le calcul historique, soit 1,5 fois la portée d’interaction, y
  compris après modification de cette portée. Les contrôles de collision et
  de navigation limitent toujours le trajet réellement suivi.
- La vitesse et le gabarit des PNJ sont définis séparément dans le profil
  de navigation de la zone. La gravité et les plafonds de sécurité communs
  restent des contraintes du moteur.

L’édition des deux valeurs historiques retire le bloc facultatif. Un jeu
antérieur ne reçoit aucune nouvelle identité. Le moteur refuse la reprise
sur des règles modifiées, même quand les éléments de présentation sont
compatibles. Une version inconnue ou une valeur non finie est refusée.

## Contrôles

[Impacts et reprise](../../crates/forge_gameplay/tests/environment_contract.rs)
compare les événements, les dégâts et les états de deux modules sur le même
contact. [Profil commun](../../crates/forge_project/tests/module_creator.rs)
vérifie l’application par commande et la relecture depuis l’archive de zone.
Les contrôles de la navigation effective et de l’interface restent distincts.
