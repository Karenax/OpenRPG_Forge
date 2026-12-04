import { createHash } from 'node:crypto';
import {
  copyFileSync,
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { dirname, isAbsolute, join, parse, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadCodexModule, splitCodexContent, withoutCodexIllustrations } from './split-codex-content.mjs';

const project = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const checkout = resolve(project, '..', '..');
const workspace = resolve(checkout, '..');
const source = resolve(process.env.FORGE_AUBE_SOURCE || join(project, 'canonical-ui'));
const profile = process.env.FORGE_LAUNCHER_PROFILE || 'aube';
const includeCodex = profile === 'standalone' && process.env.FORGE_LAUNCHER_INCLUDE_CODEX === '1';
if (!['aube', 'standalone'].includes(profile)) throw new Error(`Unknown launcher profile: ${profile}`);
const sha256 = value => createHash('sha256').update(value).digest('hex');

function versionAssetReferences(index, assets) {
  for (const [name, bytes] of Object.entries(assets)) {
    const reference = new RegExp(`(src|href)="${name.replace('.', '\\.')}(?:\\?[^\"]*)?"`, 'g');
    if (index.match(reference)?.length !== 1) throw new Error(`Expected one launcher reference to ${name}`);
    const version = sha256(bytes).slice(0, 16);
    index = index.replace(reference, `$1="${name}?v=${version}"`);
  }
  return index;
}

function readPortableContent() {
  const content = readFileSync(join(source, 'content.js'), 'utf8');
  const prefix = 'window.FORGE_CONTENT = ';
  const script = content.trim();
  if (!script.startsWith(prefix) || !script.endsWith(';')) throw new Error('Unrecognized Codex content format');
  const localReference = /(?<![\w/])(?:[a-z]:[/\\]|file:\/|\\\\[^\\\s]+\\)/i;
  return JSON.parse(script.slice(prefix.length, -1), (field, value) => {
    if (typeof value === 'string' && localReference.test(value)) {
      throw new Error(`Local filesystem reference in Codex field ${field}`);
    }
    return value;
  });
}

function normalizedAbsolute(value, label) {
  if (!value || !isAbsolute(value) || value.split(/[\\/]/).some(part => part === '.' || part === '..')) {
    throw new Error(`${label} must be an absolute normalized path`);
  }
  return resolve(value);
}

function contains(root, path) {
  const nested = relative(root, path);
  return nested === '' || (nested !== '..' && !nested.startsWith(`..${sep}`) && !isAbsolute(nested));
}

function requireOrdinaryDirectory(path) {
  const root = parse(path).root;
  let current = root;
  for (const part of path.slice(root.length).split(sep).filter(Boolean)) {
    current = join(current, part);
    const metadata = lstatSync(current);
    if (metadata.isSymbolicLink() || !metadata.isDirectory()) {
      throw new Error(`Temporary frontend root contains a link or non-directory: ${current}`);
    }
  }
}

let output;
if (profile === 'standalone') {
  const tempRoot = process.env.FORGE_LAUNCHER_TEMP_ROOT
    ? normalizedAbsolute(process.env.FORGE_LAUNCHER_TEMP_ROOT, 'FORGE_LAUNCHER_TEMP_ROOT')
    : resolve(workspace, '.build', 'tmp');
  output = normalizedAbsolute(process.env.FORGE_LAUNCHER_DIST, 'FORGE_LAUNCHER_DIST');
  const sharedTemp = tempRoot === resolve(checkout, '.build', 'tmp');
  if ((!sharedTemp && (contains(checkout, tempRoot) || contains(tempRoot, checkout))) || relative(tempRoot, dirname(output)) !== '') {
    throw new Error('Standalone frontend must be a direct child of a temporary root outside the checkout');
  }
  requireOrdinaryDirectory(tempRoot);
  if (existsSync(output)) throw new Error('Standalone frontend output already exists');
} else {
  if (process.env.FORGE_LAUNCHER_DIST || process.env.FORGE_LAUNCHER_TEMP_ROOT) {
    throw new Error('Standalone output overrides cannot be used for the Aube profile');
  }
  output = resolve(project, 'dist');
  if (relative(project, output) !== 'dist' || contains(output, source)
      || (existsSync(output) && lstatSync(output).isSymbolicLink())) {
    throw new Error('Unsafe frontend output path');
  }
}
for (const name of profile === 'aube'
  ? ['index.html', 'styles.css', 'content.js', 'codex-core.js', 'app.js', 'assets',
    'sources/bestiary-research.md', 'sources/manifest.json']
  : ['index.html', 'styles.css']) {
  if (!existsSync(join(source, name))) throw new Error(`Missing Aube source: ${name}`);
}
const sourceHtml = readFileSync(join(source, 'index.html'), 'utf8');
if (!sourceHtml.includes('<title>OpenRPG Forge — L’Aube des royaumes</title>')) {
  throw new Error('The source is not the Aube launcher shown on port 8848');
}
if (!sourceHtml.includes('</head>')) throw new Error('The Aube HTML head is incomplete');
const content = profile === 'aube' || includeCodex ? readPortableContent() : null;
const codexAssets = content
  ? splitCodexContent(profile === 'aube' ? withoutCodexIllustrations(content) : content,
      loadCodexModule(join(source, 'codex-core.js')))
  : {};

if (profile === 'standalone') {
  // Derive the game shell from the existing Aube layout and controls, while
  // excluding Aube-specific content, artwork, and scripts from the output.
  const replaceOnce = (text, from, to) => {
    if (text.split(from).length !== 2) throw new Error(`Launcher template marker changed: ${from}`);
    return text.replace(from, to);
  };
  let index = replaceOnce(sourceHtml.replaceAll('\r\n', '\n'), '<html lang="fr">', '<html lang="fr" data-forge-launcher="standalone">');
  index = replaceOnce(index, '<title>OpenRPG Forge — L’Aube des royaumes</title>', '<title>Jeu</title>');
  index = replaceOnce(index,
    '  <script defer src="content.js?v=5"></script>\n  <script defer src="codex-core.js?v=3"></script>\n  <script defer src="app.js?v=4"></script>',
    '  <script defer src="desktop.js"></script>');
  index = replaceOnce(index,
    '  <div class="landscape" aria-hidden="true"></div>\n  <div class="light-haze" aria-hidden="true"></div>\n',
    '  <div id="game-presentation-background" aria-hidden="true" hidden><img id="game-presentation-background-image" alt=""></div>\n');
  index = replaceOnce(index,
    '<a href="#accueil" class="brand" aria-label="OpenRPG Forge — Accueil"><span class="emblem" aria-hidden="true">✧</span><span>OPENRPG<small>FORGE</small></span></a>',
    '<a href="#accueil" class="brand" aria-label="Accueil"><span id="launcher-brand">Jeu</span></a>');
  index = replaceOnce(index,
    '<a href="#accueil">Accueil</a><a href="#aventures">Jouer</a><a href="#guide">Guide du joueur</a><a href="#bestiaire">Bestiaire</a><a href="#reglages">Réglages</a>',
    '<a href="#accueil">Accueil</a><a href="#aventures">Jouer</a><a href="#multijoueur" hidden>Multijoueur</a><a href="#reglages">Réglages</a>');
  index = replaceOnce(index, '    <button id="motion" class="quiet-button" aria-pressed="false">Fond animé</button>\n', '');
  index = replaceOnce(index, '<main id="main" tabindex="-1"></main>',
    '<main id="main" tabindex="-1"><section class="utility"><h1>Votre jeu</h1><p role="status">Vérification du jeu installé…</p></section></main>');
  index = replaceOnce(index,
    '<footer class="site-footer"><span>OPENRPG FORGE <b>·</b> L’AUBE DES ROYAUMES</span><span>Interface exploratoire · documentation de conception</span><a href="#a-propos">Sources et limites</a></footer>',
    '<footer class="site-footer"><span id="launcher-footer">Jeu</span></footer>');
  index = replaceOnce(index,
    '<noscript><p class="notice">Activez JavaScript pour consulter les fiches et utiliser la recherche locale.</p></noscript>',
    '<noscript><p class="notice">Activez JavaScript pour ouvrir le jeu.</p></noscript>');
  const originalStyles = readFileSync(join(source, 'styles.css'), 'utf8');
  const styles = replaceOnce(originalStyles, "url('assets/aube.png') center/cover", '#10201d');
  if (/L’Aube des royaumes|L’AUBE DES ROYAUMES|assets\/aube\.png|content\.js/.test(index + styles)) {
    throw new Error('Standalone shell contains Aube content');
  }
  const desktop = readFileSync(join(project, 'scripts/desktop.js'), 'utf8');
  const codex = includeCodex
    ? [codexAssets['content.js'], ...['codex-core.js', 'app.js'].map(name => readFileSync(join(source, name), 'utf8'))].join('\n')
    : '';
  if (includeCodex) {
    index = replaceOnce(index, '<a href="#reglages">Réglages</a>',
      '<a href="#guide" hidden>Guide du joueur</a><a href="#bestiaire" hidden>Bestiaire</a><a href="#reglages">Réglages</a>');
  }
  const assets = { 'styles.css': styles, 'desktop.js': codex + '\n' + desktop };
  index = versionAssetReferences(index, assets);
  // Create only a fresh directory and fresh files; never remove or overwrite
  // a prior build, even when the caller accidentally repeats the same path.
  mkdirSync(output);
  writeFileSync(join(output, 'index.html'), index, { flag: 'wx' });
  for (const [name, bytes] of Object.entries(assets)) writeFileSync(join(output, name), bytes, { flag: 'wx' });
  if (includeCodex) {
    for (const [name, json] of Object.entries(codexAssets)) {
      if (name.endsWith('.json')) writeFileSync(join(output, name), json, { flag: 'wx' });
    }
    mkdirSync(join(output, 'assets'));
    for (const type of ['guide', 'bestiary']) cpSync(join(source, 'assets', type), join(output, 'assets', type), {recursive: true});
  }
  console.log(`STANDALONE_FRONTEND_READY output=${output}`);
} else {
for (const name of ['desktop.js', 'aube.js']) {
  if (!existsSync(join(project, 'scripts', name))) throw new Error(`Missing Aube launcher script: ${name}`);
}
const manifest = JSON.parse(readFileSync(join(source, 'sources/manifest.json'), 'utf8'));
for (const entry of manifest.sources) {
  const value = String(entry.path).replaceAll('\\', '/');
  if (/^(?:[a-z]:|\/|file:)/i.test(value)) {
    const root = value.indexOf('/docs/design/');
    entry.path = root >= 0
      ? value.slice(root + 1)
      : `external-source/${entry.destination ?? value.split('/').at(-1)}`;
  } else {
    entry.path = value;
  }
  if (entry.destination?.startsWith('assets/')) {
    entry.destination = null;
    entry.distribution_status = 'withheld';
  }
}
const aubeBackground = ",url('assets/aube.png') center/cover";
const sourceStyles = readFileSync(join(source, 'styles.css'), 'utf8');
if (sourceStyles.split(aubeBackground).length !== 2) throw new Error('Unrecognized Aube background');
const styles = sourceStyles.replace(aubeBackground, '');
const assets = {
  'styles.css': styles,
  'content.js': codexAssets['content.js'],
  'codex-core.js': readFileSync(join(source, 'codex-core.js')),
  'app.js': readFileSync(join(source, 'app.js')),
  'desktop.js': readFileSync(join(project, 'scripts', 'desktop.js')),
  'aube.js': readFileSync(join(project, 'scripts', 'aube.js')),
};
const index = versionAssetReferences(sourceHtml.replace('</head>',
  '  <script defer src="desktop.js"></script>\n  <script defer src="aube.js"></script>\n</head>'), assets);
rmSync(output, { recursive: true, force: true });
mkdirSync(output, { recursive: true });
writeFileSync(join(output, 'index.html'), index);
for (const [name, payload] of Object.entries({ ...codexAssets, ...assets })) writeFileSync(join(output, name), payload);
mkdirSync(join(output, 'sources'));
copyFileSync(join(source, 'sources/bestiary-research.md'), join(output, 'sources/bestiary-research.md'));
writeFileSync(join(output, 'sources/manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);

const sourceHash = sha256(sourceHtml);
console.log('AUBE_FRONTEND_READY source_html_sha256=' + sourceHash + ' illustrations=withheld');
}
