# ADR-0084 — Catalogue partagé pour les textes d’interface

Statut : réalisation autorisée le 27 décembre 2026 ; qualification des parcours séparée.

## Décision

Les textes d’interface concernés sont déclarés dans un catalogue JSON v1 embarqué, utilisable hors ligne par le code Rust natif et WASM. Le contrat commun `forge_core::localization` vérifie les clés, la taille et la syntaxe des modèles, l’égalité des variables nommées entre langues et formes, et les formes singulière et plurielle. Les variables sont injectées comme valeurs, sans réinterpréter leur contenu. Un paramètre absent ou une clé inconnue produit un message de secours compréhensible sans exposer la clé interne.

Le choix cherche la langue exacte, puis sa langue de base, puis le français de secours. Les règles de pluriel mises en œuvre couvrent les entiers français et anglais : 0 et 1 au singulier en français, 1 au singulier en anglais. Le catalogue refuse une langue présentant des variables ou formes incohérentes. Les autres langues non déclarées reviennent au français : cette décision ne prétend pas implémenter les règles de pluriel de toutes les langues.

Les premiers raccords couvrent les libellés d’audit Studio, le nombre de problèmes et les libellés du panneau de préférences joueur. Le choix de langue utilisateur est conservé dans les préférences joueur ; les contenus et noms d’auteur restent leurs données originales, sauf traduction explicite de dialogue fournie par le contrat audio. Aucune traduction automatique n’est réalisée. Les traductions des autres textes et états, les surfaces du launcher, les captures et la recette clavier/lecteur d’écran restent à traiter et qualifier ; un catalogue partiellement utilisé ne prouve pas une interface entièrement traduite.

## Compatibilité et tests

L’absence de préférences utilise les valeurs antérieures ; les catalogues ne modifient pas les documents de monde ni les commandes. Tests ciblés attendus : 0, 1, plusieurs, texte long, langue et clé manquantes, variables absentes ou incohérentes, nom d’auteur avec caractères spéciaux, ainsi que vérification des surfaces accessibles aux résolutions du projet. Les résultats d’exécution et leurs limites sont suivis séparément de cet ADR.
