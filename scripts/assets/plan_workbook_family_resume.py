"""Read-only workbook triage. No conversion, Vault access or source restoration.

Workbook pointers and historical hashes are not qualification receipts. Route
selection requires a separately pinned plan accepted by a route verifier.
"""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import re
import xml.etree.ElementTree as ET
import zipfile

NS = '{http://schemas.openxmlformats.org/spreadsheetml/2006/main}'
CONFIRMED = {'Modèle présent au Vault', 'Conversion confirmée (alias)', 'Converti, GLB historique'}
OPEN = {'Source seule à convertir', 'Source seule au Vault', 'Variante à convertir',
        'Équivalence ou dérivé à vérifier', 'Modèle Vault à vérifier', 'Candidat privé'}


def read_plan(path, expected_sha256, witness_pack=None, limit=5, on_open=None):
    if not re.fullmatch(r'[0-9a-f]{64}', expected_sha256) or not 0 <= limit <= 20:
        raise ValueError('invalid hash or witness limit')
    with Path(path).open('rb') as stream:
        if hashlib.file_digest(stream, 'sha256').hexdigest() != expected_sha256:
            raise ValueError('workbook SHA-256 differs')
    groups, witnesses, states = defaultdict(Counter), [], Counter()
    group_prefabs = defaultdict(set)
    witness_states = set()
    seen = set()
    with zipfile.ZipFile(path) as book:
        # This pinned workbook has Tâches Unity in sheet5. Reject a layout change.
        workbook = ET.fromstring(book.read('xl/workbook.xml'))
        sheets = workbook.findall(f'{NS}sheets/{NS}sheet')
        if len(sheets) < 5 or sheets[4].get('name') != 'Tâches Unity' or sheets[4].get('sheetId') != '5':
            raise ValueError('unsupported workbook layout')
        strings = []
        if 'xl/sharedStrings.xml' in book.namelist():
            strings = [''.join(t.text or '' for t in s.iter(NS + 't'))
                       for s in ET.fromstring(book.read('xl/sharedStrings.xml'))]
        with book.open('xl/worksheets/sheet5.xml') as sheet:
            for _, row in ET.iterparse(sheet, events=('end',)):
                if row.tag != NS + 'row':
                    continue
                cells = {}
                for cell in row.findall(NS + 'c'):
                    col = re.sub(r'[0-9]+$', '', cell.get('r', ''))
                    value = cell.find(NS + 'v')
                    text = value.text if value is not None else ''.join(cell.itertext())
                    if cell.get('t') == 's' and text:
                        text = strings[int(text)]
                    cells[col] = text or ''
                if int(row.get('r', '0')) >= 7 and cells.get('I'):
                    task, pack, state = cells['I'], cells.get('C', ''), cells.get('E', '')
                    if task in seen or not pack or state not in CONFIRMED | OPEN:
                        raise ValueError('duplicate task or unknown state')
                    seen.add(task)
                    states[state] += 1
                    if state in OPEN:
                        if on_open is not None:
                            on_open(cells)
                        group = groups[(pack, state)]
                        group['tasks'] += 1
                        if cells.get('G'):
                            group_prefabs[(pack, state)].add(cells['G'])
                        group['inventory_pointer'] += bool(cells.get('N'))
                        group['vault_pointer'] += bool(cells.get('J') and cells.get('K'))
                        group['historical_hash'] += bool(re.fullmatch(r'[0-9a-fA-F]{64}', cells.get('Q', '')))
                        if pack == witness_pack and state not in witness_states and len(witnesses) < limit:
                            witness_states.add(state)
                            witnesses.append({'task': task, 'pack': pack, 'prefab_guid': cells.get('G'),
                                'lod': cells.get('F'), 'source_state': state, 'inventory': cells.get('N') or None,
                                'vault_pack': cells.get('K') or None, 'vault_id': cells.get('J') or None,
                                'historical_hash': cells.get('Q') or None, 'geometry': 'unknown',
                                'physics': 'unknown', 'route': None, 'decision': 'blocked',
                                'reason': 'pinned route plan and qualifying receipt unavailable in workbook'})
                row.clear()
    with Path(path).open('rb') as stream:
        if hashlib.file_digest(stream, 'sha256').hexdigest() != expected_sha256:
            raise ValueError('workbook changed during reading')
    return {'schema': 'openrpg.workbook-family-triage.v1', 'read_only': True,
            'workbook_sha256': expected_sha256, 'tasks': len(seen), 'states': dict(sorted(states.items())),
            'open_tasks': sum(states[s] for s in OPEN), 'qualified_skips': 0,
            'groups': [{'pack': pack, 'state': state, **dict(counts),
                        'prefabs_in_group': len(group_prefabs[(pack, state)]), 'route': 'unverified',
                        'geometry': 'unknown', 'physics': 'unknown', 'decision': 'blocked'}
                       for (pack, state), counts in sorted(groups.items())], 'witnesses': witnesses}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--workbook', required=True, type=Path)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--witness-pack')
    parser.add_argument('--limit', type=int, default=5)
    args = parser.parse_args()
    print(json.dumps(read_plan(args.workbook, args.sha256, args.witness_pack, args.limit),
                     ensure_ascii=False, sort_keys=True))
