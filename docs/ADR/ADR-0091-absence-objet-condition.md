# ADR-0091 — Condition d’absence d’objet

Statut : candidat, 27 décembre 2026. Décision propriétaire autorisée dans le cadre IA-37 ; validation et rejeu encore en cours.

## Décision

`Condition::LacksItem { item }` exprime que l’acteur considéré ne possède aucune unité de l’objet référencé. L’acteur absent ne satisfait pas la condition. L’objet doit exister dans le document. Elle se compose avec `All` et `Any` et suit les mêmes transactions, validation, audit et sauvegarde que les conditions existantes. Pour deux preuves A et B, les branches `All(HasItem(A,1), LacksItem(B))` et `All(HasItem(B,1), LacksItem(A))` refusent toutes deux l’inventaire qui contient A et B.

Cette exclusivité ne prouve pas qu’une quête antérieure est terminée ni qu’une preuve ne peut pas être obtenue ou ramassée autrement. Ces propriétés doivent être établies par le contenu et le parcours de jeu. Aucun changement de sauvegarde n’est nécessaire : cette condition ne crée aucun état persistant.

## Passage conditionné

Un passage peut porter `required_quest`, identité facultative d’une quête de sa carte source. Le départ doit refuser le franchissement tant que cette quête n’est pas terminée pour l’acteur : la porte peut avoir été ouverte directement, ce qui ne doit pas contourner le contrôle. Ce champ est absent des données anciennes. La configuration du passage et l’aperçu restent des commandes normales du workspace ; un changement de carte de destination conserve le prérequis, sauf choix explicite de l’auteur. La référence doit être validée contre le document de la carte source.

La variante est prévue au minimum pour l’API module 24. Les gardes V1 et V2, les versions compatibles et les tests d’export relèvent du raccord en cours. L’absence de condition reste le comportement antérieur ; aucune sauvegarde additionnelle n’est prévue puisque l’état de quête est déjà conservé.

## Compatibilité et distribution

La variante JSON additive `lacks_item` ne change pas les octets des documents existants. Un exécutable ancien ne reconnaît pas cette variante ; un module qui l’utilise doit donc annoncer au minimum l’API module 23. Le détecteur `GameplayDocument::uses_lacks_item_condition` explore dialogues, solutions et échecs de quête, capacités et rencontres, y compris les conditions imbriquées. Les scripts actuels ne contiennent pas de `Condition` : leurs instructions `If` comparent une variable. L’export, les historiques et le refus de rétrogradation doivent appliquer ce minimum avant toute qualification ; leur intégration est coordonnée séparément.

## Preuves à obtenir

Vérifier absence/présence, référence inconnue, acteur absent, combinaisons imbriquées et détection de chaque surface ; éditer et prévisualiser dans le Studio, annuler/rétablir, sauvegarder et rouvrir ; rejouer les deux consommations, la porte ouverte directement avant la fin de quête, le passage, la reprise et la possession des deux preuves dans le jeu exporté depuis son launcher. Aucun contrôle non exécuté n’est considéré réussi.
