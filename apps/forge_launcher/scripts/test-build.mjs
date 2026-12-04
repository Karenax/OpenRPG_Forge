import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  copyFileSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync,
  realpathSync, rmSync, rmdirSync, symlinkSync, unlinkSync, writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const project = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const tempBase = realpathSync(tmpdir());
const fixture = mkdtempSync(join(tempBase, 'forge-launcher-profile-'));
const checkedFixture = realpathSync(fixture);
assert.equal(dirname(checkedFixture), tempBase);
assert.ok(basename(checkedFixture).startsWith('forge-launcher-profile-'));

let link;
let linkCreated = false;
try {
  const checkout = join(fixture, 'checkout');
  const launcher = join(checkout, 'apps', 'forge_launcher');
  const scripts = join(launcher, 'scripts');
  const source = join(launcher, 'canonical-ui');
  const root = join(fixture, '.build', 'tmp');
  const dist = join(launcher, 'dist');
  for (const path of [scripts, source, root, dist]) mkdirSync(path, { recursive: true });
  for (const name of ['build-aube.mjs', 'split-codex-content.mjs', 'desktop.js']) copyFileSync(join(project, 'scripts', name), join(scripts, name));
  for (const name of ['index.html', 'styles.css']) copyFileSync(join(project, 'canonical-ui', name), join(source, name));
  const sentinel = join(dist, 'keep.txt');
  writeFileSync(sentinel, 'existing frontend to preserve');
  const hash = path => createHash('sha256').update(readFileSync(path)).digest('hex');
  const assetReference = (output, name) => `${name}?v=${hash(join(output, name)).slice(0, 16)}`;
  const original = hash(sentinel);
  const script = join(scripts, 'build-aube.mjs');
  const cleanEnvironment = { ...process.env };
  for (const name of ['FORGE_LAUNCHER_PROFILE', 'FORGE_LAUNCHER_DIST', 'FORGE_LAUNCHER_TEMP_ROOT', 'FORGE_AUBE_SOURCE', 'FORGE_LAUNCHER_INCLUDE_CODEX']) delete cleanEnvironment[name];
  const run = overrides => spawnSync(process.execPath, [script], {
    encoding: 'utf8', env: { ...cleanEnvironment, FORGE_LAUNCHER_PROFILE: 'standalone', ...overrides },
  });

  const output = join(root, 'standalone');
  let result = run({ FORGE_LAUNCHER_DIST: output, FORGE_LAUNCHER_TEMP_ROOT: root });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /STANDALONE_FRONTEND_READY/);
  assert.deepEqual(readdirSync(output).sort(), ['desktop.js', 'index.html', 'styles.css']);
  const index = readFileSync(join(output, 'index.html'), 'utf8');
  const styles = readFileSync(join(output, 'styles.css'), 'utf8');
  assert.match(index, /data-forge-launcher="standalone"/);
  assert.match(index, /href="#multijoueur" hidden/);
  assert.match(index, /id="game-presentation-background" aria-hidden="true" hidden/);
  assert.ok(index.includes(`src="${assetReference(output, 'desktop.js')}"`));
  assert.ok(index.includes(`href="${assetReference(output, 'styles.css')}"`));
  assert.match(styles, /#launcher-exit-dialog::backdrop/);
  assert.doesNotMatch(index + styles, /L’Aube des royaumes|L’AUBE DES ROYAUMES|assets\/aube\.png|content\.js/);
  const outputHashes = readdirSync(output).sort().map(name => hash(join(output, name)));
  result = run({ FORGE_LAUNCHER_DIST: output, FORGE_LAUNCHER_TEMP_ROOT: root });
  assert.notEqual(result.status, 0, 'an existing output must never be overwritten');
  assert.deepEqual(readdirSync(output).sort().map(name => hash(join(output, name))), outputHashes);
  const defaultOutput = join(root, 'standalone-default');
  assert.equal(run({ FORGE_LAUNCHER_DIST: defaultOutput }).status, 0);
  assert.deepEqual(readdirSync(defaultOutput).sort(), ['desktop.js', 'index.html', 'styles.css']);
  const explicitRoot = join(fixture, 'another-temp');
  mkdirSync(explicitRoot);
  const explicitOutput = join(explicitRoot, 'standalone-explicit');
  assert.equal(run({ FORGE_LAUNCHER_DIST: explicitOutput, FORGE_LAUNCHER_TEMP_ROOT: explicitRoot }).status, 0);
  assert.deepEqual(readdirSync(explicitOutput).sort(), ['desktop.js', 'index.html', 'styles.css']);

  assert.notEqual(run({ FORGE_LAUNCHER_TEMP_ROOT: root }).status, 0);
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: 'relative-output', FORGE_LAUNCHER_TEMP_ROOT: root }).status, 0);
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: join(checkout, 'another-dist'), FORGE_LAUNCHER_TEMP_ROOT: root }).status, 0);
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: `${root}/../tmp/escaped`, FORGE_LAUNCHER_TEMP_ROOT: root }).status, 0);
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: join(root, 'nested', 'output'), FORGE_LAUNCHER_TEMP_ROOT: root }).status, 0);
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: join(checkout, 'another-dist'), FORGE_LAUNCHER_TEMP_ROOT: checkout }).status, 0);
  const crateRoot = join(checkout, 'crates');
  mkdirSync(crateRoot);
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: join(crateRoot, 'another-dist'), FORGE_LAUNCHER_TEMP_ROOT: crateRoot }).status, 0);
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: join(fixture, 'another-dist'), FORGE_LAUNCHER_TEMP_ROOT: fixture }).status, 0);
  assert.notEqual(run({ FORGE_LAUNCHER_PROFILE: 'aube', FORGE_LAUNCHER_DIST: output }).status, 0);

  const target = join(fixture, 'link-target');
  mkdirSync(target);
  writeFileSync(join(target, 'keep.txt'), 'linked target to preserve');
  link = join(fixture, 'linked-temp');
  symlinkSync(target, link, process.platform === 'win32' ? 'junction' : 'dir');
  linkCreated = true;
  assert.notEqual(run({ FORGE_LAUNCHER_DIST: join(link, 'new'), FORGE_LAUNCHER_TEMP_ROOT: link }).status, 0);
  assert.equal(readFileSync(join(target, 'keep.txt'), 'utf8'), 'linked target to preserve');
  assert.equal(hash(sentinel), original);
  assert.deepEqual(readdirSync(dist), ['keep.txt']);

  writeFileSync(join(source, 'app.js'), '// Aube source fixture\n');
  copyFileSync(join(project, 'canonical-ui', 'codex-core.js'), join(source, 'codex-core.js'));
  const contentFile = join(source, 'content.js');
  const writeCodex = notes => {
    const guide = [{
      id: 'fixture', title: 'Guide', html: '<p>Guide</p><figure><img src="assets/guide/fixture.png"></figure>',
      text: '![Carte](assets/guide/fixture.png)', sourceText: '![Carte](assets/guide/fixture.png)',
    }];
    const creatures = [{ origin_notes: notes, plates: [{ image: 'fixture.png' }] }];
    writeFileSync(contentFile, 'window.FORGE_CONTENT = ' + JSON.stringify({ guide, talents: [], creatures }) + ';\n');
  };
  writeCodex('Provenance docs/design/bestiary/bestiary.json');
  mkdirSync(join(source, 'assets'));
  for (const folder of ['guide', 'bestiary']) {
    mkdirSync(join(source, 'assets', folder));
    writeFileSync(join(source, 'assets', folder, 'fixture.png'), 'local fixture');
  }
  writeFileSync(join(source, 'assets', 'aube.png'), 'local background');
  mkdirSync(join(source, 'sources'));
  writeFileSync(join(source, 'sources', 'bestiary-research.md'), '# Recherche\n');
  const sources = [
    { path: 'docs/design/bestiary/bestiary.json', sha256: '1', destination: null },
    { path: 'D:\\ancien-checkout\\docs\\design\\guide.md', sha256: '2', destination: null },
    { path: 'C:\\rendu\\hero.png', sha256: '3', destination: 'assets/aube.png' },
  ];
  writeFileSync(join(source, 'sources', 'manifest.json'), JSON.stringify({ sources }));
  const aubeProfile = { FORGE_LAUNCHER_PROFILE: 'aube' };
  result = run(aubeProfile);
  assert.notEqual(result.status, 0, 'Aube requires its launch script');
  assert.match(result.stderr, /Missing Aube launcher script/);
  assert.equal(hash(sentinel), original);
  copyFileSync(join(project, 'scripts', 'aube.js'), join(scripts, 'aube.js'));
  writeCodex('Provenance D:\\ancienne-machine\\guide.json');
  result = run(aubeProfile);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /Local filesystem reference in Codex field origin_notes/);
  assert.equal(hash(sentinel), original);
  const privateCodexOutput = join(root, 'standalone-local-path');
  result = run({ FORGE_LAUNCHER_DIST: privateCodexOutput, FORGE_LAUNCHER_INCLUDE_CODEX: '1' });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /Local filesystem reference in Codex field origin_notes/);
  assert.ok(!readdirSync(root).includes('standalone-local-path'));
  writeCodex('Provenance docs/design/bestiary/bestiary.json');
  result = run(aubeProfile);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /AUBE_FRONTEND_READY/);
  const aubeIndex = readFileSync(join(dist, 'index.html'), 'utf8');
  assert.doesNotMatch(aubeIndex, /href="#multijoueur"|id="game-presentation-background"/);
  for (const script of ['desktop.js', 'aube.js']) {
    assert.equal(hash(join(dist, script)), hash(join(scripts, script)));
    assert.ok(aubeIndex.includes(`src="${assetReference(dist, script)}"`));
  }
  const contentScript = readFileSync(join(dist, 'content.js'), 'utf8').trim();
  const manifest = JSON.parse(contentScript.slice('window.FORGE_CODEX = '.length, -1));
  assert.equal(manifest.summary.creatureCount, 1);
  assert.equal(manifest.illustrationsWithheld, true);
  assert.ok(!readdirSync(dist).includes('assets'));
  assert.doesNotMatch(readFileSync(join(dist, 'styles.css'), 'utf8'), /assets\/aube\.png/);
  for (const file of Object.values(manifest.files)) {
    assert.ok(file.includes(hash(join(dist, file)).slice(0, 16)));
  }
  const creature = JSON.parse(readFileSync(join(dist, manifest.files.bestiaire), 'utf8')).creatures[0];
  assert.equal(creature.origin_notes, 'Provenance docs/design/bestiary/bestiary.json');
  assert.deepEqual(creature.plates, []);
  const page = JSON.parse(readFileSync(join(dist, manifest.files.guide), 'utf8')).guide[0];
  assert.equal(page.html, '<p>Guide</p>');
  assert.equal(page.sourceText, 'Carte');
  for (const name of ['styles.css', 'content.js', 'codex-core.js', 'app.js']) {
    assert.ok(aubeIndex.includes(assetReference(dist, name)));
  }
  assert.deepEqual(JSON.parse(readFileSync(join(dist, 'sources', 'manifest.json'), 'utf8')).sources, [
    sources[0],
    { ...sources[1], path: 'docs/design/guide.md' },
    { ...sources[2], path: 'external-source/assets/aube.png', destination: null, distribution_status: 'withheld' },
  ]);
  const standaloneCodex = join(root, 'standalone-with-codex');
  result = run({ FORGE_LAUNCHER_DIST: standaloneCodex, FORGE_LAUNCHER_INCLUDE_CODEX: '1' });
  assert.equal(result.status, 0, result.stderr);
  const standaloneHeader = readFileSync(join(standaloneCodex, 'desktop.js'), 'utf8').split('\n', 1)[0];
  assert.match(standaloneHeader, /^window\.FORGE_CODEX = /);
  const privateManifest = JSON.parse(standaloneHeader.slice('window.FORGE_CODEX = '.length, -1));
  assert.ok(!readdirSync(standaloneCodex).includes('content.js'));
  assert.match(readFileSync(join(standaloneCodex, privateManifest.files.guide), 'utf8'), /assets\/guide\/fixture\.png/);
  assert.deepEqual(JSON.parse(readFileSync(join(standaloneCodex, privateManifest.files.bestiaire), 'utf8')).creatures[0].plates,
    [{ image: 'fixture.png' }]);
  assert.equal(readFileSync(join(standaloneCodex, 'assets', 'bestiary', 'fixture.png'), 'utf8'), 'local fixture');
  const standaloneCodexIndex = readFileSync(join(standaloneCodex, 'index.html'), 'utf8');
  assert.ok(standaloneCodexIndex.includes(`src="${assetReference(standaloneCodex, 'desktop.js')}"`));
  assert.notEqual(assetReference(standaloneCodex, 'desktop.js'), assetReference(output, 'desktop.js'));

  const previousDesktop = assetReference(dist, 'desktop.js');
  const retainedVersions = ['styles.css', 'app.js', 'aube.js', 'content.js'].map(name => assetReference(dist, name));
  writeFileSync(join(scripts, 'desktop.js'), '\n// Launcher bridge update fixture\n', { flag: 'a' });
  result = run(aubeProfile);
  assert.equal(result.status, 0, result.stderr);
  const updatedIndex = readFileSync(join(dist, 'index.html'), 'utf8');
  assert.ok(updatedIndex.includes(`src="${assetReference(dist, 'desktop.js')}"`));
  assert.ok(!updatedIndex.includes(previousDesktop), 'Updating the bridge changes its cache key');
  for (const reference of retainedVersions) assert.ok(updatedIndex.includes(reference));
  console.log('PASS standalone isolation and Aube frontend composition');
} finally {
  if (linkCreated) {
    assert.ok(lstatSync(link).isSymbolicLink());
    if (process.platform === 'win32') rmdirSync(link);
    else unlinkSync(link);
  }
  // Only the verified fresh fixture is removed; no junction remains beneath it.
  const metadata = lstatSync(fixture);
  assert.ok(metadata.isDirectory() && !metadata.isSymbolicLink());
  assert.equal(realpathSync(fixture), checkedFixture);
  assert.equal(dirname(checkedFixture), tempBase);
  rmSync(checkedFixture, { recursive: true });
}
