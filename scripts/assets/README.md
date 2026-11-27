# Ressources partagées du Vault

Contrat opératoire obligatoire : [stockage et clôture des assets](../../docs/ASSET_STORAGE_POLICY.md).
Il couvre E:/F:/G:, la publication, les copies de travail et leur retrait vérifié.
Ne pas conserver un modèle livré sur E: par défaut ; justifier son usage encore
fonctionnel ou le retirer après comparaison et contrôle des références.
Les caches de décodage des nouveaux plans de réouverture utilisent
`verified_payload_store.py` : copie partagée pendant l'usage, retrait après
consommation. `prepare_reopen_storage.py` ne modifie que des plans non exécutés
et non scellés ; le pilote partagé l'applique aux nouveaux `run` concernés.
Il n'y a aucun quota arbitraire de fichiers ou de volume ajouté.

Voir [ADR-0058](../../docs/ADR/ADR-0058-shared-vault-storage.md). Les lecteurs
et le migrateur sont implémentés ; une bascule physique exige le reçu de
déploiement compatible. F: garde les données, E: les outils et temporaires.

## Format et lecture

GLB bruts et modèles compactés peuvent coexister. Un fichier compacté garde
son chemin logique mais contient `ORPVLT1`, pas un GLB physique. L'enveloppe
référence des segments par SHA-256, partagés dans des packs immuables de
256 Mio sous `.forge-storage/packs`. Les segments suivent les vues GLB et
sont découpés à 4 Mio ; le codage est brut ou zlib, sans perte.

`forge_delivery::vault_storage` restitue le GLB exact avant transport
Studio/Web et validation d'assets. IDs, variantes, provenance, licences,
pivots, profils et retouches restent distincts. Les catalogues gardent le
hash du GLB logique : ne jamais le remplacer par celui de l'enveloppe.

Les exports Studio et `forge_delivery pack*` produisent les vrais fichiers
autonomes et excluent les fichiers techniques `.forge-storage`. Pour ouvrir
un modèle dans un outil externe, exporter d'abord le GLB :

```text
vault_storage.exe export VAULT MODEL OUTPUT.glb LIMIT_BYTES
python scripts/assets/vault_storage.py verify VAULT MODEL
```

Le programme natif est l'exemple `vault_storage` du manifeste
`tools/forge_delivery/Cargo.toml`, construit dans le cache partagé. OUTPUT
doit être absent. La limite de stockage suit l'enveloppe GLB u32 ; les budgets
du produit (512 Mio, ou Desktop explicite de 1 Gio) restent inchangés.
La compaction ne qualifie jamais un asset.

Les overlays Unity peuvent aussi porter un `logical_model_alias` pour un ancien
GLB brut dont les octets sont reconstruits depuis un descripteur déjà mutualisé.
`CandidateSharedReader.open` et `iter_logical_model`, ainsi que les exports
`unity_shared_overlay.materialize` et `materialize_candidate_overlay`, vérifient
le descripteur et restituent le GLB logique avec son SHA d'origine. La lecture
directe de l'ancien chemin physique ne fonctionne plus après retrait : utiliser
ces lecteurs ou matérialiser le GLB avant un outil externe. Les anciens lecteurs
qui ne connaissent pas cet alias ne sont pas qualifiés ; l'alias ne modifie ni
les sources achetées ni les droits. Le contrôle de compatibilité précède tout
retrait et ne remplace pas la qualification Studio/runtime.

## Publication des nouveaux lots

Préparer et vérifier avec l'importeur canonique, puis appliquer avec le pilote
du projet, qui conserve tous ses contrôles :

```text
python scripts/assets/publish_assets.py --vault F:/OpenRPG_AssetVault --stage STAGE
```

