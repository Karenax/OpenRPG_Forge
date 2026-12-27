# ADR-0071 — Présence des propriétés de collision Unity

**Statut :** décision approuvée par le propriétaire le 15 décembre 2026 ; implémentation et qualification en cours. Aucun asset ni comportement physique n'est qualifié par cette décision.

## Contexte

Le prefab `SM_Mountain_C` importé dans une référence Unity 2021.3.30f1 ne présente pas les trois propriétés de surcharge de layers requises par l'adaptateur Forge. Une sonde y lit correctement `m_Enabled` ; la version et les réglages du projet d'origine restent inconnus. La proposition détaillée figure sous `H:/OpenRPG/.build/tmp/proposition-compatibilite-physique-mountain-c-20261215.md`.

## Décision

Autoriser une représentation versionnée de la présence des propriétés par collider, distincte de leurs valeurs sérialisées. Les identités, version de sonde et preuves doivent être liées au composant ; les états partiels, inconnus ou contradictoires sont refusés. Une propriété absente ne vaut pas une valeur zéro implicite. La liste des versions admises à une interprétation compatible reste vide jusqu'à qualification explicite ; les charges existantes conservent leurs décisions et refus. Les surcharges non prises en charge demeurent refusées.

## Qualification

Tester absence, valeur nulle ou non nulle, propriétés manquantes, contradictions, doublons, versions et identités invalides ainsi que l'atomicité et la non-régression des charges sans nouveau bloc. Vérifier la sonde par un contrôle positif portant sur les propriétés concernées, les paramètres de contact et la compatibilité des versions avant toute interprétation. L'absence sérialisée ne démontre ni les réglages du projet original ni la parité PhysX/Rapier. Cuisson, contacts, Studio/runtime et publication restent des validations distinctes.