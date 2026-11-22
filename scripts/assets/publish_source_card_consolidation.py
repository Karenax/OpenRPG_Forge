"""Publish qualified source-card aliases only after the shared Studio is updated."""
import argparse
import json
import os
from pathlib import Path
import uuid

import vault_storage as storage
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory
from stage_source_support_pair_consolidation import prepare
from stage_archived_effect_variants import prepare as prepare_archived_effects
from stage_explicit_identical_source_cards import prepare as prepare_explicit
from stage_crosspack_effect_aliases import prepare as prepare_crosspack_effects
from stage_distinct_guid_effect import prepare as prepare_distinct_guid_effect
from stage_prefab_name_effect import prepare as prepare_prefab_name_effect

MODEL_IMPORTER = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\asset_import.py')


def verify_alias_transition(importer, previous, document, model_ids, pairs, allow_reparent_preview=False, allow_guid_reparent=False, allow_name_reparent=False):
    prior = importer.source_alias_ids(previous, model_ids)
    actual = importer.source_alias_ids(document, model_ids)
    new = {p['hdrp_id'] for p in pairs}
    if len(new) != len(pairs) or prior & new or actual != prior | new:
        raise ValueError('source alias set differs')
    def records(catalog):
        return {alias['retired_id']:alias for card in catalog['assets']
                for alias in card.get('consolidated_sources', [])}
    old_records, next_records = records(previous), records(document)
    def preserved(ident):
        old, new = old_records[ident], next_records.get(ident)
        if new == old:
            return True
        if not isinstance(new, dict):
            return False
        options = []
        if allow_reparent_preview and 'preserve_distinct_preview' not in old:
            options.append(dict(old, preserve_distinct_preview=True))
        if allow_guid_reparent and 'source_variation' not in old:
            updated = dict(old, source_variation={'kind':'shared_source_distinct_guid'})
            options.append(updated)
            if allow_reparent_preview and 'preserve_distinct_preview' not in old:
                options.append(dict(updated, preserve_distinct_preview=True))
        if allow_name_reparent and 'source_variation' not in old:
            updated = dict(old, source_variation={'kind':'prefab_root_name_only'})
            options.append(updated)
            if allow_reparent_preview and 'preserve_distinct_preview' not in old:
                options.append(dict(updated, preserve_distinct_preview=True))
        return new in options
    if any(not preserved(ident) for ident in prior):
        raise ValueError('existing source alias changed')
    return len(new)


def verify_existing_alias_transition(importer, previous, document, model_ids, pairs):
    prior = importer.source_alias_ids(previous, model_ids)
    actual = importer.source_alias_ids(document, model_ids)
    selected = {p['hdrp_id'] for p in pairs}
    if len(selected) != len(pairs) or not selected <= prior or actual != prior:
        raise ValueError('existing alias set differs')
    def records(catalog):
        return {a['retired_id']:a for card in catalog['assets'] for a in card.get('consolidated_sources', [])}
    old, new = records(previous), records(document)
    if any(new[k] != old[k] for k in prior-selected):
        raise ValueError('unselected existing alias changed')
    if any(new[k] == old[k] for k in selected):
        raise ValueError('selected existing alias did not change')
    return len(selected)


