"""Restore an exact retired GLB from a verified retained GLB and prefix recipe."""
import json
import os
import pathlib
import subprocess
import uuid

import vault_storage as storage
import variant_legacy_recipe as recipes


def restore(vault, row, verify_cli):
    vault = pathlib.Path(vault).resolve(strict=True)
    old = pathlib.Path(row['old'])
    retained = pathlib.Path(row['retained'])
    for path in (old, retained):
        if not path.is_absolute() or '..' in path.parts or not path.is_relative_to(vault):
            raise ValueError('model path outside Vault')
    storage.confined(vault, old.parent)
    retained = storage.confined(vault, retained)
    if old.exists():
        raise ValueError('existing model preserved')
    current = storage.read_bytes(vault, retained, recipes.MAX_CONSOLIDATION_MODEL_BYTES)
    rec = row['recipe']
    recipes.verify_recipe(current, rec, row['retained_sha256'], row['old_sha256'])
    _, tail = recipes.split_glb(current)
    data = bytes.fromhex(rec['prefix_hex']) + tail
    if storage.sha(data) != row['old_sha256']:
        raise ValueError('reconstructed SHA differs')
    temp = old.with_name(old.name + '.recovery-' + uuid.uuid4().hex)
    with temp.open('xb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())
    if storage.sha(temp.read_bytes()) != row['old_sha256']:
        raise ValueError('temporary model differs')
    run = subprocess.run([str(verify_cli), 'verify', str(vault), str(temp),
                          str(recipes.MAX_CONSOLIDATION_MODEL_BYTES)],
                         capture_output=True, text=True, check=True)
    if json.loads(run.stdout)['sha256'] != row['old_sha256']:
        raise ValueError('native reader SHA differs')
    if old.exists():
        raise ValueError('concurrent model preserved')
    os.rename(temp, old)
    return {'state': 'restored', 'path': str(old), 'sha256': row['old_sha256']}
