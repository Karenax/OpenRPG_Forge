"""Run bounded sequential deduplication batches for historical Unity textures."""
import argparse
import json
import os
from pathlib import Path

import retire_unity_work_texture_batch as retire
import stage_unity_work_texture_batch as prepare

WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')


def run(prefix, batches, limit, extension='.png', exclusions=None):
    if not prefix or not all(c.isascii() and (c.isalnum() or c == '-') for c in prefix):
        raise ValueError('invalid batch prefix')
    if not 1 <= batches <= 20 or not 1 <= limit <= 200 or extension not in ('.png', '.fbx', '.exr', '.tga', '.hdr', '.prefab', '.mat', '.asset', '.terrainlayer', '.shadersubgraph', '.shadergraph', '.controller', '.anim', '.cs', '.lighting', '.vfx'):
        raise ValueError('invalid batch count or size')
    work = WORK.resolve(strict=True)
    summary = work / (prefix + '-summary.jsonl')
    if summary.exists():
        raise ValueError('summary already exists; inspect prior run')
    results = []
    with summary.open('x', encoding='utf8') as log:
        for index in range(1, batches + 1):
            stem = f'{prefix}-{index:03d}'
            manifest, journal = work / (stem + '.json'), work / (stem + '-retirement.jsonl')
            prepared = prepare.stage(manifest, limit, extension, exclusions)
            if prepared['state'] == 'no_candidates':
                print(json.dumps({'state': 'no_candidates', 'batch': index, **prepared}), flush=True)
                break
            result = retire.run(manifest, prepared['sha256'], journal, True)
            result['batch'] = index
            log.write(json.dumps(result, ensure_ascii=False) + '\n')
            log.flush()
            os.fsync(log.fileno())
            results.append(result)
            print(json.dumps(result, ensure_ascii=False), flush=True)
    return {'state': 'completed_bounded_run', 'batches': len(results),
            'assets': sum(row['assets'] for row in results),
            'logical_bytes': sum(row['logical_bytes'] for row in results),
            'free_delta_observed_sum': sum(row['free_delta_observed'] for row in results),
            'summary': str(summary)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--prefix', required=True)
    parser.add_argument('--batches', type=int, default=4)
    parser.add_argument('--limit', type=int, default=100)
    parser.add_argument('--extension', choices=('.png', '.fbx', '.exr', '.tga', '.hdr', '.prefab', '.mat', '.asset', '.terrainlayer', '.shadersubgraph', '.shadergraph', '.controller', '.anim', '.cs', '.lighting', '.vfx'), default='.png')
    parser.add_argument('--exclusions', type=Path)
    args = parser.parse_args()
    print(json.dumps(run(args.prefix, args.batches, args.limit, args.extension, args.exclusions)), flush=True)
