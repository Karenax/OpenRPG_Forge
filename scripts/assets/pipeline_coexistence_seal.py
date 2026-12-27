"""Private coexistence seal preparation; never commits a Vault publication.

The canonical importer deliberately refuses pipeline_lod_binding apply.  This
module only prepares and verifies a transaction proof under both writer locks;
it is not an authorization to bypass that refusal.  Prototype scope is tmp only.
"""
from __future__ import annotations

import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import threading
import uuid

import consolidated_owner_model_migration_publisher as lock_primitives
import vault_storage as storage

SCHEMA = 'openrpg.pipeline-coexistence-seal.v1'
LEASE_SCHEMA = 'openrpg.pipeline-coexistence-lease.v1'
TX_ROOT = Path('metadata/pipeline-coexistence-transactions')
IMPORT_LOCK = Path('metadata/asset-import.lock')
WRITER_LOCK = Path('.forge-storage/WRITER.lock')
MAX_METADATA_BYTES = 32 * 1024 * 1024  # canonical importer JSON limit
_active = set()
_live = {}
_guard = threading.Lock()


def _read_single_link_file(path, limit=1024 * 1024):
    with Path(path).open('rb') as stream:
        opened = os.fstat(stream.fileno())
        if not stat.S_ISREG(opened.st_mode) or opened.st_nlink != 1 or opened.st_size > limit:
            raise ValueError('coexistence metadata must be a bounded single-link regular file')
        data = stream.read(limit + 1)
        if len(data) > limit or len(data) != opened.st_size:
            raise ValueError('coexistence metadata changed or exceeds budget')
        return data

def _hash(path):
    return hashlib.sha256(_read_single_link_file(path, limit=MAX_METADATA_BYTES)).hexdigest()


def _prototype_vault(vault):
    allowed = Path(r'H:\OpenRPG\.build\tmp').resolve(strict=True)
    supplied = Path(vault).absolute()
    if supplied == allowed or not supplied.is_relative_to(allowed):
        raise ValueError('prototype Vault must be inside OpenRPG temporary directory')
    storage.confined(allowed, supplied)
    return supplied.resolve(strict=True)


def _stage(vault, stage):
    supplied = Path(stage).absolute()
    if not supplied.is_relative_to(vault):
        raise ValueError('stage must be inside the Vault')
    storage.confined(vault, supplied)
    return supplied.resolve(strict=True)


def _token(token):
    if not isinstance(token, str) or not re.fullmatch(r'pc-[0-9a-f]{32}', token):
        raise ValueError('invalid coexistence transaction ID')
    return token


