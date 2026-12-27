# ADR-0068 — Coexistence des variantes de pipeline d’un asset consolidé

**Statut :** décision de principe autorisée par le propriétaire le 13 décembre 2026 ; implémentation et qualification en cours. Aucune publication au Vault de référence n’est déduite de cette décision.

## Contexte

Des sources HDRP sont conservées comme alias d’owners convertis URP. Un alias identifie une source historique : il ne prouve pas l’équivalence du modèle, des matériaux ou du rendu des deux pipelines. Le `prepare` canonique refuse de promouvoir à nouveau cet alias ; ce refus doit rester effectif. ADR-0067 permet de réviser le modèle d’un owner et de conserver des révisions historiques, mais ne démontre pas la coexistence active des variantes.

Le propriétaire autorise le 13 décembre la coexistence URP/HDRP, avec Tomb_02 comme pilote, puis son extension au lot après validation. Les 98 alias relevés dans le lot ne constituent ni 98 modèles HDRP validés ni une preuve d’équivalence.

## Décision

- Préserver les IDs, modèles, pins et retouches URP actifs ainsi que les alias historiques et leurs références. Une variante HDRP dispose d’une identité distincte, déterministe et liée explicitement à son alias source, à son owner et à sa provenance ; un renommage utilisé pour contourner la garde canonique est interdit.
- Avant toute publication, une transition dédiée vérifie sous les verrous appropriés les révisions de base, l’unicité des identités, le prefab, les niveaux de détail, les matériaux et dépendances, les licences et les empreintes des modèles. Elle refuse les changements concurrents, incohérences, dépendances manquantes et ambiguïtés ; aucun owner préexistant ne doit être remplacé implicitement.
- Les LOD sont associés à leur variante et aux seuils source attestés. Tant que la sélection effective des LOD n’est pas prise en charge et qualifiée, le LOD1 est une dépendance conservée, sans carte autonome plaçable ni promesse de bascule runtime.
- Le stockage et les lecteurs doivent conserver les données nécessaires aux deux variantes, aux placements existants et à leur réouverture par identité et hash. Les anciennes références restent résolubles sans mélange de pipeline ni modification silencieuse de leur modèle. Les chemins de reprise et de retour arrière sont vérifiés.
- La publication reste distincte de la fidélité : les réserves sur le matériau HDRP, le rendu Unity, les collisions, Studio et le runtime restent explicites tant qu’elles ne sont pas prouvées. Après une publication ou modification de fiche, reconstruire et vérifier l’index sémantique du catalogue actif entier, puis actualiser le classeur de suivi.

## Validation et limites

Le pilote Tomb_02 doit démontrer la fermeture et les hashes des sources et des deux LOD, la préservation des owners et aliases URP, les refus de collision et de changement concurrent, l’atomicité, la reprise et le retour arrière, ainsi que la réouverture des anciennes et nouvelles références. Les tests de format et les rendus Blender ne prouvent pas la fidélité HDRP ni les parcours Studio/runtime. Le placement se vérifie dans l’éditeur existant, sans créer de carte ou de workspace de test, en préservant les travaux de l’utilisateur.

Les sources et intermédiaires nécessaires restent disponibles jusqu’à la validation et à la vérification des dépendances ; les copies inutiles ne sont retirées qu’après clôture contrôlée. Les refus de la revue automatique antérieurs restent applicables et ne sont pas contournés. Aucune extension au reste du lot ni aucun verdict de qualification n’est déduit de cet ADR.
