# ADR-0080 — Préférences joueur locales et profils

Statut : réalisation autorisée le 27 décembre 2026 pour UX-32 et UX-33 ; qualification fonctionnelle et visuelle distincte.

## Décision

Le contrat versionné `forge_core::player_preferences` distingue les choix du joueur des documents auteur, du profil physique et des sauvegardes de partie. Le jeu les stocke sous `player-preferences` dans sa racine de sauvegarde. Pour un jeu autonome admis, cette racine est dérivée de l’identité de projet (`games/{project.id}/saves`), et non du titre. Le stockage utilise `DocumentStore` avec contrôle de révision et remplacement préparé ; une lecture invalide conserve le fichier et affiche une erreur, sans le remplacer implicitement.

En l’absence de fichier joueur, les touches physiques D/A/W/S, la taille et la sensibilité à 100 %, l’affichage du locuteur et les valeurs audio par défaut préservent le comportement précédent. Pour un jeu autonome, la livraison transmet aussi les valeurs initiales auteur de volume général, musique, sous-titres et mouvement réduit ; elles initialisent le profil seulement sans préférence enregistrée. Les valeurs initiales sont conservées dans le document pour la réinitialisation. Les documents antérieurs sans champ audio ou sans valeurs initiales restent lisibles avec les valeurs de compatibilité.

Le panneau en jeu F3 permet d’enregistrer deux profils, sous-titres, nom du locuteur, taille, sensibilité, mouvement réduit, quatre volumes et langue, et d’affecter des touches physiques de déplacement parmi les touches proposées. Les affectations répétées sont refusées avant écriture ; Échap, F2 et les autres raccourcis réservés ne peuvent pas être affectés. Le panneau suspend les entrées de déplacement et les raccourcis de partie ; sa fermeture ne redonne pas le contrôle sans nouveau clic. La préférence de mouvement réduit supprime le retour progressif de la distance caméra tout en respectant sa limite de collision. Les changements ne sont appliqués qu’après enregistrement réussi.

Les textes de dialogue restent disponibles sans audio. Les noms de locuteur et la taille de texte sont appliqués à la présentation concernée ; les traductions de dialogue déclarées utilisent la langue demandée et ses replis, en conservant les réactions de village précédant le texte. Les autres réglages graphiques et l’édition des jeux restent régis par leurs contrats existants.

## Limites de preuve

Les contrôles CPU du contrat ne prouvent ni rendu ni accessibilité graphique. Le parcours du panneau, le pointeur, les raccourcis, la relance de deux profils, les deux jeux de même titre, la reprise de dialogue et l’examen aux résolutions du projet exigent les essais natifs et visuels dédiés. Le lecteur d’écran et les ressources audio réellement installées demandent leur propre vérification. La persistance après une coupure électrique sur tous les systèmes de fichiers n’est pas garantie par le stockage.
