"""Read SHA-pinned collision GLBs referenced by an asset catalog."""
import hashlib
import json
import os
from pathlib import Path

import vault_storage as storage
from unity_shared_overlay import configured_resolver


def read_collision(vault, catalog, asset_id, expected_catalog_sha256):
    vault = Path(vault).resolve(strict=True)
    catalog = storage.confined(vault, Path(catalog))
    raw = catalog.read_bytes()
    if not storage.valid_hex(expected_catalog_sha256,64) or hashlib.sha256(raw).hexdigest()!=expected_catalog_sha256:
        raise ValueError('catalog SHA mismatch')
    assets = json.loads(raw).get('assets')
    if not isinstance(assets,list):raise ValueError('invalid catalog')
    matches=[x for x in assets if isinstance(x,dict) and x.get('id')==asset_id]
    if len(matches)!=1:raise ValueError('collision identity not unique')
    item=matches[0];rel=item.get('collision');pin=item.get('collision_sha256')
    if not isinstance(rel,str) or not rel or Path(rel).is_absolute() or not storage.valid_hex(pin,64):
        raise ValueError('invalid collision reference')
    path=Path(os.path.normpath(str(catalog.parent/rel)))
    try:
        path=storage.confined(vault,path)
    except FileNotFoundError:
        # Historical catalogs may reference an explicitly shared collision.
        # Check the existing parent before resolving the missing leaf.
        parent=storage.confined(vault,path.parent)
        resolver=configured_resolver(vault,parent)
        if resolver is None:
            raise
        with resolver.open_verified(path.name) as stream:
            data=stream.read(storage.MAX_MODEL+1)
        if len(data)>storage.MAX_MODEL:
            raise ValueError('collision exceeds logical byte budget')
    else:
        data=storage.read_bytes(vault,path)
    if not data.startswith(b'glTF') or hashlib.sha256(data).hexdigest()!=pin:raise ValueError('collision SHA or GLB mismatch')
    if catalog.read_bytes()!=raw:raise ValueError('catalog changed during read')
    return data