Il applique d'abord les métadonnées canoniques. La compaction prend ensuite
les modèles publiés et leurs pins dans une seule file SQLite. Si un migrateur
travaille, la publication reste accessible et le travail attend dans cette
file. Sinon le pilote la traite avec le lecteur natif qualifié. Un échec de
stockage est explicitement distinct d'une publication déjà appliquée.
Avant l'application, le pilote refuse une étape qui réintroduit un identifiant
historique consolidé ou qui retire ses métadonnées du modèle conservé. L'étape
doit être préparée de nouveau avec ses références préservées. L'importeur
canonique installé effectue également ce contrôle sous son verrou, y compris
lors d'un appel direct de `asset_import.py apply`.
Lors de la préparation, les entrées déjà consolidées sont ignorées et leurs
identifiants sont consignés dans `superseded_asset_ids` du plan. Pour une fiche
conservée et réimportée avec le même SHA, ses références historiques sont
reprises. Si son modèle a changé, la préparation demande une migration explicite.
Un catalogue composé uniquement d'identifiants déjà consolidés ne produit pas
de nouvelle étape. Les contrats source restent vérifiés sur le catalogue original.
Le retour arrière refuse désormais une révision qui supprimerait des références
consolidées, recréerait une ancienne identité ou désignerait un modèle absent.
Une restauration ou migration explicite est nécessaire avant un tel retour ; les
révisions et leurs données restent intactes.
Sans reçu de déploiement, aucune compaction n'est lancée.
Le reçu doit épingler les chemins et SHA-256 du Studio, du lecteur CLI et du
lecteur Python, ainsi que le SHA-256 du migrateur : leur remplacement rend le
reçu précédent périmé jusqu'à une nouvelle qualification des lecteurs.
La publication canonique reste distincte ; son optimisation est différée si
le reçu est absent ou périmé. Ne pas réécrire un reçu historique pour le faire
correspondre au nouveau binaire.
Le résultat expose `work_retirement=required` et `closure=open` même après une
publication réussie : contrôler et justifier les copies de travail avant de
clôturer le lot selon le contrat. La publication ne purgera jamais implicitement
des sources ou des répertoires mixtes.

Les modèles trop petits et les lots gagnant moins de 1 % ou 1 Mio restent
bruts. Le calcul inclut enveloppes, packs, index et manifests de secours.

## Promotion d'une identité source identique au modèle

Quand une fiche source-support porte exactement l'identifiant de son modèle
converti, elle ne peut pas devenir un alias `consolidated_sources` : le snapshot
Studio refuse un alias qui réutilise une identité active. Le plan canonique
embarque la fiche source complète dans `source_support_provenance` du modèle et
retire la fiche source. `promote_source_duplicates.py` applique cette transition
sous le verrou de l'importeur avec un journal récupérable :

```text
python -B scripts/assets/promote_source_duplicates.py --vault F:/OpenRPG_AssetVault `
  --pack hivemind.medieval-kingdom run --ids IDS.json `
  --stage F:/OpenRPG_AssetVault/metadata/asset-import-staging/LOT `
  --journal F:/OpenRPG_AssetVault/metadata/asset-promotions/LOT.json
