# ADR-0066 — Nouvelle identité du vérificateur SourceGraph global

**Statut :** accepté par le propriétaire le 6 décembre 2026 ; mise en service soumise aux contrôles ci-dessous.  
**Décisionnaire :** propriétaire OpenRPG Forge.

## Contexte

Le vérificateur global SourceGraph était épinglé à `d4937d61a6b956a2596c2e9112e791fd6c08d2037920a298a20bbb90b99f62f7`. Le binaire présent dans le cache Cargo partagé porte une autre empreinte (`130569fdb7e6d6f74e1ba86b4877401ae6f04ed799d4642db4cded25d776b492`) et doit donc être refusé. La provenance du binaire correspondant à l'ancien pin n'a pas été retrouvée.

Un candidat a été reconstruit isolément depuis le commit `821c47c2ae31894365dff3133ad0176285c422a9` ; son SHA-256 est `dbd2dbcea516fc3a8c7caa6f2bf85101660b591fed5d7ed7a33bea7264d7671b`. La construction et dix tests Rust ciblés sont décrits dans le reçu local `Preuves-et-analyses/rapports/source-graph-pin-requalification-20261205-bfec172f/source-graph-verifier-candidate-build-result.v1.json`. Des essais isolés ont aussi couvert 20 tests Python, dix cas négatifs et sept carriers privés de trois familles ; ils ne constituent pas une qualification d'asset.

## Décision

Le propriétaire autorise l'adoption du candidat comme **nouvelle identité**, sans prétendre restaurer ni égaler octet pour octet l'ancien exécutable. Le vérificateur global et le helper de géométrie détachée utilisent désormais le même binaire adressé par son empreinte :

```text
.build/asset-conversion/tooling/source-graph-carrier-verifier-global/
sha256-dbd2dbcea516fc3a8c7caa6f2bf85101660b591fed5d7ed7a33bea7264d7671b/
verify_source_graph_carrier.exe
```

L'installation utilise une création sans écrasement et une vérification SHA-256 après copie. Elle ne modifie pas le binaire du cache Cargo partagé. Les profils spécialisés Mountain Temple et Walkway conservent leurs propres pins, sélection et limites ; aucun repli croisé n'est ajouté. Le profil global conserve sa limite de 512 Mio et refuse tout binaire absent ou d'empreinte incorrecte.

## Mise en service et limites

Avant toute importation reposant sur ce changement, vérifier les quatre fichiers actifs du skill et leurs hashes, rejouer les tests ciblés de routage et du helper détaché, les refus et les profils spécialisés, puis inspecter des carriers réels par la route officielle. Une validation en échec suspend la route concernée ; elle ne doit pas être contournée. Les résultats post-changement sont conservés dans les preuves locales du projet.

Le 6 décembre, la route officielle a inspecté Cart LOD0 à LOD4, Coffin LOD0 et EuropeanBeech LOD0 avec la nouvelle empreinte ; les 20 tests ciblés passent. Le test simulant l'absence du vérificateur utilise maintenant un chemin temporaire absent, car le vérificateur global est effectivement installé. Les hashes finaux, les profils et les limites sont consignés dans `Preuves-et-analyses/rapports/source-graph-pin-requalification-20261205-bfec172f/post-adoption-receipt-20261206.json`. Cette vérification couvre les sept carriers cités, pas toutes les familles.

Les compilations ultérieures du crate d'assets ont régénéré l'exemple dans le cache Cargo partagé : son empreinte observée est devenue `ec4c965d74ca1aceb25b1245a968c8504b8429c2d472e70719bd7157fabc89f3`. Cet exécutable de cache n'est pas le vérificateur versionné choisi ci-dessus ; le routage global reste épinglé à `dbd2…7671b`. Les validations et preuves antérieures décrivent l'état observé au moment de leur exécution.

La décision n'atteste ni l'équivalence de toutes les familles SourceGraph ni la compilation shader, le rendu GPU, la visibilité, le placement, la sauvegarde ou le runtime Studio. Aucun asset n'est qualifié par cette seule décision. La publication au Vault conserve ses exigences de provenance, de qualification et d'indexation sémantique complète.

## Retour arrière

En cas d'échec, restaurer les quatre fichiers du skill à leurs empreintes antérieures et conserver le binaire versionné inutilisé. Ne pas écraser le binaire partagé. Le pin historique restauré refusera ce binaire partagé tant qu'une copie correspondant à son empreinte n'est pas retrouvée.

## Candidat complémentaire RGBA8 sRGB — 6 décembre 2026

Le propriétaire a autorisé la promotion du candidat `6fcf4f9258a5201885471ddfcc7b576410af15a11f1137e2b8b4705b21182628` après réussite des validations du workspace. Le rejeu `cargo xtest --locked --offline -j 2` a réussi ; Clippy workspace, tous targets et fonctionnalités, a réussi avec les 101 fixtures de l'archive historique `OpenRPG_ImportWork/native-hdrp-nine-source-programs-v1/foliage-renderer-runtime-v1/source-v40`, vérifiées contre leur inventaire. Cette archive est désignée pour ce contrôle et n'est pas déclarée canonique. Les journaux correspondants sont `rgba8-workspace-xtest-replay2-20261206.log` et `rgba8-workspace-clippy-fixtures-v40-20261206.log` dans `Preuves-et-analyses/rapports/source-graph-pin-requalification-20261205-bfec172f/`.

La tentative d'installation du candidat a été rejetée avant lancement par la politique de l'outil (`CreateProcess ... rejected by policy`, sans motif plus précis). Aucune sauvegarde de promotion ni destination adressée par `6fcf…` n'a été créée ; les quatre fichiers actifs conservent leurs empreintes antérieures. Le pin officiel demeure donc `dbd2…7671b` et les inspections officielles post-promotion n'ont pas eu lieu. Le candidat et les preuves restent isolés ; ne pas le présenter comme installé ou le refus comme une validation de sécurité.
