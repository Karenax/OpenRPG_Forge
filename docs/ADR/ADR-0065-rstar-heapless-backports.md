# ADR-0065 — Backports rstar pour heapless 0.9.4

Décision approuvée par le propriétaire le 1er décembre 2026.

## Contexte

Geo sélectionne rstar 0.12.2 pour Landmass. Parry sélectionne rstar 0.13.0 pour la physique. Les deux versions déclarent heapless 0.8. Les avis RustSec RUSTSEC-2026-0574 à RUSTSEC-2026-0582 concernent cette version et sont corrigés en 0.9.4. Les contraintes des parents maintiennent deux branches rstar distinctes. [RustSec](https://rustsec.org/advisories/RUSTSEC-2026-0574.html)

## Décision

Réutiliser les deux archives rstar publiées avec un delta d’une ligne dans chaque manifeste Cargo normalisé. La contrainte `0.8` devient `=0.9.4`. La version de chaque paquet, le code Rust et les autres métadonnées de l’archive sont conservés. Le benchmark autonome partage les mêmes sources. Le worker WASM et les contrôles du Studio incluent le manifeste et les sources de rstar 0.12.2 dans leurs empreintes.

| Version | Commit Georust | SHA-256 de l’archive crates.io |
| --- | --- | --- |
| 0.12.2 | `c8c5bf9e41468281d030869d409e3f67f1aaf5b7` | `421400d13ccfd26dfa5858199c30a5d76f9c54e0dba7575273025b43c5175dbb` |
| 0.13.0 | `82c969d4677a6f624900056e044d7e7ec8439c18` | `5912b862fa5ffb462607bfd1e35036c458c537921f508c8235a83d5f3987edfe` |

Les archives déclarent MIT OR Apache-2.0. Les deux textes proviennent des commits cités. Le manifeste amont `Cargo.toml.orig` et le lockfile amont éventuellement fourni restent des pièces de provenance. Le workspace Forge et le benchmark utilisent leurs propres lockfiles. [Sources rstar 0.12.2](../../third_party/rstar-0.12.2/Cargo.toml) · [Sources rstar 0.13.0](../../third_party/rstar-0.13.0/Cargo.toml)

## Retrait

Retirer chaque patch lorsqu’un parent compatible sélectionne une version maintenue qui résout une version corrigée de heapless. Refaire le contrôle des sources et des licences, les scans des deux lockfiles, le worker WASM, le benchmark, les tests de physique et la recette du jeu exporté concernés. Les reçus d’exécution et de livraison établissent les résultats obtenus pour le candidat.