```

`plan` valide sans écrire ; `run` publie via `publish_assets.py` ; `finalize`
et `recover` reprennent un journal interrompu. Le stage reste dans le Vault,
exigence de confinement de l'importeur, et ne contient que `plan.json`,
`details.v1.json` et `profiles.v1.json`. Le journal fige les pointeurs source
précédent et réduit : `recover` ne restaure l'ancien pointeur que si la révision
modèle n'a pas été appliquée, sinon il finalise. Aucun modèle, aperçu, paquet,
licence ou source achetée n'est modifié. Le stage est retiré après contrôle ;
le journal, sa transaction et la nouvelle révision source restent sur F:.
Tests : `test_promote_source_duplicates.py`.

## Migration et reprise

Le plan réutilise l'inventaire SQLite central et fige chemins, tailles et
dates, sans reparcourir tout F:. Sources conservées et licences sont exclues.
Un seul écrivain est admis ; les jonctions sont refusées. Sous Windows,
les fichiers déjà ouverts en écriture sont exclus et les sources préparées
sont protégées pendant la transaction.

Les packs sont publiés et relus intégralement par Python et Rust avant
retrait des originaux. `ReplaceFileW` conserve une sauvegarde transactionnelle
jusqu'à son contrôle SHA-256. Le journal de gestion est un JSONL central ;
les reçus F: ne persistent que pour les transactions inachevées.

```text
python scripts/assets/vault_storage.py apply --plan PLAN.json --verify-cli READER.exe --readers-receipt RECEIPT.json --report REPORT.json
python scripts/assets/vault_storage.py recover VAULT TRANSACTION.json --verify-cli READER.exe
python scripts/assets/vault_storage.py apply --resume --plan PLAN.json --verify-cli READER.exe --readers-receipt RECEIPT.json --report REPORT.json
```

Vérifier identité et existence du processus avant de traiter un ancien verrou.
Ne pas l'effacer sur son seul âge. Contrôler les transactions inachevées avant
reprise ; ne pas lancer une seconde migration concurrente.

L'index conserve aussi les manifests dans un même fichier SQLite. Une
restauration explicite d'une enveloppe manquante est possible sans écraser
de fichier existant et après reconstruction intégrale vérifiée :

```text
python scripts/assets/vault_storage.py restore-descriptor VAULT MODEL SHA256 --verify-cli READER.exe
```

**`.forge-storage` contient des données fonctionnelles, ce n'est pas un cache.**
Ne pas purger ses packs, son index ou ses manifests selon leur âge.

## Bornes et preuve

Le plan du 27 octobre vise 20 675 GLB d'au moins 1 Mio, environ 832 Go, dans
`normalized`, `candidates` et `animation`. Ce volume existe déjà dans le Vault ;
il ne s'agit pas d'une campagne de copies supplémentaires. Les originaux sont
renommés temporairement. Les lots sont bornés à 16 modèles, environ 2 Gio
plus le dernier modèle : environ 8 Gio de surcroît transitoire borné, hors index
fonctionnel final, avec une réserve libre de 16 Gio.

Le pilote sur dix références privées non qualifiées runtime mesure environ
89 % de réduction et dix reconstructions exactes. Ne pas extrapoler à toute
la bibliothèque. Les mesures de hachage à chaud ne sont ni un benchmark HDD
à froid ni une qualification de rendu. Les tests couvrent corruption, budgets,
chemins, source remplacée, écritures actives, interruptions, reprise, nouvelle
publication pendant migration, restauration et exports autonomes.

Rapports : `Preuves-et-analyses/rapports/mutualisation-vault-20261027`.
Journaux de gestion : `Preuves-et-analyses/rapports/mutualisation-vault-20261027`.

## Sources Unity partagées

Le registre `F:/OpenRPG_AssetVault/metadata/unity-shared-overlay-registry.v1.json`
référence les manifests épinglés des arbres Unity partagés. Les outils compatibles
utilisent `UnitySourceResolver` pour lire les chemins logiques et vérifier les SHA.
Pour un outil externe ou un projet Unity exigeant des fichiers ordinaires,
`unity_shared_overlay.py materialize` reconstruit l'arbre décrit par un manifest
dans un nouveau répertoire directement sous `.build/asset-conversion` ; `cleanup`
retire ensuite uniquement l'export inchangé. Cette reconstruction concerne
l'extraction décrite dans le manifest, pas nécessairement un projet Unity complet.

## Dépendances partagées des lots candidats

Les lots candidats enregistrés utilisent le même registre d'overlays. Le lecteur
Python `CandidateSharedReader.from_package(vault, package)` résout un chemin
logique depuis le manifeste épinglé et vérifie le SHA avant lecture. Il peut
également vérifier un catalogue `files`, un catalogue Viking et une portion
bornée de ressource binaire. Exemple de contrôle d'un catalogue enregistré :

Pour le catalogue séparé d'aperçus LOD Viking, `viking_lod_preview_reader.open_preview`
lit une entrée en vérifiant l'empreinte du catalogue et de l'image via l'overlay
du dossier `images`. Il faut que le consommateur l'appelle explicitement ; le
lecteur ne modifie ni le catalogue ni les fichiers physiques.
Pour les catalogues de révision Viking qui rangent les vues sous
`models[].forge_previews`, `open_revision_preview` applique les mêmes contrôles
en utilisant l'overlay du dossier `previews`.

```powershell
python -X utf8 -B scripts/assets/candidate_shared_reader.py `
  --vault F:/OpenRPG_AssetVault `
  --package candidates/hivemind/rural-town-hdrp-lantern-assembly-v1
```

Pour un outil qui exige un dossier autonome, `materialize_candidate_overlay.py`
accepte `--vault`, `--package`, `--work-root`, `--destination` et `--receipt`.
Il reconstruit les dépendances à leurs chemins logiques et exporte les modèles
en vrais GLB sur le disque de travail. La même commande avec `--cleanup` et le
reçu d'export vérifie chaque fichier avant de retirer cet export temporaire.
Lorsque le catalogue mentionne un modèle historique déjà retiré, l'exporteur
le reconstruit uniquement si le registre actif contient une identité historique
et une recette de blocs correspondant au SHA du catalogue. Chaque bloc et le
GLB reconstitué sont vérifiés ; une recette absente ou incohérente est refusée.

Ces points d'entrée sont explicites : un ancien outil qui ouvre directement un
chemin dans un lot n'utilise pas automatiquement l'overlay. L'enregistrement
d'un manifeste ne prouve pas la migration de ces consommateurs et n'autorise
pas, à lui seul, le retrait de leurs fichiers physiques.

## Extraction Unity historique sur F:

Plusieurs lots concernent des préfabs, des textures, des FBX et leurs `.meta` dans l'ancien arbre
`F:/OpenRPG_ImportWork/hivemind-run` ; leurs copies conservées dans cet arbre
restent nécessaires et ne doivent pas être purgées. Les anciens chemins directs
doivent être restaurés avant de reprendre un outil ou un projet Unity qui les
utilise. La restauration vérifie les empreintes et refuse tout écrasement :

Pour restaurer tous les lots enregistrés en une commande :

```powershell
python -X utf8 -B scripts/assets/unity_work_shared_registry.py restore-all `
  --vault F:/OpenRPG_AssetVault --work-root F:/OpenRPG_ImportWork/hivemind-run
```

