import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createContext, runInContext } from 'node:vm';

const source = process.argv[2]
  ? resolve(process.argv[2])
  : fileURLToPath(new URL('../canonical-ui/', import.meta.url));
const index = readFileSync(resolve(source, 'index.html'), 'utf8');
const publicSite = index.includes('data-forge-launcher="public"');
const directPages = index.includes('data-codex-pages="1"');

const flush = () => new Promise(setImmediate);

function openPage(hash, saved, beforeFetch = () => {}) {
  const windowEvents = {};
  const mainEvents = {};
  const classList = { toggle() {}, add() {}, remove() {} };
  const main = {
    classList,
    addEventListener(name, callback) { mainEvents[name] = callback; },
    focus() {},
    querySelector() { return null; },
  };
  const controls = {
    main,
    announcer: {},
    motion: { addEventListener() {}, setAttribute() {} },
    font: { value: '120' },
    ambient: { checked: false },
    'settings-status': {},
    'result-count': {},
    'codex-content': {},
    'clear-search': {},
  };
  const document = {
    body: { classList },
    documentElement: { dataset: publicSite ? { forgeLauncher: 'public', codexPages: directPages ? '1' : undefined } : {}, classList },
    addEventListener() {},
    getElementById(id) { return controls[id] || null; },
    querySelector(selector) {
      if (selector === '.local-navigation') return null;
      return { addEventListener() {}, scrollIntoView() {} };
    },
    querySelectorAll() { return []; },
  };
  const location = { hash };
  const window = {
    addEventListener(name, callback) { windowEvents[name] = callback; },
    scrollTo() {},
  };
  const requests = [];
  const part = file => JSON.parse(readFileSync(resolve(source, file), 'utf8'));
  const localStorage = {
    getItem() { return saved; },
    setItem(_key, value) { saved = value; },
  };
  // The VM exercises navigation, not custom element lifecycles or canvas.
  const customElements = { define() {} };
  const context = createContext({
    window, document, location, localStorage, customElements, HTMLElement: class {},
    URLSearchParams, clearTimeout, setTimeout,
    history: { replaceState(_state, _title, url) { location.hash = url; } },
    console: { warn() {} },
    async fetch(file) {
      assert.match(file, /^codex-(guide|bestiaire)\.[a-f\d]{16}\.json$/);
      requests.push(file);
      await beforeFetch(file);
      return { ok: true, json: async () => part(file) };
    },
    matchMedia() { return { matches: false, addEventListener() {} }; },
  });
  for (const script of ['content.js', 'codex-core.js']) {
    const filename = resolve(source, script);
    runInContext(readFileSync(filename, 'utf8'), context, { filename });
  }
  const core = window.ForgeCodex;
  let projections = 0;
  window.ForgeCodex = { ...core, publicCreature(creature) {
    projections++;
    return core.publicCreature(creature);
  } };
  const app = resolve(source, 'app.js');
  runInContext(readFileSync(app, 'utf8'), context, { filename: app });
  return {
    main,
    submit() { mainEvents.submit({ target: { id: 'settings' }, preventDefault() {} }); },
    navigate(next) { location.hash = next; windowEvents.hashchange(); return flush(); },
    typeSearch(value) {
      mainEvents.input({ target: { id: 'codex-search', value } });
      return new Promise(resolve => setTimeout(resolve, 150));
    },
    retry() { mainEvents.click({ target: { closest() { return { id: 'retry-codex' }; } } }); return flush(); },
    result: () => controls['settings-status'].textContent,
    saved: () => saved,
    projections: () => projections,
    count: () => controls['result-count'].textContent,
    listing: () => controls['codex-content'].innerHTML,
    data: window.FORGE_CONTENT || Object.assign({}, ...Object.values(window.FORGE_CODEX.files).map(part)),
    split: Boolean(window.FORGE_CODEX),
    textOnly: Boolean(window.FORGE_CODEX?.illustrationsWithheld),
    requests,
  };
}

