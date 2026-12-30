# ADR-0095 — Suivi facultatif du joueur

Statut : mise en œuvre en cours, qualification à terminer.

## Décision

La simulation d’une carte peut associer à un personnage amical existant une politique de suivi versionnée et une distance d’arrêt. L’absence de toute politique conserve les données sérialisées, les sauvegardes et les patrouilles historiques. Le joueur, un ennemi, un identifiant absent, une version inconnue et une distance non finie ou hors bornes sont refusés. Toute modification d’une politique change l’identité fonctionnelle et ne migre pas silencieusement une sauvegarde précédente. L’API module 28 est requise aussi lorsque la politique figure seulement dans l’historique.

La fuite et la poursuite hostile priment ; sinon le personnage configuré suit les pieds réellement observés du joueur au moyen du même fournisseur de navigation et du même contrôleur physique que les patrouilles. Il garde une distance minimale tenant compte de son rayon. Sans politique, les patrouilles conservent leur priorité et leur comportement. Le gabarit de navigation reste commun à la carte ; aucune taille distincte par acteur n’est inventée. La position et la progression du suivi sont éphémères et recalculées depuis l’état repris.

Si le chemin est indisponible ou qu’un contact physique empêche durablement la progression, le joueur voit que le personnage attend car son chemin est bloqué. Cette indication ne prétend pas identifier une porte trop étroite sans mesure de cause. La recherche continue et le message disparaît après reprise. Le personnage ne traverse pas les passages entre cartes par ce contrat.

Le serveur coopératif actuel n’exécute pas cet adaptateur ; le Studio prévient que le suivi est réservé au solo, refuse un export coopératif contenant ce réglage et l’admission coopérative commune le refuse également. Les projets sans suivi restent inchangés.

## Validation attendue

Réouverture, annulation et rétablissement Studio ; refus des références et distances invalides ; lecture des anciennes parties et refus de reprise après changement fonctionnel ; priorité fuite/poursuite ; deux gabarits PNJ successifs sur le même trajet, porte étroite, arrêt explicite puis reprise physique après ouverture ; export privé, sauvegarde et jeu installé réellement joués. Les tests et captures restent à exécuter : cette décision ne vaut pas qualification.