Le registre `metadata/unity-work-shared-paths-registry.v1.json` épingle chaque
manifeste. Avant tout retrait dans cet arbre, les outils de nettoyage doivent
appeler `unity_work_shared_registry.assert_not_retained` pour protéger les
copies encore nécessaires aux restaurations. Les anciens outils et Unity ne
consultent pas automatiquement ce registre : exécuter la restauration avant
une reprise directe. Les lignes suivantes permettent une restauration par lot.

Lorsque deux fichiers sources sont identiques mais que leurs `.meta` diffèrent,
les deux `.meta` restent sur place : leurs empreintes sont enregistrées dans
`protected_metadata`. La restauration contrôle la métadonnée du chemin d'origine
avant d'écrire le fichier ; les outils qui retirent des données doivent aussi
protéger ces métadonnées à l'aide de `assert_not_retained`.

Pour certaines variantes non identiques, le fichier de travail retiré est
reconstruit depuis l'archive Unity achetée, épinglée dans
`metadata/unity-work-archive-paths-registry.v1.json`. La commande `restore-all`
ci-dessus restaure aussi ces fichiers, en vérifiant leurs empreintes et leurs
`.meta` conservés. Elle utilise `E:/OpenRPG_Forge/.build/asset-conversion` pour
l'extraction temporaire ; `--archive-scratch` permet de choisir un autre dossier
de travail existant. Les archives référencées sont fonctionnelles et ne sont pas
des caches à supprimer. Les scripts de nettoyage doivent protéger à la fois ces
archives et les chemins et `.meta` référencés par ce registre.
Les variantes conservées sont également épinglées dans
`metadata/unity-work-retained-paths-registry.v1.json` ;
`unity_work_shared_registry.assert_not_retained` protège leurs chemins et leurs
`.meta` ainsi que les données nécessaires aux restaurations.
Pour restaurer uniquement les fichiers archivés d'un pack, sans reconstruire
tous les autres packs, utiliser par exemple :

```powershell
python -X utf8 -B scripts/assets/unity_work_archive_registry.py restore-all `
  --vault F:/OpenRPG_AssetVault --work-root F:/OpenRPG_ImportWork/hivemind-run `
  --scratch E:/OpenRPG_Forge/.build/asset-conversion --family cyberpunk-city
```

```powershell
python -X utf8 -B scripts/assets/unity_work_shared_paths.py restore-all `
  --work-root F:/OpenRPG_ImportWork/hivemind-run `
  --manifest F:/OpenRPG_AssetVault/metadata/asset-source-support-transactions/unity-work-shared-5f04682908d56b3aa42980cf058d37753d85a8dbedb2b7d73f847365be8d61dc.json `
  --manifest-sha256 5f04682908d56b3aa42980cf058d37753d85a8dbedb2b7d73f847365be8d61dc
```

Ce pilote n'est pas branché automatiquement aux anciens outils. Il ne justifie
pas le retrait d'autres fichiers ou la suppression d'un arbre Unity complet.
Pour restaurer aussi les dix textures, employer la même commande avec
`--manifest F:/OpenRPG_AssetVault/metadata/asset-source-support-transactions/unity-work-shared-5d4b75ef0526f728d710c0efe8f97cbb91a9f6468c2ba86cbc2d430fcc5dbc89.json`
et `--manifest-sha256 5d4b75ef0526f728d710c0efe8f97cbb91a9f6468c2ba86cbc2d430fcc5dbc89`.
Pour restaurer les 50 textures du troisième lot, utiliser le manifeste
`F:/OpenRPG_AssetVault/metadata/asset-source-support-transactions/unity-work-shared-dbd1771c0282881c48a5c8f86e3bd890e52d2c821c201d3d6c9322b16382a312.json`
avec `--manifest-sha256 dbd1771c0282881c48a5c8f86e3bd890e52d2c821c201d3d6c9322b16382a312`.
Pour les 50 textures du quatrième lot, employer le manifeste
`F:/OpenRPG_AssetVault/metadata/asset-source-support-transactions/unity-work-shared-13ba56470b0db9e83b969debec6d4103e267d9808f749b8ae615d61aa0c5e2a3.json`
avec `--manifest-sha256 13ba56470b0db9e83b969debec6d4103e267d9808f749b8ae615d61aa0c5e2a3`.