const reader = openPage('#bestiaire', null);
await flush();
if (reader.split) assert.deepEqual(reader.requests.map(file => file.split('.')[0]), ['codex-bestiaire']);
assert.equal(reader.projections(), 0, 'Browsing the bestiary defers search indexing');
await reader.navigate('#bestiaire?g=Orcs&q=orc');
assert.equal(reader.count(), '3 résultat(s)');
const indexed = reader.projections();
assert.equal(indexed, 3, 'Only the filtered family needs indexing');
await reader.navigate('#bestiaire?g=Orcs&q=orcs');
assert.equal(reader.projections(), indexed, 'Warm queries reuse their search text');
await reader.navigate('#bestiaire?g=Orcs&q=zzzaucunerègle');
assert.equal(reader.count(), '0 résultat(s)');
await reader.navigate('#bestiaire?q=' + 'x'.repeat(181));
assert.ok(reader.main.innerHTML.includes('value="' + 'x'.repeat(180) + '"'));
assert.ok(!reader.main.innerHTML.includes('x'.repeat(181)));
assert.match(reader.main.innerHTML, /<h1>Résultats de recherche<\/h1>/);
const searchLimit = 'Recherche limitée à 180 caractères';
assert.equal(reader.count(), '0 résultat(s) · ' + searchLimit);
await reader.typeSearch('orc');
assert.equal(reader.count(), '3 résultat(s)');
await reader.typeSearch('x'.repeat(180));
assert.equal(reader.count(), '0 résultat(s) · ' + searchLimit);
assert.match(reader.listing(), /<h1>Résultats de recherche<\/h1>/);