def validate_changed_source_entries(importer, previous, document, vault, model_ids, pairs):
    """Revalidate new or reparented aliases, without rereading unchanged archives.

    The caller must first regenerate the pinned stage and verify the complete
    alias transition. This function also checks every unaffected card and every
    retained owner's non-alias fields against the pinned previous catalog.
    """
    assets = document.get('assets')
    if document.get('schema_version') != 1 or not isinstance(assets, list) or len(assets) > importer.MAX_ASSETS:
        raise ValueError('invalid source-support catalog')
    if ({k:v for k,v in document.items() if k != 'assets'} !=
            {k:v for k,v in previous.items() if k != 'assets'}):
        raise ValueError('source catalog header changed')
    old_cards = {c['id']:c for c in previous['assets']}
    new_cards = {c['id']:c for c in assets}
    if len(old_cards) != len(previous['assets']) or len(new_cards) != len(assets):
        raise ValueError('duplicate source-support IDs')
    retired = {p['hdrp_id'] for p in pairs}
    owners = {p['urp_id'] for p in pairs}
    if not retired or retired & owners or set(new_cards) != set(old_cards)-retired or not owners <= set(new_cards):
        raise ValueError('unexpected active source cards')
    for ident, card in new_cards.items():
        previous_card = old_cards[ident]
        if ident in owners:
            if ({k:v for k,v in card.items() if k != 'consolidated_sources'} !=
                    {k:v for k,v in previous_card.items() if k != 'consolidated_sources'}):
                raise ValueError('retained source card changed')
        elif card != previous_card:
            raise ValueError('unrelated source card changed')
    prior_aliases = {alias['retired_id']:(card['id'],alias)
                     for card in previous['assets'] for alias in card.get('consolidated_sources', [])}
    old_alias_ids = importer.source_alias_ids(previous, model_ids)
    new_alias_ids = importer.source_alias_ids(document, model_ids)
    if retired & old_alias_ids or new_alias_ids != old_alias_ids | retired:
        raise ValueError('source alias set differs')
    caches = {}
    selected_aliases = 0
    checks = {'lod_thresholds_only':'validate_lod_source_variant',
              'lod_collider_only':'validate_lod_collider_source_variant',
              'pipeline_light_only':'validate_pipeline_light_source_variant',
              'shared_source_distinct_guid':'validate_distinct_guid_variant',
              'prefab_root_name_only':'validate_prefab_root_name_variant'}
    for ident in sorted(owners):
        owner = new_cards[ident]
        importer.validate_entry(owner, vault, set(), model_ids, caches)
        for alias in owner.get('consolidated_sources', []):
            alias_id = alias['retired_id']
            previous_alias = prior_aliases.get(alias_id)
            if previous_alias == (ident, alias):
                continue
            if alias_id in retired:
                expected = {k:v for k,v in old_cards[alias_id].items() if k != 'consolidated_sources'}
                if alias['original_detail'] != expected:
                    raise ValueError('retired source detail changed')
            elif previous_alias is None:
                raise ValueError('unexpected source alias')
            importer.validate_entry(alias['original_detail'], vault, set(), model_ids, caches)
            variation = alias.get('source_variation')
            if variation is not None:
                kind = variation.get('kind') if isinstance(variation, dict) else None
                if kind not in checks or variation != {'kind':kind}:
                    raise ValueError('unknown source variation')
                getattr(importer, checks[kind])(alias['original_detail'], owner, vault)
            selected_aliases += 1
    return {'owners_validated':len(owners), 'aliases_validated':selected_aliases,
            'unique_files_hashed':len(caches)}