def _write_new(path, data):
    with path.open('xb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def _atomic_json(path, value):
    lock_primitives._atomic_json(path, value)


@contextlib.contextmanager
def held_locks(vault, transaction):
    """Hold a coexistence-only mutex and both Vault locks, without reentry."""
    vault = _prototype_vault(vault)
    token = _token(transaction)
    metadata = vault / 'metadata'
    storage.confined(vault, metadata)
    txdir = vault / TX_ROOT
    txdir.mkdir(exist_ok=True)
    storage.confined(vault, txdir)
    storage.confined(vault, vault)
    (vault / '.forge-storage').mkdir(exist_ok=True)
    storage.confined(vault, vault / '.forge-storage')
    lease_path = txdir / (token + '.lease.lock')
    lease_record = txdir / (token + '.lease.json')
    writer = vault / WRITER_LOCK
    importer = vault / IMPORT_LOCK
    with _guard:
        if token in _active:
            raise ValueError('coexistence lease already held in process')
        _active.add(token)
    handle = None
    created = []
    mutex_locked = False
    nonce = uuid.uuid4().hex
    try:
        if lease_path.exists() or lease_path.is_symlink():
            storage.confined(vault, lease_path)
        fresh_lease = False
        try:
            handle = lease_path.open('x+b')
            fresh_lease = True
        except FileExistsError:
            handle = lease_path.open('r+b')
        storage.confined(vault, lease_path)
        opened = os.fstat(handle.fileno())
        if not stat.S_ISREG(opened.st_mode) or opened.st_nlink != 1:
            raise ValueError('coexistence lease must be a single-link regular file')
        if not fresh_lease and opened.st_size <= 4096:
            raise ValueError('existing coexistence lease mutex is truncated')
        if not lock_primitives._lock_file(handle):
            raise ValueError('coexistence lease held by another process')
        mutex_locked = True
        journal_path = txdir / (token + '.json')
        if journal_path.exists() or journal_path.is_symlink():
            raise ValueError('coexistence journal already exists')
        if lease_record.exists() or lease_record.is_symlink():
            storage.confined(vault, lease_record)
            previous = storage.decode_json(_read_single_link_file(lease_record))
            if previous.get('schema') != LEASE_SCHEMA or previous.get('transaction') != token:
                raise ValueError('invalid coexistence lease record')
        for path, content in ((writer, json.dumps({'owner': token, 'pid': os.getpid(), 'purpose': 'pipeline-coexistence'}).encode()),
                              (importer, f'{os.getpid()}\n{token}'.encode('ascii'))):
            # Parent directories were confined before any write.
            storage.confined(vault, path.parent)
            _write_new(path, content)
            created.append(path)
        # A foreign writer/import lock must not rewrite a prior lease record.
        # The lease mutex and both exclusive Vault locks are held at this point.
        _atomic_json(lease_record, {'schema': LEASE_SCHEMA, 'transaction': token,
                                   'owner_pid': os.getpid(),
                                   'owner_nonce_sha256': hashlib.sha256(nonce.encode('ascii')).hexdigest()})
        lease = {'transaction': token, 'nonce': nonce, 'pid': os.getpid(),
                 'thread': threading.get_ident(), 'vault': str(vault), 'handle': handle,
                 'lease_record': lease_record, 'lease_path': lease_path}
        with _guard:
            _live[token] = lease
        yield lease
    finally:
        release_error = None
        try:
            for path in reversed(created):
                record = (lock_primitives._read_import_lock(path) if path == importer
                          else lock_primitives._read_writer_lock(path))
                if record is None or record.get('pid') != os.getpid() or record.get('token') != token:
                    release_error = ValueError('coexistence lock ownership changed; refusing release')
                    break
                path.unlink()
        finally:
            if handle is not None:
                try:
                    if mutex_locked:
                        lock_primitives._unlock_file(handle)
                finally:
                    handle.close()
            with _guard:
                _live.pop(token, None)
                _active.discard(token)
        if release_error is not None:
            raise release_error


def inspect_stage(importer, vault, stage):
    """Read and validate canonical stage and preserve its exact byte pins."""
    root = _prototype_vault(vault)
    stage_path = _stage(root, stage)
    for filename in ('plan.json', 'details.v1.json', 'profiles.v1.json'):
        storage.confined(root, stage_path / filename)
    # A coexistence seal never grants the separate owner-migration exception.
    # Refuse the marker before check_stage, where its presence changes how the
    # canonical importer interprets measured catalogue entries.
    preliminary_plan = importer.read(stage_path / 'plan.json')
    preliminary_merge = preliminary_plan.get('merge')
    if isinstance(preliminary_merge, dict) and 'consolidated_owner_migration' in preliminary_merge:
        raise ValueError('owner migration marker is forbidden in a coexistence seal')
    checked_stage, plan = importer.check_stage(root, stage_path)
    merge = plan.get('merge')
    if isinstance(merge, dict) and 'consolidated_owner_migration' in merge:
        raise ValueError('owner migration marker is forbidden in a coexistence seal')
    if Path(checked_stage).resolve(strict=True) != stage_path:
        raise ValueError('canonical stage identity changed')
    details_path = stage_path / 'details.v1.json'
    details_bytes = _read_single_link_file(details_path, limit=MAX_METADATA_BYTES)
    details_hash = hashlib.sha256(details_bytes).hexdigest()
    if details_hash != plan['files']['details.v1.json']:
        raise ValueError('stage details changed after canonical validation')
    details = storage.decode_json(details_bytes)
    bound = [row['id'] for row in details['assets'] if 'pipeline_lod_binding' in row]
    if len(bound) != 1 or plan.get('merge', {}).get('measured_asset_ids') != bound:
        raise ValueError('prototype requires exactly one newly measured pipeline variant')
    registry = importer.registry(root)
    # Reuse the canonical apply guard without granting any owner revision.
    # prepare_seal calls inspect_stage again while holding both writer locks.
    importer.check_consolidated_identities(root, stage_path, plan, registry)
    for entry in registry['packs'].values():
        active_path = importer.read_under(root, root / entry['path'] / 'details.v1.json')
        if importer.digest(active_path) != entry['files']['details.v1.json']:
            raise ValueError('active metadata pin changed')
        active = importer.read(active_path, max_bytes=256 * 1024 * 1024)
        if any(row.get('id') == bound[0] for row in active.get('assets', [])):
            raise ValueError('pipeline variant identity is already active')
    registry_path = root / 'metadata/asset-import-registry.v1.json'
    storage.confined(root, registry_path)
    current = _hash(registry_path)
    if current != plan['expected_registry_sha256']:
        raise ValueError('registry changed since stage preparation')
    profiles_hash = _hash(stage_path / 'profiles.v1.json')
    if profiles_hash != plan['files']['profiles.v1.json']:
        raise ValueError('stage profiles changed after canonical validation')
    return {'vault': str(root), 'stage': str(stage_path), 'pack_id': plan['pack_id'],
            'variant_id': bound[0], 'base_registry_sha256': current,
            'revision': plan['revision'], 'plan_sha256': _hash(stage_path / 'plan.json'),
            'details_sha256': details_hash,
            'profiles_sha256': profiles_hash}


def prepare_seal(importer, vault, stage, transaction=None, *, checkpoint=None):
    """Prepare private evidence only; never apply or publish a registry change."""
    token = _token(transaction or ('pc-' + uuid.uuid4().hex))
    before = inspect_stage(importer, vault, stage)
    root = _prototype_vault(vault)
    journal = root / TX_ROOT / (token + '.json')
    with held_locks(root, token) as lease:
        after = inspect_stage(importer, root, stage)
        if before != after:
            raise ValueError('stage or registry changed across lock acquisition')
        if journal.exists() or journal.is_symlink():
            raise ValueError('coexistence journal already exists')
        proof = {'schema': SCHEMA, 'transaction': token, 'state': 'prepared_only',
                 'pid': lease['pid'], 'stage_pins': after,
                 'lease_record_sha256': hashlib.sha256(_read_single_link_file(lease['lease_record'])).hexdigest(),
                 'commit_authorized': False}
        _write_new(journal, (json.dumps(proof, ensure_ascii=False, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8'))
        journal_hash = hashlib.sha256(_read_single_link_file(journal)).hexdigest()
        if checkpoint:
            checkpoint('prepared_only', journal)
        if hashlib.sha256(_read_single_link_file(journal)).hexdigest() != journal_hash:
            raise ValueError('coexistence journal changed during preparation')
        if inspect_stage(importer, root, stage) != after:
            raise ValueError('stage or registry changed during preparation')
        return {'status': 'prepared_only', 'transaction': token,
                'journal': str(journal), 'journal_sha256': journal_hash}









def abort_interrupted_prepare(vault, transaction, *, checkpoint=None):
    """Abort only a dead-process prepared seal; does not roll back a commit.

    This prototype preserves ambiguous states for review and never opens the
    canonical importer guard. It is not crash recovery for a committed revision.
    """
    root = _prototype_vault(vault)
    token = _token(transaction)
    txdir = root / TX_ROOT
    journal_path = txdir / (token + '.json')
    lease_path = txdir / (token + '.lease.lock')
    lease_record = txdir / (token + '.lease.json')
    for path in (journal_path, lease_path, lease_record):
        try:
            storage.confined(root, path)
        except FileNotFoundError as error:
            # A crash can happen before either durable record is written. Do
            # not infer ownership of surviving locks from their names alone.
            raise ValueError('coexistence recovery evidence missing; preserve locks for review') from error
    if not lease_path.is_file() or lease_path.stat().st_size <= 4096:
        raise ValueError('coexistence lease mutex is absent or truncated')
    with _guard:
        if token in _active:
            raise ValueError('coexistence lease already held in process')
        _active.add(token)
    handle = None
    acquired = False
    try:
        handle = lease_path.open('r+b')
        opened = os.fstat(handle.fileno())
        if not stat.S_ISREG(opened.st_mode) or opened.st_nlink != 1 or opened.st_size <= 4096:
            raise ValueError('coexistence lease must be a single-link regular file')
        if not lock_primitives._lock_file(handle):
            raise ValueError('coexistence lease held by another process')
        acquired = True
        journal = storage.decode_json(_read_single_link_file(journal_path))
        if (journal.get('schema') != SCHEMA or journal.get('transaction') != token
                or journal.get('state') not in ('prepared_only', 'abort_started')
                or journal.get('commit_authorized') is not False):
            raise ValueError('invalid or ambiguous coexistence journal')
        pid = journal.get('pid')
        lease_bytes = _read_single_link_file(lease_record)
        lease = storage.decode_json(lease_bytes)
        if (type(pid) is not int or pid <= 0 or lock_primitives._pid_alive(pid)
                or lease.get('schema') != LEASE_SCHEMA or lease.get('transaction') != token
                or lease.get('owner_pid') != pid
                or journal.get('lease_record_sha256') != hashlib.sha256(lease_bytes).hexdigest()):
            raise ValueError('coexistence owner or lease is not safely recoverable')
        pins = journal.get('stage_pins')
        if not isinstance(pins, dict) or pins.get('vault') != str(root):
            raise ValueError('coexistence Vault pin differs')
        stage = _stage(root, pins.get('stage', ''))
        for name in ('plan.json', 'details.v1.json', 'profiles.v1.json'):
            storage.confined(root, stage / name)
        reg = root / 'metadata/asset-import-registry.v1.json'
        storage.confined(root, reg)
        if (_hash(reg) != pins.get('base_registry_sha256')
                or _hash(stage / 'plan.json') != pins.get('plan_sha256')
                or _hash(stage / 'details.v1.json') != pins.get('details_sha256')
                or _hash(stage / 'profiles.v1.json') != pins.get('profiles_sha256')):
            raise ValueError('coexistence registry or stage changed')
        locks = ((root / WRITER_LOCK, lock_primitives._read_writer_lock),
                 (root / IMPORT_LOCK, lock_primitives._read_import_lock))
        owned = []
        missing = []
        for path, reader in locks:
            if not path.exists() and not path.is_symlink():
                if journal['state'] != 'abort_started':
                    raise ValueError('coexistence lock absent before abort')
                missing.append((path, reader))
            else:
                storage.confined(root, path)
                record = reader(path)
                if record != {'pid': pid, 'token': token}:
                    raise ValueError('coexistence lock belongs to another transaction')
                owned.append((path, reader, pid))
        created = []
        try:
            for path, reader in missing:
                content = (json.dumps({'owner': token, 'pid': pid, 'purpose': 'pipeline-coexistence-abort'}).encode()
                           if path == root / WRITER_LOCK else f'{pid}\n{token}'.encode('ascii'))
                _write_new(path, content)
                owned.append((path, reader, pid))
                created.append((path, reader))
        except Exception:
            for path, reader in reversed(created):
                if reader(path) == {'pid': pid, 'token': token}:
                    path.unlink()
            raise
        journal['state'] = 'abort_started'
        _atomic_json(journal_path, journal)
        if checkpoint:
            checkpoint('abort_started', journal_path)
        for path, reader, owner_pid in reversed(owned):
            if reader(path) != {'pid': owner_pid, 'token': token}:
                raise ValueError('coexistence lock changed during abort')
            path.unlink()
            if checkpoint:
                checkpoint('lock_released', journal_path)
        journal['state'] = 'aborted_before_commit'
        _atomic_json(journal_path, journal)
        return {'status': 'aborted_before_commit', 'transaction': token,
                'journal': str(journal_path), 'journal_sha256': _hash(journal_path)}
    finally:
        if handle is not None:
            try:
                if acquired:
                    lock_primitives._unlock_file(handle)
            finally:
                handle.close()
        with _guard:
            _active.discard(token)




def observe_live_preparation(importer, vault, stage, transaction):
    """Verify live proof for diagnosis only. It never authorizes an apply."""
    root = _prototype_vault(vault)
    token = _token(transaction)
    with _guard:
        live = _live.get(token)
        if (live is None or live['pid'] != os.getpid()
                or live['thread'] != threading.get_ident() or live['vault'] != str(root)
                or live['handle'].closed):
            raise ValueError('coexistence live lease absent or foreign')
        nonce = live['nonce']
        lease_path = live['lease_path']
        lease_record = live['lease_record']
    writer = root / WRITER_LOCK
    import_lock = root / IMPORT_LOCK
    journal_path = root / TX_ROOT / (token + '.json')
    for path in (lease_path, lease_record, writer, import_lock, journal_path):
        storage.confined(root, path)
    expected_owner = {'pid': os.getpid(), 'token': token}
    if (lock_primitives._read_writer_lock(writer) != expected_owner
            or lock_primitives._read_import_lock(import_lock) != expected_owner):
        raise ValueError('coexistence live locks differ')
    lease_bytes = _read_single_link_file(lease_record)
    record = storage.decode_json(lease_bytes)
    if (record.get('schema') != LEASE_SCHEMA or record.get('transaction') != token
            or record.get('owner_pid') != os.getpid()
            or record.get('owner_nonce_sha256') != hashlib.sha256(nonce.encode('ascii')).hexdigest()):
        raise ValueError('coexistence live lease record differs')
    with lease_path.open('r+b') as probe:
        opened = os.fstat(probe.fileno())
        held = os.fstat(live['handle'].fileno())
        if (not stat.S_ISREG(opened.st_mode) or opened.st_nlink != 1
                or opened.st_size <= 4096 or not os.path.samestat(opened, held)):
            raise ValueError('coexistence probe is not the held single-link lease')
        if lock_primitives._lock_file(probe):
            lock_primitives._unlock_file(probe)
            raise ValueError('coexistence mutex is not held')
    journal_bytes = _read_single_link_file(journal_path)
    journal_hash = hashlib.sha256(journal_bytes).hexdigest()
    journal = storage.decode_json(journal_bytes)
    if (journal.get('schema') != SCHEMA or journal.get('transaction') != token
            or journal.get('state') != 'prepared_only' or journal.get('commit_authorized') is not False
            or journal.get('pid') != os.getpid() or journal.get('lease_record_sha256') != hashlib.sha256(lease_bytes).hexdigest()):
        raise ValueError('coexistence live journal differs')
    pins = inspect_stage(importer, root, stage)
    if pins != journal.get('stage_pins') or hashlib.sha256(_read_single_link_file(journal_path)).hexdigest() != journal_hash:
        raise ValueError('coexistence live stage or journal changed')
    return {'status': 'live_preparation_verified_not_authorized', 'transaction': token,
            'journal_sha256': journal_hash}




