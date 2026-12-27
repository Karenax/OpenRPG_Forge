# ADR-0070 — Textures dérivées attestées de SourceGraph

**Statut :** décision approuvée par le propriétaire le 15 décembre 2026 ; implémentation et qualification en cours. Aucun asset n'est qualifié par cette décision.

## Contexte

Le matériau HDRP de `SM_Mountain_C` utilise onze textures ; la limite actuelle est dix. Le regroupement des paires de normales et le décodage du masque BC6H nécessitent des dérivés distingués des captures natives. Les sondes et leurs limites sont décrites dans `H:/OpenRPG/.build/tmp/proposition-adr-textures-derivees-attestees-mountain-c-20261213.md` et le reçu `lot100-mountain-c-mask-full-texel-20261215.v1.json`.

## Décision

Autoriser une représentation versionnée et distincte des textures natives pour les dérivés attestés : paires de normales RGBA8 et masque BC6H décodé en RGBA16Float. L'identité et les empreintes des sources et dérivés, les paramètres, mips et samplers doivent être vérifiés ; les transformations non reconnues et preuves incohérentes sont refusées. Aucune conversion silencieuse, ni modification ou affaiblissement du garde des captures natives, n'est autorisée. Les anciens formats conservent leurs comportements. Les choix concrets de schéma et limites doivent être vérifiés avant admission.

## Qualification

Tester les données valides et altérées, les bornes, mips, canaux et samplers, la compatibilité des versions existantes et le maintien des refus natifs. Qualifier séparément le transport, le GPU Forge, les limites de bindings et de mémoire, le matériau HDRP complet et sa comparaison Unity, puis les collisions et le parcours Studio/runtime. La sonde Unity de référence n'établit ni le projet original ni la parité complète. Publication, index sémantique et retrait des copies n'interviennent qu'après les contrôles requis du Vault.