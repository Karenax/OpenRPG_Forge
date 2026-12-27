"""Replay the QUA-24 synthetic playtest report against the old and current directory helper."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
BASE = '821c47c2ae31894365dff3133ad0176285c422a9'
SOURCE = 'crates/forge_project/src/authoring/host/game_save.rs'


def helper(source):
    marker = 'fn game_directory('
    if source.count(marker) != 1:
        raise ValueError('Expected exactly one directory helper')
    return marker + source.split(marker, 1)[1]


def main():
    original = subprocess.check_output(['git', 'show', f'{BASE}:{SOURCE}'], cwd=ROOT)
    current = (ROOT / SOURCE).read_bytes()
    legacy = helper(original.decode('utf-8-sig'))
    fixed = helper(current.decode('utf-8-sig'))
    if not legacy.rstrip().endswith('}') or not fixed.rstrip().endswith('}'):
        raise ValueError('Unexpected helper layout')
    preamble = """
use std::{fs, io, path::{Path, PathBuf}};
mod forge_core {
    pub type ModuleId = &'static str;
    pub type AreaId = &'static str;
}
"""
    wrappers = """
mod legacy {
    use super::{forge_core, fs, io, Path, PathBuf};
    HELPER_OLD
    pub fn load(root: &Path) -> PathBuf { game_directory(root, "module", "area").unwrap() }
}
mod fixed {
    use super::{forge_core, fs, io, Path, PathBuf};
    HELPER_NEW
    pub fn load(root: &Path) -> Option<PathBuf> {
        game_directory(root, "module", "area", false).unwrap()
    }
    pub fn save(root: &Path) -> PathBuf {
        game_directory(root, "module", "area", true).unwrap().unwrap()
    }
}
fn main() {
    let root = PathBuf::from(std::env::args_os().nth(1).unwrap()).canonicalize().unwrap();
    let old = root.join("legacy");
    let new = root.join("fixed");
    fs::create_dir(&old).unwrap();
    fs::create_dir(&new).unwrap();
    for path in [&old, &new] { fs::write(path.join("neighbor"), b"unchanged").unwrap(); }
    assert!(!old.join(".game-saves").exists() && !new.join(".game-saves").exists());
    let old_slot = legacy::load(&old);
    assert!(old_slot.is_dir() && old.join(".game-saves").is_dir());
    assert!(fixed::load(&new).is_none());
    assert!(!new.join(".game-saves").exists());
    let new_slot = fixed::save(&new);
    assert!(new_slot.is_dir());
    assert_eq!(fixed::load(&new), Some(new_slot));
    for path in [&old, &new] { assert_eq!(fs::read(path.join("neighbor")).unwrap(), b"unchanged"); }
    println!("legacy missing load: creates storage; fixed missing load: no storage");
    println!("fixed save and existing load: PASS; neighboring files unchanged");
}
"""
    program = preamble + wrappers.replace('HELPER_OLD', legacy).replace('HELPER_NEW', fixed)
    base = (ROOT / '.build/tmp').resolve()
    base.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix='qua24-replay-', dir=base)).resolve()
    if work.parent != base or not work.name.startswith('qua24-replay-'):
        raise ValueError('Unexpected temporary directory')
    try:
        source = work / 'replay.rs'
        source.write_text(program, encoding='utf-8')
        executable = work / ('replay.exe' if os.name == 'nt' else 'replay')
        subprocess.run(['rustc', '--edition=2024', '-A', 'warnings', str(source), '-o', str(executable)], check=True)
        subprocess.run([str(executable), str(work)], check=True)
        print('baseline_sha256', hashlib.sha256(original).hexdigest())
        print('candidate_sha256', hashlib.sha256(current).hexdigest())
    finally:
        if work.resolve().parent != base or not work.name.startswith('qua24-replay-'):
            raise ValueError('Unexpected cleanup directory')
        shutil.rmtree(work)


if __name__ == '__main__':
    main()
