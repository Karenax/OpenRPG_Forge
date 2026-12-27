# ADR-0090 — Matières et ambiance d’une zone

## Décision du 27 décembre 2026

Le propriétaire autorise les extensions nécessaires au registre des 154 points, avec conservation des données. ART-11 et ART-12 utilisent le même journal que les autres retouches. Un style appartient à un projet identifié et à une zone. Il ne dépend ni du nom commercial ni de la dernière palette ouverte. Il ne modifie aucun fichier d’origine.

La retouche facultative `scene_look` version 1 regroupe deux sections indépendantes.

- Une palette nommée décrit la matière et la teinte sRGB des parois et des dalles, puis celles du linteau qui sert de repère à l’entrée. Les quatre matières sont des finitions paramétriques. Aucun fichier du Vault n’est requis.
- L’ambiance définit une minute locale fixe de 0 à 1439, un temps dégagé, couvert ou brumeux, une correction de –3 à +3 IL et la lumière d’appoint intérieure. L’heure de présentation reste indépendante du temps des quêtes, des horaires des habitants et des sauvegardes.

L’absence d’une section conserve le comportement hérité. Une palette incomplète, une identité de projet différente, une version inconnue et les valeurs hors bornes échouent avant mutation. Retirer les deux sections passe par le retrait explicite de la retouche. Le Studio prépare une commande liée à la révision et au contenu de la zone. L’annulation et le rétablissement repassent par le journal existant.

## Compatibilité

Le document courant passe à la version 21 lorsqu’un style est présent. Les archives complète, compacte et différentielle utilisent respectivement les versions 58, 59 et 60 lorsque la tête ou son historique nécessite ce champ. L’API de module minimale est 20 dans ce cas. Le chargeur refuse une version minorée même après annulation. Les anciennes zones qui n’utilisent aucune de ces extensions gardent leur format.

L’adaptateur des bâtiments partage les formes et les collisions entre les chemins d’éclairage standard et acquis. La matière du linteau peut différer des autres faces. Le retrait rétablit les matières d’origine. Les réglages de confort de l’atelier ne sont pas exportés.

## Portée de la preuve

Les contrôles de format, de lecture autonome, de rendu et de parcours dans Studio ont des résultats distincts dans le registre. Un examen de paramètres sans image ne valide ni la lisibilité des matières ni le passage entre intérieur et extérieur.
