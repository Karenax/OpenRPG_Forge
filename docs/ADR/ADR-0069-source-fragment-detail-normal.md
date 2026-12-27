# ADR-0069 — Seconde normale des matériaux SourceFragment

**Statut :** extension autorisée par le propriétaire le 13 décembre 2026 ; implémentation et qualification en cours. Aucun asset ni rendu HDRP n’est qualifié par cette décision.

## Contexte

Huit toits du lot utilisent le matériau HDRP `M_Roof_02` et un graphe qui mélange une normale principale et une normale de détail. Le contrat SourceFragment actuel ne transporte qu’une normale. Réduire les deux textures à une seule sans preuve changerait notamment le filtrage et les mipmaps.

## Décision

Ajouter une version explicitement nouvelle du contrat SourceFragment pour une seconde normale et son mélange, avec texture embarquée bornée et vérifiée, paramètres UV, force et mode de mélange explicitement validés. Les versions existantes conservent leurs comportements et leurs refus. Une combinaison ou un mode non pris en charge doit être refusé, jamais ignoré silencieusement. Tant que le chargeur et les passes de rendu ne prennent pas intégralement en charge la nouvelle version, le moteur doit la refuser explicitement.

Le mode de mélange envisagé est celui observé dans le nœud `NormalBlend` Default de la copie locale ShaderGraph 12.1.7 : normalisation sûre de `(A.xy + B.xy, A.z * B.z)`. La version Unity effectivement utilisée par le pack, le décodage des normales, les samplers, les mipmaps et les conventions UV restent à établir ; aucun défaut non prouvé ne devient une qualification.

## Qualification

Tester la rétrocompatibilité, les données invalides et non finies, les limites et empreintes des textures, les transformations UV et les cas limites du mélange. Vérifier la concordance des passes forward et prépasse, le chargement natif, puis les actifs réels et leur rendu dans l’éditeur de base sans créer de carte de test. Comparer à une référence Unity importée lorsque disponible et mesurer le coût sur la même scène et le même matériel. La publication, la collision, le placement et le runtime restent des étapes séparées ; aucune source ou copie nécessaire n’est retirée avant leur clôture vérifiée.
