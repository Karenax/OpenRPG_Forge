//! The old path validated an immutable slice, discarded the decoded session,
//! then decoded that same slice a second time without any intervening I/O.
use super::*;
use forge_core::AreaId;
use forge_project::module_package::ModulePackageManifest;
use std::time::Instant;

fn previous(
    module: &ModulePackageManifest,
    area: AreaId,
    bytes: &[u8],
) -> Result<ZoneEditSession, String> {
    module
        .validate_zone_archive(area, bytes)
        .map_err(|error| error.to_string())?;
    ZoneEditSession::from_archive_bytes(bytes)
}

fn current(
    module: &ModulePackageManifest,
    area: AreaId,
    bytes: &[u8],
) -> Result<ZoneEditSession, String> {
    module
        .open_zone_archive(area, bytes)
        .map_err(|error| error.to_string())
}

fn compare_failure(module: &ModulePackageManifest, area: AreaId, archive: &[u8], defect: &str) {
    let old = previous(module, area, archive).err().unwrap();
    let new = current(module, area, archive).err().unwrap();
    assert_eq!(old, new, "different diagnostic for {defect}");
    eprintln!("{defect}: {new}");
}

fn repin(module: &ModulePackageManifest, bytes: &[u8]) -> ModulePackageManifest {
    let mut changed = module.clone();
    let zone = &mut changed.zones[0];
    let file = changed
        .files
        .iter_mut()
        .find(|f| f.path == zone.archive_path)
        .unwrap();
    file.sha256 = bytes_sha256(bytes);
    zone.archive_sha256 = file.sha256;
    file.bytes = u64::try_from(bytes.len()).unwrap();
    changed.validate().unwrap();
    changed
}

fn reference(temp: &Temp) -> module_runtime::LoadedModuleZone {
    let fixture = Fixture::new(false);
    let package = fixture.build(&temp.0.join("package")).unwrap();
    fs::rename(&package.source_root, temp.0.join("offline")).unwrap();
    module_runtime::load(
        &package.package_path,
        package.area_id,
        Some(&temp.0.join("cache")),
    )
    .unwrap()
}

#[test]
fn one_decode_preserves_identity_history_diagnostics_and_restoration() {
    let temp = Temp::new();
    let loaded = reference(&temp);
    let archive = &loaded.archive;
    let module = &loaded.manifest;
    let area = module.zones[0].area_id;
    let old = previous(module, area, archive).unwrap();
    let original = old.archive_bytes().unwrap();
    let one = current(module, area, archive).unwrap();
    assert_eq!(one.head(), old.head());
    assert_eq!(one.archive_bytes().unwrap(), original);
    assert_eq!(loaded.zone.archive_bytes().unwrap(), original);
    for compact in [
        old.compact_archive_bytes().unwrap(),
        old.delta_archive_bytes().unwrap(),
    ] {
        let alternative = repin(module, &compact);
        let reopened = current(&alternative, area, &compact).unwrap();
        assert_eq!(reopened.head(), old.head());
        assert_eq!(
            reopened.archive_bytes().unwrap(),
            previous(&alternative, area, &compact)
                .unwrap()
                .archive_bytes()
                .unwrap()
        );
    }
    compare_failure(
        module,
        AreaId::deterministic("another-area"),
        archive,
        "unknown area",
    );
    compare_failure(module, area, &archive[..archive.len() - 1], "truncation");
    let mut altered = archive.clone();
    altered[0] ^= 1;
    compare_failure(module, area, &altered, "wrong hash");
    compare_failure(
        &repin(module, &altered),
        area,
        &altered,
        "rehash malformed bytes",
    );
    let mut altered = module.clone();
    altered.zones[0].head_hash = bytes_sha256(b"different head");
    altered.validate().unwrap();
    compare_failure(&altered, area, archive, "stale head");
    let mut altered = module.clone();
    altered.zones[0].gameplay_sha256 = Some(bytes_sha256(b"different gameplay"));
    altered.validate().unwrap();
    compare_failure(&altered, area, archive, "foreign gameplay");
    let mut history: serde_json::Value = serde_json::from_slice(archive).unwrap();
    let entries = history["receipts"]
        .as_array_mut()
        .expect("non-empty zone command journal");
    assert!(!entries.is_empty());
    entries[0] = serde_json::Value::Null;
    let damaged = serde_json::to_vec(&history).unwrap();
    compare_failure(
        &repin(module, &damaged),
        area,
        &damaged,
        "rehash invalid command",
    );
    // Rolling back to the original two-step reader still admits this archive.
    assert_eq!(
        previous(module, area, archive)
            .unwrap()
            .archive_bytes()
            .unwrap(),
        original
    );
    assert_eq!(
        current(module, area, archive)
            .unwrap()
            .archive_bytes()
            .unwrap(),
        original
    );
}

#[test]
fn compare_cost_on_the_same_cached_archive() {
    let temp = Temp::new();
    let loaded = reference(&temp);
    let mut samples = [Vec::new(), Vec::new()];
    let module = &loaded.manifest;
    let area = module.zones[0].area_id;
    for run in 0..106 {
        for order in 0..2 {
            let which = (run + order) % 2;
            let reader = if which == 0 { previous } else { current };
            let started = Instant::now();
            let zone = reader(module, area, &loaded.archive).unwrap();
            let time = started.elapsed().as_nanos();
            assert_eq!(zone.head(), loaded.zone.head());
            if run >= 5 {
                samples[which].push(time);
            }
        }
    }
    for (name, mut series) in ["before", "after"].into_iter().zip(samples) {
        series.sort_unstable();
        let average = series.iter().sum::<u128>() / u128::try_from(series.len()).unwrap();
        eprintln!(
            "{name}: bytes={} sha256={} n={} mean={average}ns median={}ns p95={}ns p99={}ns",
            loaded.archive.len(),
            bytes_sha256(&loaded.archive),
            series.len(),
            series[50],
            series[95],
            series[99],
        );
    }
}
