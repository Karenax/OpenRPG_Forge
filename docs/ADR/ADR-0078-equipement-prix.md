# ADR-0078 — Équipement et prix d’échange

27 décembre 2026 · Extensions rétrocompatibles autorisées par le propriétaire.
[RPG-12](../planning/travaux/RPG-12.md) et [RPG-34](../planning/travaux/RPG-34.md).

## Source et compatibilité

Une définition d’objet peut porter un bloc `rules` en version 1. Il renseigne
l’équipement, le prix unitaire ou les deux. Le bloc vide est refusé. Un objet
historique garde les mêmes octets. Les parties utilisant ces règles ont une
version minimale de sauvegarde 8. Modifier la valeur ou l’effet d’un objet
modifie l’empreinte fonctionnelle. Deux zones d’une campagne doivent partager
l’identité, la taille de pile et les règles pour transférer cet objet.

## Équipement

L’inventaire contient toujours la quantité totale. Chaque emplacement
(tête, corps, main, accessoire) référence au plus un objet possédé.
Les unités d’une même pile sont interchangeables. L’auteur peut exiger une
compétence déjà apprise. La commande `SetEquipment` vérifie la propriété,
l’emplacement et la compétence, puis remplace ou libère la référence dans
la transaction habituelle. Le reçu mentionne l’ancien et le nouvel objet.
Une répétition du même identifiant rend le reçu original. Redemander un
état déjà atteint avec un nouvel identifiant est refusé sans mutation.

La protection effective additionne à la valeur de base un bonus par emplacement
occupé puis les effets temporaires actifs. Consommer ou transférer la dernière
unité libère l’emplacement. Le destinataire reçoit des objets dans son sac
et choisit son équipement. Le lecteur de sauvegarde reconstruit les emplacements
en rejouant les commandes et transferts en ordre et compare les deux projections.

## Prix

Le prix d’une unité est une quantité entière positive d’un autre objet sans
prix imposé. Cela exclut les cycles et les paiements avec le même objet. Les échanges libres
et dons restent disponibles pour les objets sans prix. Un prix imposé s’applique
aux deux orientations de la proposition, avec multiplication contrôlée,
limites des piles, validation de la portée, du consentement et des deux sacs.
Le serveur et le rejeu de la partie utilisent la même validation du prix.
Les quantités et la monnaie sont des données de l’auteur.
