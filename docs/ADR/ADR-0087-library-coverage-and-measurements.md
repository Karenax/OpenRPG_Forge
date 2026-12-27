# ADR-0087 — Couverture, mesures et compteurs de la bibliothèque

Statut : réalisation autorisée le 27 décembre 2026 ; les qualifications et publications effectives restent distinctes.

## Décision

Une fiche conserve les dimensions extérieures du modèle et expose séparément si les trois valeurs proviennent d’une mesure valide. Une dimension absente ou invalide n’est pas assimilée à une mesure nulle ; les fiches sans mesure sont triées après celles qui en ont une. Le protocole ajoute cet indicateur avec une valeur de repli conservatrice pour les anciens messages. Les dimensions extérieures et les usages déclarés aident la recherche mais ne constituent ni une largeur libre ni une preuve de franchissement, de collision ou de placement. La recherche lexicale utilise les usages déclarés sans reconstruire ni modifier le cache sémantique existant.

La couverture sémantique d’une recherche filtrée et celle du catalogue actif entier sont deux informations distinctes. La couverture globale n’est dite prête que si chaque identité de la révision active possède son vecteur ; elle ne garantit pas la disponibilité ultérieure de la requête auprès de la passerelle. Après un appel de vecteur, la révision et la disponibilité des vecteurs sont revérifiées : un résultat périmé n’est jamais présenté comme hybride. Un en-tête de cache interrompu n’est reconstruit que s’il est un préfixe du format reconnu ; un contenu inconnu reste intact et en erreur.

Les compteurs de la bibliothèque recensent les **fiches** de modèles convertis, de sources conservées et les autres fiches à la date d’observation, sur la révision retournée. Ils ne déduisent pas les nombres de tâches, d’objets complets, de placements jouables ou de droits de partage ; ces ensembles nécessitent leurs registres et preuves propres et restent indiqués comme non calculés.

## Limites

Ces changements ne publient aucune fiche, ne modifient pas le Vault et ne relancent aucune conversion. Le test d’interruption du magasin d’import utilisateur n’établit pas à lui seul la reprise d’une publication du Vault. La couverture globale actuelle, les rangs réels via Kiara, le placement dans l’éditeur de base, la restauration de scènes et la revue visuelle restent soumis à leurs propres essais. La mutualisation effective et la suppression de fichiers sont hors périmètre de cette intervention.
