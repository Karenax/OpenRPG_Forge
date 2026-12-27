# ADR-0072 — Route d'inspection bornée des carriers Mountain C schema 8

**Statut :** proposé et implémenté localement le 15 décembre 2026, en attente de décision
du propriétaire sur la conservation durable de la route. Aucun asset n'est qualifié par
cette décision.

**Décisionnaire :** propriétaire OpenRPG Forge.

## Contexte

Le vérificateur SourceGraph global reste épinglé à
`dbd2dbcea516fc3a8c7caa6f2bf85101660b591fed5d7ed7a33bea7264d7671b` (ADR-0066). Il refuse
les deux carriers privés schema 8 assemblés le 15 décembre 2026 dans
`.build/tmp/mountain-c-carrier-20261215` :

```text
Error: "unknown field `derived_mask_textures`, expected one of `schema_version`,
`source_program_sha256`, `source_material_sha256`, `forward`, `prepass`, `libraries`,
`textures`, `scene_textures`, `state`, `requires_original_vertex_color`,
`normal_decode_modes`, `scalar_parameters`"
```

Le refus est attendu : ce binaire ne connaît pas le champ `derived_mask_textures` du
contrat schema 8. Le lecteur courant
`crates/forge_assets/examples/verify_source_graph_carrier.rs` rouvre déjà les deux GLB et
produit un rapport `forge.source-graph.carrier-reopen` avec `schema_version: 8`.

Remplacer le vérificateur global ou modifier ses pins pour admettre ce candidat
élargirait la route globale à un contrat non qualifié. Il faut au contraire une route
d'inspection séparée, bornée aux octets exacts examinés et à l'exécutable de travail
utilisé, sans aucun repli.

## Décision

Ajouter au skill `openrpg-import-assets` (`scripts/glb_inspect.py`) un profil local
`mountain_c_sourcegraph_s8_candidate` :

1. sélection uniquement par le SHA-256 complet des octets du carrier, jamais par les
   métadonnées du GLB ;
2. périmètre limité aux deux hashes suivants :

   ```text
   af54b80d163d95730fc7c1b57605333dd4bfcca9dc592300644c2d4748fe3d75
   28f7f04af8dc65f7d8e0c920eb4d338ead10e01ebc459c37605212cbc2b73b57
   ```

3. exécutable exigé, à chemin fixe :

   ```text
   .build/asset-conversion/tooling/source-graph-carrier-verifier-mountain-c/sha256-9f3b791a77252df224f955c35071eb8010b676cd18c8fa196494502c86e09ef8/verify_source_graph_carrier.exe
   ```

   avec le SHA-256 exact
   `9f3b791a77252df224f955c35071eb8010b676cd18c8fa196494502c86e09ef8` ;
4. budget Standard de 512 Mio, aucun argument `--large-desktop`, aucun repli vers les
   profils global, LargeDesktop, Walkway ou géométrie détachée ;
5. échec fermé avant invocation si le binaire est absent, si son empreinte diffère, ou
   après invocation si le rapport ne porte pas le schéma attendu et le hash exact du
   carrier ;
6. aucun remplacement du vérificateur global, de son chemin ou de ses pins ; les profils
   existants conservent leur sélection et leurs limites.

Le profil ne réalise qu'une réouverture de conteneur et de matériau. Il ne qualifie ni le
chargement Studio du schema 8, ni le GPU, ni HDRP, ni le placement, ni le runtime. Il ne
vaut ni admission d'asset, ni publication au Vault, ni indexation.

## Preuves locales du 15 décembre 2026

| Élément | Valeur |
| --- | --- |
| Carrier LOD0 | `SM_Mountain_C_LOD0.sourcegraph-s8.candidate.v1.glb`, 163 020 476 octets, SHA-256 `af54b80d…8fe3d75` |
| Carrier LOD1 | `SM_Mountain_C_LOD1.sourcegraph-s8.candidate.v1.glb`, 162 353 076 octets, SHA-256 `28f7f04a…c2b73b57` |
| Exécutable immuable | 1 062 912 octets, SHA-256 `9f3b791a…86e09ef8`, construit le 15 décembre 2026 à 21:29:52 |
| Réouverture LOD0 | sortie 0, `schema_version: 8`, 9 textures auteur, 66 mips natives, 12 072 sommets, 22 830 triangles |
| Réouverture LOD1 | sortie 0, `schema_version: 8`, 9 textures auteur, 66 mips natives, 6 082 sommets, 11 414 triangles |

Les rapports de réouverture sont conservés dans
`.build/tmp/mountain-c-inspection-route-20261215/reopen-LOD0.json` et
`reopen-LOD1.json` ; le récapitulatif des deux inspections par la route Python est dans
`route-evidence.json`. Le refus du vérificateur global sur LOD0 a aussi été reproduit le
15 décembre 2026 ; il n'a produit aucun rapport. Le reçu durable est
`Preuves-et-analyses/rapports/outputs/lot100-mountain-c-inspection-route-20261215.v1.json`.

Tests ciblés exécutés depuis `C:/Users/Fred/.codex/skills/openrpg-import-assets/scripts` :

```text
python -X utf8 -m unittest test_glb_inspect_source_graph_routing -v
Ran 17 tests ... OK
```

Ils couvrent la sélection exacte des deux hashes, la non-sélection des autres carriers,
l'absence de repli détaché, l'absence du binaire, une empreinte erronée, un rapport lié à
un autre carrier et une réouverture réelle. Les onze tests antérieurs de la même suite
restent verts.

Le test de régression `H:/OpenRPG/scripts/assets/test_importer_source_graph_scope.py`
créait encore son faux binaire sous `.build/cargo-target/debug/examples` alors que la
route globale pointe désormais vers son artefact versionné. Il dérive maintenant le
chemin du module inspecté ; il passe sans modifier le comportement de la route globale.

Empreintes des fichiers du skill après changement :

| Fichier | SHA-256 |
| --- | --- |
| `SKILL.md` | `54b26bae2e8bf135ba99248437a602f096aae3aa2fdd6b2f5bbd814afef6a661` |
| `scripts/glb_inspect.py` | `becb9e733ca0ac0b4e5ddfbaa454f3d334016814b561d2505c91502248c853d9` |
| `scripts/test_glb_inspect_source_graph_routing.py` | `d639c9e7ab203bf21d7afa52e774b3040177e8b68d5e04bf93b212eeed257373` |

## Limites

- L'exécutable est un artefact de build partagé, non versionné. Toute reconstruction peut
  changer son empreinte et ferme la route jusqu'à une nouvelle vérification documentée.
  Cette route n'est donc ni un pin de release, ni une provenance durable.
- Les deux carriers restent des candidats privés sous `.build/tmp`, non admis et non
  durables. Toute reconstruction change leur hash et ferme la route.
- La réouverture ne prouve pas l'authenticité hors bande des ancres de textures dérivées,
  la fidélité HDRP, la compilation WGSL, le rendu GPU, la mémoire, les collisions, le
  chargement Studio, le placement ou le runtime.
- Le loader GLB du Studio refuse toujours le schema 8 ; cette route ne modifie pas ce
  comportement.
- Aucune publication au Vault, aucun commit et aucune suppression ne sont autorisés par
  cette décision.

## Retour arrière

Retirer le profil et sa branche de sélection de `scripts/glb_inspect.py`, retirer les tests
et le paragraphe de documentation associés, et conserver les rapports d'essai. Les pins et
chemins du vérificateur global, de LargeDesktop, de Walkway et de la géométrie détachée
restent inchangés ; aucun binaire versionné ne doit être écrasé.