def publish(vault, stage, proof_path, studio, native_test, source_importer, source_importer_sha, model_importer_sha,
            archived_inventory=None, archived_proofs=(), explicit_inventory=None, crosspack_leads=None, crosspack_provenance=None):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    proof_raw = proof_path.read_bytes()
    proof = json.loads(proof_raw)
    plan_raw, staged_raw = (stage/'plan.json').read_bytes(), (stage/'source-support.v1.json').read_bytes()
    plan = json.loads(plan_raw)
    if (proof.get('state') != 'passed' or proof.get('stage_plan_sha256') != storage.sha(plan_raw)
            or proof.get('stage_catalog_sha256') != storage.sha(staged_raw)
            or proof.get('pairs') != len(plan['pairs'])
            or proof.get('studio_binary_sha256') != storage.sha(studio.read_bytes())
            or proof.get('native_test_sha256') != storage.sha(native_test.read_bytes())
            or storage.sha(MODEL_IMPORTER.read_bytes()) != model_importer_sha):
        raise ValueError('reader, importer or staged proof changed; install qualified shared Studio first')
    if storage.sha(Path(source_importer.__file__).read_bytes()) != source_importer_sha:
        raise ValueError('source importer changed')
    with source_importer.shared_import_lock(vault):
        crosspack = plan.get('schema') == 'openrpg.crosspack-effect-alias-stage.v1'
        distinct_guid = plan.get('schema') == 'openrpg.distinct-guid-effect-stage.v1'
        prefab_name = plan.get('schema') == 'openrpg.prefab-name-effect-stage.v1'
        if prefab_name:
            if crosspack_leads is not None or crosspack_provenance is not None or archived_inventory is not None or archived_proofs or explicit_inventory is not None:
                raise ValueError('unexpected inventory for prefab name effect')
            expected_raw, expected_plan = prepare_prefab_name_effect(vault, source_importer)
        elif distinct_guid:
            if crosspack_leads is not None or crosspack_provenance is not None or archived_inventory is not None or archived_proofs or explicit_inventory is not None:
                raise ValueError('unexpected inventory for distinct GUID effect')
            expected_raw, expected_plan = prepare_distinct_guid_effect(vault, source_importer)
        elif crosspack:
            if crosspack_leads is None or crosspack_provenance is None or archived_inventory is not None or archived_proofs or explicit_inventory is not None:
                raise ValueError('cross-pack leads and provenance required')
            expected_raw, expected_plan = prepare_crosspack_effects(vault, crosspack_leads, crosspack_provenance)
        elif crosspack_leads is not None or crosspack_provenance is not None:
            raise ValueError('unexpected cross-pack proof')
        elif plan.get('schema') == 'openrpg.explicit-identical-source-card-stage.v1':
            if explicit_inventory is None or archived_inventory is not None or archived_proofs:
                raise ValueError('explicit source inventory required')
            expected_raw, expected_plan = prepare_explicit(vault, explicit_inventory)
        elif plan.get('schema') == 'openrpg.archived-effect-variant-stage.v1':
            if archived_inventory is None or not archived_proofs:
                raise ValueError('archived effect inventory and proofs required')
            expected_raw, expected_plan = prepare_archived_effects(vault, archived_inventory, archived_proofs,
                                                                  plan.get('existing_alias_migration') is True)
        else:
            if archived_inventory is not None or archived_proofs or explicit_inventory is not None:
                raise ValueError('unexpected archived effect proof')
            expected_raw, expected_plan = prepare(vault, distinct_previews=plan.get('distinct_previews') is True,
                                              preserve_distinct_text=plan.get('preserve_distinct_text') is True,
                                              preserve_preview_metadata=plan.get('preserve_preview_metadata') is True,
                                              preserve_taxonomy=plan.get('preserve_taxonomy') is True,
                                              preserve_same_preview_metadata=plan.get('preserve_same_preview_metadata') is True,
                                              preserve_material_bindings=plan.get('preserve_material_bindings') is True,
                                              preserve_prefab_components=plan.get('preserve_prefab_components') is True,
                                              preserve_geometry_details=plan.get('preserve_geometry_details') is True,
                                              preserve_lod_variants=plan.get('preserve_lod_variants') is True,
                                              preserve_source_reuse=plan.get('preserve_source_reuse') is True,
                                              preserve_provenance_details=plan.get('preserve_provenance_details') is True,
                                              preserve_light_prefab=plan.get('preserve_light_prefab') is True,
                                              preserve_measured_source=plan.get('preserve_measured_source') is True,
                                              preserve_lod_collider=plan.get('preserve_lod_collider') is True,
                                              preserve_pipeline_light=plan.get('preserve_pipeline_light') is True)
        if expected_raw != staged_raw or expected_plan != plan:
            raise ValueError('stage cannot be regenerated from current catalogs')
        state = source_importer.load_state(vault)
        if (storage.sha(state['support_registry_raw']) != plan['source_registry_sha256']
                or storage.sha(state['asset_registry_raw']) != plan['asset_registry_sha256']):
            raise ValueError('registry changed')
        document = json.loads(staged_raw)
        checker = verify_existing_alias_transition if plan.get('existing_alias_migration') is True else verify_alias_transition
        if prefab_name:
            new_count = verify_alias_transition(source_importer,state['catalog'],document,state['model_ids'],plan['pairs'],allow_reparent_preview=True,allow_name_reparent=True)
        elif distinct_guid:
            new_count = verify_alias_transition(source_importer,state['catalog'],document,state['model_ids'],plan['pairs'],allow_reparent_preview=True,allow_guid_reparent=True)
        elif crosspack:
            new_count = verify_alias_transition(source_importer,state['catalog'],document,state['model_ids'],plan['pairs'],allow_reparent_preview=True)
        else:
            new_count = checker(source_importer,state['catalog'],document,state['model_ids'],plan['pairs'])
        validation_summary = None
        if crosspack or distinct_guid or prefab_name:
            validation_summary = validate_changed_source_entries(source_importer,state['catalog'],document,vault,state['model_ids'],plan['pairs'])
        elif plan.get('schema') in ('openrpg.archived-effect-variant-stage.v1', 'openrpg.explicit-identical-source-card-stage.v1'):
            # Rehash the selected source payloads and their parent archives.
            validation_summary = source_importer.validate_catalog(document, vault, set(), state['model_ids'],
                                                                  {p['urp_id'] for p in plan['pairs']})
        if len(staged_raw) > source_importer.MAX_JSON:
            raise ValueError('source catalog exceeds reader budget')
        revision = plan['new_catalog_sha256']
        revisions = ensure_vault_directory(vault, ['metadata', 'asset-source-support-revisions'])
        target = revisions/revision
        if target.exists():
            if storage.sha(storage.confined(vault, target/'source-support.v1.json').read_bytes()) != revision:
                raise ValueError('existing source revision conflicts')
        else:
            partial = revisions/(revision+'.partial-'+uuid.uuid4().hex)
            partial.mkdir()
            with (partial/'source-support.v1.json').open('xb') as f:
                f.write(staged_raw)
                f.flush()
                os.fsync(f.fileno())
            if storage.sha((partial/'source-support.v1.json').read_bytes()) != revision:
                raise ValueError('source revision readback failed')
            os.replace(partial, target)
        final = storage.confined(vault, target/'source-support.v1.json')
        if (storage.sha(final.read_bytes()) != revision
                or state['support_registry_path'].read_bytes() != state['support_registry_raw']
                or state['asset_registry_path'].read_bytes() != state['asset_registry_raw']
                or storage.sha(studio.read_bytes()) != proof['studio_binary_sha256']
                or proof_path.read_bytes() != proof_raw):
            raise ValueError('publication inputs changed')
        pointer = {'schema_version':1, 'path':final.relative_to(vault).as_posix(),
                   'sha256':revision, 'revision':revision}
        pointer_raw = source_importer.canonical_json(pointer)
        transaction = uuid.uuid4().hex
        directory = ensure_vault_directory(vault, ['metadata','asset-source-support-transactions'])
        receipt_path = directory/(transaction+'.json')
        receipt = {'schema':'openrpg.source-support-alias-transaction.v1', 'state':'prepared',
                   'transaction':transaction, 'prior_pointer':state['support_registry'], 'new_pointer':pointer,
                   'stage_plan_sha256':storage.sha(plan_raw), 'proof_sha256':storage.sha(proof_raw),
                   'studio_sha256':proof['studio_binary_sha256'], 'source_importer_sha256':source_importer_sha,
                   'model_importer_sha256':model_importer_sha, 'consolidated_pairs':new_count, 'files_removed':0}
        if validation_summary is not None:
            receipt['validation'] = validation_summary
        source_importer.atomic_write(receipt_path, source_importer.canonical_json(receipt))
        source_importer.atomic_write(state['support_registry_path'], pointer_raw)
        if state['support_registry_path'].read_bytes() != pointer_raw:
            raise ValueError('publication readback failed; inspect transaction')
        receipt['state'] = 'committed'
        source_importer.atomic_write(receipt_path, source_importer.canonical_json(receipt))
        return receipt


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','proof','studio','native-test'):
        p.add_argument('--'+name, type=Path, required=True)
    p.add_argument('--source-importer-sha256', required=True)
    p.add_argument('--model-importer-sha256', required=True)
    p.add_argument('--archived-inventory', type=Path)
    p.add_argument('--archive-proof', type=Path, action='append', default=[])
    p.add_argument('--explicit-inventory', type=Path)
    p.add_argument('--crosspack-leads', type=Path)
    p.add_argument('--crosspack-provenance', type=Path)
    a = p.parse_args()
    importer = importer_module(a.source_importer_sha256)
    result = publish(a.vault, a.stage, a.proof, a.studio, a.native_test, importer,
                     a.source_importer_sha256, a.model_importer_sha256, a.archived_inventory, a.archive_proof, a.explicit_inventory, a.crosspack_leads, a.crosspack_provenance)
    print(json.dumps({'state':result['state'], 'transaction':result['transaction'],
                      'pairs':result['consolidated_pairs'], 'files_removed':0}))
