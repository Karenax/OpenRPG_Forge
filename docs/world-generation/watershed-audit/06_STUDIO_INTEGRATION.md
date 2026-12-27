# 06 · Intégration dans OpenRPG Studio

**Proposition.** Un panneau dans le parcours actuel de génération/édition de zone, pas un nouvel éditeur. Les préréglages sont des recettes admises pour n’importe quel monde, pas des dépendances Tidewater ou à une démo.

## Parcours auteur

1. **Choisir un profil** (Vallée enneigée, Bassin alpin, Côte à récifs, Archipel), taille et résolution proposées, seed visible et copiable. Modes Simple / Avancé : relief, humidité et densité en premier, détails par couche ensuite. Un résumé indique ce que la taille autorise et ce qui n’est que décor.
2. **Prévisualiser** la même recette à basse résolution : vue top-down du relief, bassins, masques, transitions, chemins et zones verrouillées. Queue annulable ; avertir si résolution/choix approximatif changera les détails. Une preview ne modifie aucun fichier actif.
3. **Générer une proposition haute résolution**, distinguer calcul, validation, transfert. Montrer les écarts : régions/instances/flux, zones non traversables, collisions à reconstruire, références manquantes, provenance et coût prévisionnel qualitatif. Aucun écrasement silencieux.
4. **Régénérer une couche** et afficher son cône de dépendances. Ex. desceller le changement de densité ne retouche pas le relief ; déplacer le lit invalide berges, végétation proche, traversabilité et données de navigation concomitantes. Le verrou protège son périmètre, pas le système aval si une contradiction s’ensuit : afficher le conflit à résoudre.
5. **Comparer et promouvoir** : conserver les overrides, tenir un résultat parent figé et offrir annuler/rétablir. Un déplacement/suppression d’instance devient un override adressé par ID stable (tombstone pour suppression) plutôt qu’une perte d’auteur. Modifier le relief à la brosse comme aujourd’hui. Sur perte d’un point d’ancrage, remapper seulement sur règle explicite et déterministe ; sinon conflit manuel.
6. **Sauvegarder et partager** une recette versionnée autonome (unités, graine, versions, paramètres, IDs de références/pins et provenance), un préréglage léger, ou un module jouable matérialisé. L’import d’une recette n’applique rien avant preview ; assets manquants indiqués ; l’ouverture d’une ancienne carte n’exige aucune migration ou recomposition silencieuse. Les anciens formats ne sont pas modifiés dans l’étude.

## Points de couture Forge

- `apps/forge_studio/src/authoring_vegetation_recipe.rs` : contrôles existants par couche végétale et voie ordinaire de régénération. La réutiliser, ne pas remplacer son dialogue par un assistant IA.
- `apps/forge_studio/src/authoring_regeneration_review.rs`, `authoring_zone.rs` : revue/receipt et vérification de la tête source ; `crates/forge_project/src/zone_authoring/regeneration.rs::review_regeneration` / `prepare_regeneration` : compare les bases ; `promotion.rs` : promotion existante à étendre, pas à contourner.
- `crates/forge_project/src/zone_authoring/session/source_blobs.rs` : retenir les sources nécessaires à annuler/rétablir. Une proposition calculée pour une tête périmée est refusée, et une erreur réseau/GPU conserve la précédente.
- MCP : exposer les mêmes opérations admissibles que le Studio lorsqu’une couverture manque, par extension explicite des interfaces existantes ; aperçu, diff et contrôle de version avant promotion ; aucune commande de rendu, publication ou prise de décision réservée à l’IA. Ne pas annoncer de tool de génération qui n’existe pas.

## Acceptation Studio/jeu/export

- Démonstration opérée sans IA : choisir, prévisualiser, générer, tracer une berge, protéger une parcelle, supprimer une instance, régénérer seulement la végétation, enregistrer, fermer/réouvrir, exporter, relancer dans un launcher propre. Contrôler résultat, partage de IDs et collision sur même repère.
- Test d’auteur : deux essais depuis la même recette/version fournissent le même contenu canonique sur deux postes ou export figé identique ; sauvegarde legacy charge avec et sans le composant ; annulation/rétablissement et anciennes têtes couverts.
- UX mesurée : délai première image, action requise, temps de correction ; qualité jugée par des points de vue du sol et par navigation, pas une capture du menu seul.
