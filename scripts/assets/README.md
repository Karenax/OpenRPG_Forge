# Ressources partagées du Vault

Contrat opératoire obligatoire : [stockage et clôture des assets](../../docs/ASSET_STORAGE_POLICY.md).
Il indique les chemins du poste courant, la publication et le retrait vérifié des copies.
Le [suivi des conversions](../../docs/ASSET_STORAGE_POLICY.md#suivi-des-conversions)
donne le classeur commun et les mises à jour attendues pendant le lot.
Pour conserver une copie de travail d’un modèle livré, justifier son usage encore
fonctionnel ou le retirer après comparaison et contrôle des références.
Les caches de décodage des nouveaux plans de réouverture utilisent
`verified_payload_store.py` : copie partagée pendant l'usage, retrait après
consommation. `prepare_reopen_storage.py` ne modifie que des plans non exécutés
et non scellés ; le pilote partagé l'applique aux nouveaux `run` concernés.
Il n'y a aucun quota arbitraire de fichiers ou de volume ajouté.

Voir [ADR-0058](../../docs/ADR/ADR-0058-shared-vault-storage.md). Les lecteurs
et le migrateur sont implémentés ; une bascule physique exige le reçu de
déploiement compatible. Le Vault de référence est `H:/OpenRPG/OpenRPG_AssetVault`.
Depuis le 16 décembre 2026, les travaux de conversion sont en pause et conservés
sous `G:/OpenRPG_Forge/Conversion-en-pause-20261216`. Suivre le
[guide de reprise](../../docs/ASSET_STORAGE_POLICY.md#pause-des-conversions-depuis-le-16-décembre-2026)
pour restaurer les lots utiles dans leurs chemins de travail sur H:.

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

Les recettes datées plus bas utilisent les chemins des campagnes d’origine.
Les manifestes de transaction conservent leurs racines et leurs empreintes.

## Publication des nouveaux lots

Préparer et vérifier avec l'importeur canonique, puis appliquer avec le pilote
du projet, qui conserve tous ses contrôles :

```text
python scripts/assets/publish_assets.py --vault H:/OpenRPG/OpenRPG_AssetVault --stage STAGE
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
Les lecteurs de catalogue traitent le même `metadata/asset-import.lock` comme
une publication en cours : ils refusent une lecture étrangère et revalident les
deux registres avant de retourner un état. Le verrou n'est donc pas seulement
une exclusion d'écrivains ; il ferme aussi la fenêtre du swap source/modèle
lorsque le pilote conserve ce verrou pendant les deux changements de pointeur.
Le pilote Walkway historique `single_card_lod_transaction.py` le libère encore
entre `switch_pointer` et `build_stage/commit` : cette séquence multi-étapes
reste refusée comme transaction atomique tant qu'elle n'a pas reçu un marqueur
de publication durable compris par tous les lecteurs.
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

La révision d’un modèle sous un owner consolidé suit une route dédiée. Le
publisher refuse un stage v2 sans son plan d’entrée exact et refuse aussi un
marqueur de migration owner dans un stage générique. Exemple de forme, après
revue et coordination de la publication :

```text
python scripts/assets/publish_assets.py --vault H:/OpenRPG/OpenRPG_AssetVault --stage H:/OpenRPG/.build/asset-conversion/STAGE_V2 --migration-plan H:/OpenRPG/.build/tmp/owner-migration-input.v2.json
python scripts/assets/publish_assets.py --vault H:/OpenRPG/OpenRPG_AssetVault --stage H:/OpenRPG/.build/asset-conversion/STAGE_V2 --migration-plan H:/OpenRPG/.build/tmp/owner-migration-input.v2.json --recover-token TRANSACTION_TOKEN --recovery-mode resume
```

Cette voie revalide le reçu, le plan, les pins du registre et l’identité owner
sous les verrous importeur et storage, puis délègue le changement de snapshot à
l’importeur canonique. La garde de hash owner est aussi dans `asset_import.apply` :
un appel direct ou un stage générique ne reçoit pas l’exception sans le sceau v2
complet. Le nonce/PID du lease est stocké dans un JSON séparé du fichier mutex OS
pour que l’importeur puisse relire la preuve pendant le verrou Windows.
Une réentrée avec le seul token déjà présent dans le verrou reste refusée par
`asset_import.locked`, y compris pour un autre processus appelant les commandes
génériques `apply` ou `rollback`. La réentrée n’est acceptée que si l’appel
canonique prouve le lease v2 vivant, le stage et le plan scellés correspondants.
Le processus propriétaire peut imbriquer un contexte de verrou non writer avec
son PID et son token. Cela ne donne pas une exception aux commandes génériques.
`source_support_import.shared_import_lock` refuse aussi un writer d’un processus
enfant qui ne présente que le token. `release_transaction_lock` et le cleanup du
publisher migrateur comparent PID et token avant de retirer un verrou.
Le journal de transaction épingle le pointeur de base complet et la liste
intégrale des modèles ; le progrès mutable est séparé de ces pins. La reprise
valide le `prepared` canonique unique : avant le swap elle applique son pointeur
exact, après le swap elle finalise ce même event en `committed`. Elle ne crée pas
de second événement pour une migration interrompue. Le journal de transaction
permet reprise ou rollback.
Le résultat note l’index sémantique comme `pending_full_active_catalog_refresh`
et ne qualifie ni l’index, ni Studio/runtime. Ne pas l’exécuter sur le Vault de
référence tant que la revue indépendante et le chemin de reconstruction/vérification
de l’index actif entier ne sont pas opérationnels.

Une revue GLB hors ligne peut être épinglée au plan sans changer le plan de base :
`offline_glb_review.receipt` porte son chemin et son SHA-256, et
`offline_glb_review.reviewed_input_plan` épingle le plan original. Le préparateur
revalide le reçu, le stage examiné, les GLB par LOD, les source frames et les PNG
de rendu Blender. Il remplace dans les descriptions toute affirmation de vue
Forge par la vue hors ligne effectivement reçue et copie la source, le SHA et la
portée dans les notes d’opération. Cette preuve ne qualifie ni la visibilité
Studio, ni les ancres/placement, la physique, le runtime ou l’import complet ;
leurs flags restent faux.

Les 40 tests synthétiques du pilote et du préparateur couvrent également les deux
crashs de l’importeur canonique, la contention entre processus, les IDs owner du
journal altérés, le refus d’un appel direct non scellé, la tentative multiprocess
de réentrée générique `apply`/`rollback` et la tentative de libération du verrou
avec le token identique mais sans PID propriétaire ou lease scellé. `test_reader_publication_guard.py`
vérifie aussi la réentrée de contexte same-PID et le refus d’un writer source-support
enfant avec token identique. La suite préparateur couvre aussi la revue Blender
épinglée, les descriptions hors ligne, l’absence de promotion de qualification et
le refus d’un reçu ou d’un modèle désaccordé. Ces suites n’écrivent que dans des
Vault synthétiques.

Les modèles trop petits et les lots gagnant moins de 1 % ou 1 Mio restent
bruts. Le calcul inclut enveloppes, packs, index et manifests de secours.

## Attestations de textures dérivées

`publish_derived_texture_attestations.py` ajoute une seule attestation de
textures dérivées à une fiche déjà publiée, sans republier le pack :

```text
python scripts/assets/publish_derived_texture_attestations.py --vault H:/OpenRPG/OpenRPG_AssetVault --plan PLAN.v1.json
python scripts/assets/test_publish_derived_texture_attestations.py
```

Le plan épingle le Vault, le pack, l'identifiant exact de la fiche, la révision
et les deux fichiers actifs, les octets du sidecar et les pins du contrat
(révision, schémas et SHA-256 des modules du checkout utilisés pour la compilation). Il suit
le schéma versionné
`openrpg.vault.derived-texture-attestation-publication-plan.v1`, refuse toute clé
inconnue et se prépare hors Vault ; il n'est jamais déduit du GLB. Avant
toute écriture, le pilote revalide ces pins, la liaison pack/fiche/GUID/modèle,
la déclaration de liaisons, les géométries, mips, samplers, cartes de canaux,
chemins `originals/` confinés et les identités recalculées. Ce miroir Python
refuse un sidecar que le lecteur Rust n'admettrait pas ; il reste un second
témoin, pas un verdict produit.

Sous le verrou `metadata/asset-import.lock`, le pilote installe un nouveau
répertoire de révision immuable (profils, détails et sidecar), écrit un journal
`prepared`, change le seul pointeur du pack, puis marque le journal `committed`.
Les deux pins de `files` restent `profiles.v1.json` et `details.v1.json`.
La révision de cette route est un domaine distinct et déterministe
(`openrpg.vault.derived-texture-attestation-revision.v1`) : le chemin du sidecar
contient la révision, donc réutiliser le hash canonique des détails serait
autoréférent. Le registre épingle les octets exacts des détails, puis le
pointeur, puis le sidecar.

Un rejeu sur l'état déjà publié retourne `unchanged` sans écriture. Un crash
après l'installation du répertoire mais avant le swap réutilise les octets
identiques. Après un swap suivi d'un crash, préparer un nouveau plan contre
l'état publié : le rejeu retourne `unchanged`.

Limites : opération de métadonnées seulement (`scope=metadata_only`,
`qualification=not_qualified`, `semantic_index=not_updated`). Elle ne publie
aucun modèle, ne qualifie ni HDRP, GPU, Studio ou runtime, et ne remplace pas
`verify_trusted_identity`. Une réimportation générique reconstruit les détails
sans ce pointeur ; rejouer la route après une telle publication. Ne pas
l'exécuter sur le Vault de référence sans plan revu.

## Promotion d'une identité source identique au modèle

Quand une fiche source-support porte exactement l'identifiant de son modèle
converti, elle ne peut pas devenir un alias `consolidated_sources` : le snapshot
Studio refuse un alias qui réutilise une identité active. Le plan canonique
embarque la fiche source complète dans `source_support_provenance` du modèle et
retire la fiche source. `promote_source_duplicates.py` applique cette transition
sous le verrou de l'importeur avec un journal récupérable :

```text
python -B scripts/assets/promote_source_duplicates.py --vault H:/OpenRPG/OpenRPG_AssetVault `
  --pack hivemind.medieval-kingdom run --ids IDS.json `
  --stage H:/OpenRPG/OpenRPG_AssetVault/metadata/asset-import-staging/LOT `
  --journal H:/OpenRPG/OpenRPG_AssetVault/metadata/asset-promotions/LOT.json
```

`plan` valide sans écrire ; `run` publie via `publish_assets.py` ; `finalize`
et `recover` reprennent un journal interrompu. Le stage reste dans le Vault,
exigence de confinement de l'importeur, et ne contient que `plan.json`,
`details.v1.json` et `profiles.v1.json`. Le journal fige les pointeurs source
précédent et réduit : `recover` ne restaure l'ancien pointeur que si la révision
modèle n'a pas été appliquée, sinon il finalise. Aucun modèle, aperçu, paquet,
licence ou source achetée n'est modifié. Le stage est retiré après contrôle ;
le journal, sa transaction et la nouvelle révision source restent dans le Vault.
Tests : `test_promote_source_duplicates.py`.

## Migration et reprise

Le plan réutilise l'inventaire SQLite central et fige chemins, tailles et
dates, sans reparcourir tout le Vault. Sources conservées et licences sont exclues.
Un seul écrivain est admis ; les jonctions sont refusées. Sous Windows,
les fichiers déjà ouverts en écriture sont exclus et les sources préparées
sont protégées pendant la transaction.

Les packs sont publiés et relus intégralement par Python et Rust avant
retrait des originaux. `ReplaceFileW` conserve une sauvegarde transactionnelle
jusqu'à son contrôle SHA-256. Le journal de gestion est un JSONL central ;
les reçus de migration ne persistent que pour les transactions inachevées.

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

Le registre `H:/OpenRPG/OpenRPG_AssetVault/metadata/unity-shared-overlay-registry.v1.json`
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
bornée de ressource binaire. Le registre d'overlays utilisé par ce contrôle
doit pointer vers des dossiers présents dans le Vault.

Pour le catalogue séparé d'aperçus LOD Viking, `viking_lod_preview_reader.open_preview`
lit une entrée en vérifiant l'empreinte du catalogue et de l'image via l'overlay
du dossier `images`. Il faut que le consommateur l'appelle explicitement ; le
lecteur ne modifie ni le catalogue ni les fichiers physiques.
Pour les catalogues de révision Viking qui rangent les vues sous
`models[].forge_previews`, `open_revision_preview` applique les mêmes contrôles
en utilisant l'overlay du dossier `previews`.

```powershell
python -X utf8 -B scripts/assets/candidate_shared_reader.py `
  --vault H:/OpenRPG/OpenRPG_AssetVault `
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

## Reprise des extractions Unity historiques

À la reprise, restaurer l’arbre Unity de travail sous
`H:/OpenRPG/OpenRPG_ImportWork/hivemind-run` à partir du dépôt de conversion
en pause sur G:. Les anciens manifestes de
partage, de restauration depuis les archives et de protection des copies
n’ont pas été retrouvés lors de la reprise du 4 décembre. Leurs pointeurs
inactifs ont été retirés. Les archives Unity conservées restent disponibles
indépendamment des anciens manifestes.

Les overlays disponibles sont inscrits dans
`metadata/unity-shared-overlay-registry.v1.json`. La commande
`unity_shared_overlay.py materialize` reconstruit un dossier de travail à
partir d’un manifeste vérifié. Chaque fichier est relu et contrôlé par
empreinte, y compris les fichiers `.meta` qui figurent dans le manifeste.

Les outils de retrait de sources Unity vérifient encore les protections
historiques avant toute suppression. À défaut de manifestes de protection,
les dossiers concernés restent en place.
