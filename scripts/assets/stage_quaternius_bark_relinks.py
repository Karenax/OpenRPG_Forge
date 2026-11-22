"""Stage bark image URI consolidation; never modify the Vault."""
import argparse
import hashlib
import json
import zipfile
from pathlib import Path

ROOT = Path('normalized/quaternius/stylized-nature-megakit-standard-1.0')
ARCHIVE = Path('originals/quaternius/stylized-nature-megakit-standard-1.0/Stylized_Nature_MegaKitStandard.zip')
ARCHIVE_SHA = '298f6732b872e4cf7b30e6e7abf9641c7f6dc6b326df37ac089533ed7e3d58c9'
TEXTURE_SHA = '692da2f58909263f074cb17b36defd09f56bf89ab7efda567a9a3e59261747b3'
OLD = 'Bark_TwistedTree_Normal.png'
KEEP = 'Bark_DeadTree_Normal.png'


def sha(data):
    return hashlib.sha256(data).hexdigest()


def prepare(vault, stage):
    vault = vault.resolve(strict=True)
    work = Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    if stage.resolve(strict=False).parent != work or stage.exists():
        raise ValueError('stage must be a new direct work-root child')
    directory = vault / ROOT / 'glTF'
    archive = vault / ARCHIVE
    with archive.open('rb') as stream:
        if hashlib.file_digest(stream, 'sha256').hexdigest() != ARCHIVE_SHA:
            raise ValueError('source archive changed')
    for name in (OLD, KEEP):
        if sha((directory / name).read_bytes()) != TEXTURE_SHA:
            raise ValueError('texture changed')
    records = []
    with zipfile.ZipFile(archive) as source:
        for gltf in sorted(directory.glob('*.gltf')):
            raw = gltf.read_bytes()
            doc = json.loads(raw.decode('utf-8-sig'))
            images = doc.get('images', [])
            hits = [i for i, image in enumerate(images) if image.get('uri') == OLD]
            if not hits:
                continue
            if source.read('glTF/' + gltf.name) != raw:
                raise ValueError('glTF differs from source archive: ' + gltf.name)
            for i in hits:
                images[i]['uri'] = KEEP
            new = (json.dumps(doc, ensure_ascii=False, indent=2) + '\n').encode('utf8')
            records.append((gltf, raw, new, hits))
    if len(records) != 5 or sum(len(r[3]) for r in records) != 5:
        raise ValueError('unexpected reference count')
    stage.mkdir()
    result = []
    for path, raw, new, hits in records:
        if path.read_bytes() != raw:
            raise ValueError('glTF changed while staging')
        target = stage / path.name
        target.write_bytes(new)
        result.append({'path': str(path), 'stage': str(target), 'old_sha256': sha(raw),
                       'new_sha256': sha(new), 'image_indices': hits})
    plan = {'state': 'prepared_only', 'archive_sha256': ARCHIVE_SHA,
            'texture_sha256': TEXTURE_SHA, 'old': str(directory / OLD),
            'retained': str(directory / KEEP), 'documents': result,
            'limitations': 'No publication or removal; FBX, OBJ, overlays and consumers require qualification.'}
    (stage / 'plan.json').write_text(json.dumps(plan, ensure_ascii=False, indent=2) + '\n', encoding='utf8')
    return plan


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', required=True, type=Path)
    parser.add_argument('--stage', required=True, type=Path)
    args = parser.parse_args()
    result = prepare(args.vault, args.stage)
    print(json.dumps({'state': result['state'], 'documents': len(result['documents'])}))
