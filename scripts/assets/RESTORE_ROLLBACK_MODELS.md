# Préparer les modèles d'un retour arrière

`restore_rollback_models.py` restaure les enveloppes de modèles manquantes de
la révision immédiatement précédente, à partir de l'index de stockage du Vault.
Il vérifie le registre, le journal de publication, les empreintes des métadonnées
et les identifiants consolidés. Chaque modèle restauré est reconstruit et vérifié
par les lecteurs Python et natif. Le registre actif ne change pas.

```powershell
python scripts/assets/restore_rollback_models.py --vault H:/OpenRPG/OpenRPG_AssetVault `
  --pack PACK --expected-revision REVISION_ACTIVE `
  --importer "$env:USERPROFILE/.codex/skills/openrpg-import-assets/scripts/asset_import.py" `
  --verify-cli H:/OpenRPG/.build/cargo-target/release/examples/vault_storage.exe
```

Ensuite, utiliser la commande `rollback` de l'importeur canonique. Le préparateur
ne réalise aucun retour arrière ; un changement de registre entre les commandes
provoque le refus de l'importeur. Si un fichier manque aussi dans l'index ou si
une vérification échoue, le processus s'arrête et conserve les données existantes.
La restauration ne permet pas d'effacer les packs `.forge-storage`.

Pour une révision contenant également des GLB bruts retirés avec une recette
de récupération, ajouter `--raw-recovery CHEMIN_DU_RECU` à la commande de
préparation. Les anciens octets sont reconstruits à partir du modèle conservé,
puis leur SHA-256 est contrôlé par Python et par le lecteur natif avant leur
remise en place. Le modèle conservé et son empreinte restent nécessaires.