const paged = openPage('#bestiaire?q=de', null);
await flush();
const creatureLinks = html => Array.from(
  html.matchAll(/class="article-card creature-card" href="([^"]+)"/g),
  match => match[1].split('?')[0],
);
const firstPage = paged.main.innerHTML;
assert.match(firstPage, /Page 1 sur [2-9]\d* · \d+ entrées/);
const nextPage = firstPage.match(/href="([^"]+)">Page suivante →<\/a>/)?.[1];
assert.match(nextPage, /^#bestiaire\?q=de&p=2$/);
const firstPageLinks = creatureLinks(firstPage);
assert.equal(firstPageLinks.length, 18);
await paged.navigate(nextPage);
const secondPage = paged.main.innerHTML;
assert.match(secondPage, /Page 2 sur [2-9]\d* · \d+ entrées/);
assert.match(secondPage, /href="#bestiaire\?q=de&p=1">← Page précédente<\/a>/);
const secondPageLinks = creatureLinks(secondPage);
assert.ok(secondPageLinks.length > 0);
assert.ok(secondPageLinks.every(link => !firstPageLinks.includes(link)));
await paged.typeSearch('orc');
assert.equal(paged.main.innerHTML, secondPage, 'Live typing leaves the search field mounted');
assert.equal(paged.count(), '3 résultat(s)');
assert.equal(creatureLinks(paged.listing()).length, 3);
assert.doesNotMatch(paged.listing(), /class="pagination"/);

const creature = reader.data.creatures[0];
assert.ok(creature);
await reader.navigate('#bestiaire/' + encodeURIComponent(creature.creature_id));
assert.match(reader.main.innerHTML, /id="creature-body"/);
if (reader.textOnly) {
  assert.match(reader.main.innerHTML, /Illustration non diffusée/);
  assert.doesNotMatch(reader.main.innerHTML, /assets\/bestiary\//);
  assert.ok(reader.data.guide.every(page => !page.html.includes('src="assets/guide/')));
}
if (directPages) assert.ok(reader.main.innerHTML.includes(`href="bestiaire/${creature.creature_id}/"`));
await reader.navigate('#bestiaire/' + encodeURIComponent(creature.creature_id) + '?tab=savoir');
assert.match(reader.main.innerHTML, /class="spoilers"/);
const guide = reader.data.guide.find(page => page.skillId);
assert.ok(guide);
await reader.navigate('#guide/' + encodeURIComponent(guide.id));
assert.ok(reader.main.innerHTML.includes(guide.displayTitle), 'Copied guide links reach their articles');
if (reader.split) {
  assert.deepEqual(reader.requests.map(file => file.split('.')[0]), ['codex-bestiaire', 'codex-guide']);
  const entry = openPage(publicSite ? '#a-propos' : '#accueil', null);
  await flush();
  assert.equal(entry.requests.length, 0, 'Non-reading routes open without a corpus request');
  let releaseGuide;
  const delayedGuide = new Promise(resolve => { releaseGuide = resolve; });
  const slow = openPage('#guide', null, file => file.startsWith('codex-guide.') ? delayedGuide : undefined);
  assert.match(slow.main.innerHTML, /aria-busy="true"/);
  await slow.navigate('#bestiaire');
  assert.match(slow.main.innerHTML, /id="threat-filter"/);
  releaseGuide();
  await flush();
  assert.match(slow.main.innerHTML, /id="threat-filter"/, 'A late guide response cannot replace the bestiary');
  let failed = false;
  const failedOnce = openPage('#bestiaire', null, () => {
    if (!failed) { failed = true; throw new Error('test fetch failure'); }
  });
  await flush();
  assert.match(failedOnce.main.innerHTML, /role="alert"/);
  await failedOnce.retry();
  assert.match(failedOnce.main.innerHTML, /id="threat-filter"/);
  assert.equal(failedOnce.requests.length, 2);
}
if (publicSite) {
  assert.match(reader.main.innerHTML, /href="\.\.\/">Le projet<\/a>/);
  if (directPages) {
    assert.ok(reader.main.innerHTML.includes(`href="guide/${guide.id}/"`));
    const appendix = reader.data.guide.find(page => page.group === 'Annexes techniques');
    await reader.navigate(`#guide/${appendix.id}`);
    assert.ok(reader.main.innerHTML.includes(appendix.displayTitle || appendix.title));
    assert.doesNotMatch(reader.main.innerHTML, /Lien direct vers la fiche/);
    assert.match(index, /href="fiches\/">Consulter les fiches sans JavaScript/);
  }
  await reader.navigate('#multijoueur');
  assert.doesNotMatch(reader.main.innerHTML, /ouvrez le launcher d’un jeu/);
  await reader.navigate('#a-propos');
  assert.match(reader.main.innerHTML, /édition sans illustrations/);
  assert.match(reader.main.innerHTML, /href="sources\/manifest\.json"/);
  console.log('PASS public Codex routes, lazy search and source links');
  process.exit(0);
}

const old = JSON.stringify({ font: 110, motion: true, vsync: true, quality: 'High', resolution: '1920×1080' });
assert.doesNotMatch(index, /href="#multijoueur"/);
const aube = openPage('#reglages', old);
assert.match(aube.main.innerHTML, /id="font" name="font"/);
assert.match(aube.main.innerHTML, /value="110" selected/);
assert.match(aube.main.innerHTML, /id="ambient"/);
assert.doesNotMatch(aube.main.innerHTML, /id="(?:vsync|quality|resolution)"/);
aube.submit();
assert.deepEqual(JSON.parse(aube.saved()), { ...JSON.parse(old), font: 120, motion: false });
assert.equal(aube.result(), 'Préférences enregistrées.');
assert.match(openPage('#reglages', aube.saved()).main.innerHTML, /value="120" selected/);
await aube.navigate('#multijoueur');
assert.match(aube.main.innerHTML, /ouvrez le launcher d’un jeu/);
assert.match(aube.main.innerHTML, /href="#guide/);
await aube.navigate('#accueil');
assert.doesNotMatch(aube.main.innerHTML, /href="#multijoueur"/);
console.log('PASS Aube preferences round-trip and legacy coop route');

const packagedScript = resolve(source, 'aube.js');
const launchScript = existsSync(packagedScript) ? packagedScript : fileURLToPath(new URL('./aube.js', import.meta.url));
function control(tag, text = '', className = '') {
  return {
    tag, textContent: text, className, children: [], attrs: {}, events: {}, isConnected: true, selectedIndex: 0,
    append(child) { this.children.push(child); },
    replaceChildren() { this.children = []; },
    setAttribute(name, value) { this.attrs[name] = value; },
    addEventListener(name, callback) { this.events[name] = callback; },
  };
}
function descendants(node) {
  return node.children.flatMap(child => [child, ...descendants(child)]);
}
const launchButton = { disabled: false, isConnected: true };
const launchStatus = { isConnected: true };
const announcer = {};
const refreshButton = control('button');
const moduleList = control('div');
const panelControls = {
  '#launch-tidewater': launchButton,
  '#launch-tidewater-status': launchStatus,
  '#installed-modules': moduleList,
  '#refresh-installed-modules': refreshButton,
};
const panel = { querySelector(selector) { return panelControls[selector]; } };
const clickHandlers = {};
const timers = [];
const processStates = [{ state: 'running' }, { state: 'exited', success: false }];
let reply = { kind: 'launch-started', process_id: 3, launch_id: 17 };
let installedGame = { kind: 'rejected' };
let inventoryError;
const diagnostics = [];
let issued;
const bridge = {
  main: {
    querySelector() { return panel; },
    querySelectorAll() { return [launchButton, ...descendants(moduleList).filter(node => node.className.includes('launch-module'))]; },
    addEventListener(name, callback) { clickHandlers[name] = callback; },
  },
  statusText: announcer,
  appendText(parent, tag, text, className) { const child = control(tag, text, className); parent.append(child); return child; },
  canLaunchZone(zone, resume) { return zone.pending_resume !== null && zone.resume.status === (resume ? 'ready' : 'absent'); },
  resumeDescription(zone) { return zone.resume.status === 'ready' ? 'Une sauvegarde existe.' : ''; },
  async invoke(_command, { command }) {
    if (command.kind === 'snapshot') return { kind: 'snapshot', runtime_connected: true };
    if (command.kind === 'game-view') return installedGame;
    if (command.kind === 'list-modules') {
      if (inventoryError) throw inventoryError;
      return { kind: 'modules', modules: [], rejected: [] };
    }
    issued = command;
    if (command.kind === 'request-launch') assert.equal(launchStatus.textContent, 'Ouverture de l’île…');
    return reply;
  },
  async readGameStatus(id) {
    assert.equal(id, 17);
    return processStates.shift();
  },
};
const gamePage = createContext({
  window: { ForgeDesktop: bridge, addEventListener() {} },
  document: {
    querySelector() { return null; },
    createElement(tag) { return control(tag); },
    getElementById() { return launchStatus; },
  },
  location: { hash: '#aventures' },
  console: { warn(...args) { diagnostics.push(args); } },
  queueMicrotask,
  setTimeout(callback) { timers.push(callback); },
});
runInContext(readFileSync(launchScript, 'utf8'), gamePage, { filename: launchScript });
await new Promise(setImmediate);
assert.equal(launchButton.disabled, false);
const click = (button = launchButton) => clickHandlers.click({ target: { closest() { return button; } } });
await click();
assert.equal(issued.kind, 'request-launch');
assert.equal(launchButton.disabled, true);
assert.match(announcer.textContent, /^Lancement demandé/);
await timers.shift()();
assert.equal(launchButton.disabled, true);
await timers.shift()();
assert.equal(launchButton.disabled, false);
assert.match(launchStatus.textContent, /s’est arrêté avec une erreur/);
reply = { kind: 'launch-blocked', reason: 'Paquet de jeu indisponible.' };
await click();
assert.equal(launchButton.disabled, false);
assert.equal(announcer.textContent, reply.reason);
assert.equal(timers.length, 0);
console.log('PASS Aube waits for the tracked launch and reports startup or process errors');

inventoryError = new Error('os error 2');
await refreshButton.events.click();
await new Promise(setImmediate);
assert.equal(moduleList.children[0].textContent, 'Impossible de charger les modules. Vérifiez l’installation, puis sélectionnez Actualiser les modules.');
assert.equal(refreshButton.disabled, false);
assert.equal(diagnostics.at(-1)[1], inventoryError);
inventoryError = undefined;
console.log('PASS Aube module inventory failure offers retry without exposing technical details');

const saved = {module_id: 'module-1', area_id: 'area-1'};
const fresh = {module_id: 'module-1', area_id: 'area-2'};
const savedHash = 'c'.repeat(64);
installedGame = {kind: 'game-view', game: {modules: [{name: 'Tidewater', version: '1.0', zones: [
  {name: 'Village', selection: saved, pending_resume: false, resume: {status: 'ready', saved_hash: savedHash}},
  {name: 'Rivage', selection: fresh, pending_resume: false, resume: {status: 'absent'}},
]}]}};
await refreshButton.events.click();
await flush();
const moduleNodes = descendants(moduleList);
const launchCard = moduleNodes.find(node => node.className.includes('launch-module'));
const selectArea = moduleNodes.find(node => node.tag === 'select');
assert.equal(selectArea.children[0].textContent, 'Village');
assert.equal(launchCard.textContent, 'Reprendre');
assert.equal(launchCard.disabled, false);
await click(launchCard);
assert.equal(issued.kind, 'request-resume');
assert.equal(issued.resume.selection, saved);
assert.equal(issued.resume.saved_hash, savedHash);
selectArea.selectedIndex = 1;
selectArea.events.change();
assert.equal(launchCard.textContent, 'Lancer cette carte →');
await click(launchCard);
assert.equal(issued.kind, 'request-module-launch');
assert.equal(issued.selection, fresh);
console.log('PASS Aube offers the verified checkpoint and preserves normal launch for a fresh map');
