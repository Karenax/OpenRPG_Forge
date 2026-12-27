// Source palette regression checks, not a substitute for computed-style/visual QA.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
const css = await readFile(new URL('../apps/forge_studio/src/authoring_gold.css', import.meta.url), 'utf8');
const importCss = await readFile(new URL('../apps/forge_studio/src/asset_import.css', import.meta.url), 'utf8');
const libraryCss = await readFile(new URL('../apps/forge_studio/src/asset_library.css', import.meta.url), 'utf8');
// Measure the normal author palette. Forced-colour rules use OS colours whose
// actual RGB values must be checked in that environment, not treated as active
// overrides on the ordinary palette. Keep responsive rules as before.
function sourceRules(source) {
  source = source.replace(/\/\*[\s\S]*?\*\//g, '');
  const result = [];
  let start = 0;
  while (start < source.length) {
    const opening = source.indexOf('{', start);
    if (opening < 0) break;
    let depth = 1, end = opening + 1, quote = '';
    for (; end < source.length && depth; end++) {
      const character = source[end];
      if (quote) {
        if (character === '\\') end++;
        else if (character === quote) quote = '';
      } else if (character === '"' || character === "'") quote = character;
      else if (character === '{') depth++;
      else if (character === '}') depth--;
    }
    assert.equal(depth, 0, 'Unclosed CSS rule');
    const selector = source.slice(start, opening).trim();
    const body = source.slice(opening + 1, end - 1);
    if (/^@media\b/.test(selector)) {
      if (!/\(\s*forced-colors\s*:\s*active\s*\)/.test(selector)) result.push(...sourceRules(body));
    } else if (!selector.startsWith('@')) result.push([undefined, selector, body]);
    start = end;
  }
  return result;
}
const rules = sourceRules(`${css}\n${importCss}\n${libraryCss}`);
function selectorsIn(value) {
  let depth = 0, start = 0;
  const selectors = [];
  for (let index = 0; index < value.length; index++) {
    if ('(['.includes(value[index])) depth++;
    if (')]'.includes(value[index])) depth--;
    if (value[index] === ',' && depth === 0) {
      selectors.push(value.slice(start, index).trim());
      start = index + 1;
    }
  }
  selectors.push(value.slice(start).trim());
  return selectors;
}
function declarations(selector) {
  const matches = rules.filter(([,selectors]) => selectorsIn(selectors).includes(selector));
  assert.ok(matches.length, `Missing explicit state: ${selector}`);
  // Later responsive rules may change only padding, not the background/color.
  const properties = new Map();
  for (const [, , body] of matches) for (const declaration of body.split(';')) {
    const colon = declaration.indexOf(':');
    if (colon > 0) properties.set(declaration.slice(0,colon).trim(),declaration.slice(colon+1).trim());
  }
  return [...properties].map(([name,value])=>`${name}:${value}`).join(';');
}
function propertiesOf(value) {
  return new Map(value.split(';').filter(Boolean).map(declaration => {
    const colon = declaration.indexOf(':');
    return [declaration.slice(0, colon).trim(), declaration.slice(colon + 1).trim()];
  }));
}
const palette = propertiesOf(declarations(':root') + ';' + declarations('.authoring-shell'));
function resolveValue(value, tokens = palette, trail = []) {
  assert.equal(typeof value, 'string', 'Missing required CSS colour');
  return value.replace(/var\(\s*(--[\w-]+)\s*(?:,\s*([^()]+))?\)/g, (_, name, fallback) => {
    assert.ok(!trail.includes(name), `Cyclic CSS token: ${[...trail, name].join(' -> ')}`);
    const next = tokens.get(name) ?? fallback;
    assert.notEqual(next, undefined, `Unresolved CSS token: ${name}`);
    return resolveValue(next, tokens, [...trail, name]);
  });
}
function resolvedDeclarations(selector) {
  return resolveValue(declarations(selector));
}
function colour(selector, property = 'color') {
  return resolveValue(propertiesOf(declarations(selector)).get(property));
}
function backgroundStops(selector) {
  const background = colour(selector, 'background');
  if (/^#[\da-f]{3}(?:[\da-f]{3})?$/i.test(background)) return [background];
  assert.match(background, /^linear-gradient\(/, `Expected an opaque solid or gradient: ${selector}`);
  const stops = background.match(/#[\da-f]+/gi);
  assert.ok(stops?.length === 2, `Expected two opaque gradient stops: ${selector}`);
  for (const stop of stops) luminance(stop);
  return stops;
}

test('CSS token aliases and fallbacks resolve without accepting missing or cyclic colours', () => {
  const tokens = new Map([['--paper', '#fffcf5'], ['--panel', 'var(--paper)'], ['--a', 'var(--b)'], ['--b', 'var(--a)']]);
  assert.equal(resolveValue('var(--panel)', tokens), '#fffcf5');
  assert.equal(resolveValue('var(--absent, #245572)', tokens), '#245572');
  assert.throws(() => resolveValue('var(--missing)', tokens), /Unresolved CSS token/);
  assert.throws(() => resolveValue('var(--a)', tokens), /Cyclic CSS token/);
  assert.deepEqual(selectorsIn('.a:is(.b,.c), .d:not(.e,.f)'), ['.a:is(.b,.c)', '.d:not(.e,.f)']);
  assert.deepEqual(sourceRules('.a{color:#fff}@media(forced-colors:active){.a{color:CanvasText}}@media(max-width:700px){.b{color:#000}}').map(([,selector])=>selector), ['.a', '.b']);
});

for (const [textSelector, surfaceSelector] of [
  ['.atelier-secondary-body p', '.atelier-secondary-body > :is(aside,section)'],
  ['.atelier-transform-inspector output', '.atelier-secondary-body > :is(aside,section)'],
  ['.atelier-secondary-body label', '.atelier-secondary-body > :is(aside,section)'],
  ['.atelier-eyebrow', '.atelier-secondary-body > :is(aside,section)'],
  ['.forge-project-card > span', '.forge-project-card'],
  ['.gold-asset-cards small', '.authoring-tools .gold-asset-cards button'],
  ['.gold-asset-cards small', '.authoring-tools .gold-asset-cards button[aria-pressed="true"]'],
  ['.atelier-detached-assets small', '.authoring-shell button'],
  ['.atelier-topic-grid small', '.authoring-shell button'],
  ['.atelier-secondary-body button[aria-pressed="true"] small', '.atelier-secondary-body button[aria-pressed="true"]'],
]) {
  test(`secondary text >= 4.5:1: ${textSelector} on ${surfaceSelector}`, () => {
    const foreground=colour(textSelector);
    const stops=backgroundStops(surfaceSelector);
    assert.ok(foreground && stops.length);
    for(const stop of stops) assert.ok(contrast(foreground,stop)>=4.5, `${foreground} on ${stop}: ${contrast(foreground,stop).toFixed(2)}`);
  });
}

for (const selector of ['.forge-workspace-welcome > span', '.forge-workspace-welcome p']) {
  test(`welcome text >= 4.5:1 on opaque canvas base: ${selector}`, () => {
    assert.match(declarations('.authoring-canvas-wrap'), /#d9d7ca/);
    const foreground=declarations(selector).match(/(?:^|;)\s*color\s*:\s*(#[a-f0-9]+)/i)?.[1];
    assert.ok(foreground);
    assert.ok(contrast(foreground,'#d9d7ca')>=4.5);
  });
}
function luminance(hex) {
  let value = hex.slice(1);
  if(value.length === 3) value = [...value].map(c=>c+c).join('');
  assert.equal(value.length, 6, 'Only opaque RGB colors are covered');
  const rgb = [0,2,4].map(i=>parseInt(value.slice(i,i+2),16)/255)
    .map(c=>c<=0.04045?c/12.92:((c+0.055)/1.055)**2.4);
  return rgb[0]*0.2126+rgb[1]*0.7152+rgb[2]*0.0722;
}
function contrast(a,b) {
  const x=luminance(a), y=luminance(b);
  return (Math.max(x,y)+0.05)/(Math.min(x,y)+0.05);
}

test('import action text stays legible when hovered', () => {
  const idle = resolvedDeclarations('.asset-import-panel button');
  const hover = resolvedDeclarations('.authoring-shell .asset-import-panel button:hover:not(:disabled)');
  const foreground = (hover.match(/(?:^|;)color:(#[a-f0-9]+)(?:;|$)/i)
    ?? idle.match(/(?:^|;)color:(#[a-f0-9]+)(?:;|$)/i))?.[1];
  const backdrop = hover.match(/(?:^|;)background:(#[a-f0-9]+)(?:;|$)/i)?.[1];
  assert.ok(foreground && backdrop, 'Expected opaque colours for the hovered import action');
  assert.ok(contrast(foreground, backdrop) >= 4.5, `${foreground} on ${backdrop}`);
});

test('secondary text and gold grip contrast on light Studio surfaces', () => {
  const token = name => resolveValue(palette.get(name));
  const stops = backgroundStops('.authoring-shell .forge-panel-header');
  assert.match(declarations('.forge-panel-grip span'), /color:var\(--gold-ink\)/);
  for (const [ink, surfaces] of [
    [token('--muted'), [token('--well'), token('--panel')]],
    [token('--gold-ink'), [token('--panel'), ...stops]],
  ]) {
    assert.ok(ink && surfaces.every(Boolean));
    for (const surface of surfaces) {
      assert.ok(contrast(ink, surface) >= 4.5, `${ink} on ${surface}`);
    }
  }
});

// These explicit selectors are the current author overrides. The older checks
// below still cover the retained historical states; neither is a CSS cascade
// engine or a replacement for the candidate's computed-style inspection.
for (const selector of [
  '.authoring-shell button',
  '.authoring-shell .authoring-tools .authoring-primary',
  '.authoring-shell .authoring-tools .authoring-apply:not(:disabled)',
  '.authoring-shell .authoring-tools :is(.authoring-primary,.authoring-apply):hover:not(:disabled)',
  '.authoring-shell .authoring-tools .authoring-launch-game:not(:disabled)',
  '.authoring-shell .authoring-tools .authoring-launch-game:hover:not(:disabled)',
  '.authoring-shell .authoring-tools .gold-asset-cards button[aria-pressed="true"]',
  '.authoring-shell .authoring-tools .authoring-main-tabs button[aria-current="page"]',
  '.authoring-shell .authoring-tools .authoring-main-tabs button:hover:not(:disabled):not([aria-current="page"])',
  '.authoring-shell .authoring-tools .authoring-main-tabs button[aria-current="page"]:hover:not(:disabled)',
  '.authoring-shell .authoring-tools .atelier-object-workspaces button[aria-pressed="true"]',
  '.authoring-shell .authoring-tools :is(.gold-subtools,.managed-zone-tabs,.atelier-building-subjects,.forge-dock-menu) button:is([aria-pressed="true"],[aria-current="page"])',
  '.asset-library-search button[type="submit"]',
  '.asset-library-page .asset-library-search button[type="submit"]:hover:not(:disabled)',
  '.asset-import-list button[aria-pressed="true"]',
  '.authoring-shell .field-error',
  '.asset-error',
]) {
  test(`current author text >= 4.5:1: ${selector}`, () => {
    const foreground = colour(selector);
    for (const backdrop of backgroundStops(selector)) {
      assert.ok(contrast(foreground, backdrop) >= 4.5, `${foreground} on ${backdrop}`);
    }
  });
}
test('current author functional boundaries and focus >= 3:1 on paper and ivory', () => {
  for (const token of ['--studio-boundary', '--studio-action']) {
    const foreground = resolveValue(palette.get(token));
    for (const surface of ['--studio-surface', '--studio-paper', '--studio-selection-fill']) {
      const backdrop = resolveValue(palette.get(surface));
      assert.ok(contrast(foreground, backdrop) >= 3, `${token} on ${surface}`);
    }
  }
});
test('library and import inherit the author palette', () => {
  for (const selector of ['.asset-library-dialog', '.asset-import-dialog']) {
    const local = propertiesOf(declarations(selector));
    for (const name of local.keys()) {
      assert.ok(!name.startsWith('--studio-'), `${selector} duplicates ${name}`);
    }
  }
});
test('current author status and secondary text >= 4.5:1 on their light surfaces', () => {
  for (const token of ['--studio-ink', '--studio-ink-secondary', '--studio-bronze', '--studio-success', '--studio-error']) {
    const foreground = resolveValue(palette.get(token));
    for (const surface of ['--studio-surface', '--studio-paper']) {
      const backdrop = resolveValue(palette.get(surface));
      assert.ok(contrast(foreground, backdrop) >= 4.5, `${token} on ${surface}`);
    }
  }
});

test('dock keyboard focus contrasts with both dark dock endpoints',()=>{
  const foreground=declarations('.authoring-tools .authoring-main-tabs button:focus-visible').match(/outline-color\s*:\s*(#[a-f0-9]+)/i)?.[1];
  assert.ok(foreground);
  // Include a lighter bound for the translucent dock over its ivory workspace.
  for(const backdrop of ['#49483f','#282e2b','#66645b']) {
    assert.ok(contrast(foreground,backdrop)>=3, `${foreground} on ${backdrop}`);
  }
});
for(const selector of [
  '.authoring-shell .authoring-primary',
  '.authoring-shell .authoring-primary:hover:not(:disabled)',
  '.authoring-shell .authoring-apply:hover:not(:disabled)',
  '.authoring-shell .forge-workspaces button[aria-pressed="true"]',
  '.authoring-shell .forge-workspaces button[aria-pressed="true"]:hover:not(:disabled)',
  '.authoring-play-actions .authoring-play:not(:disabled)',
  '.authoring-shell .authoring-play-actions .authoring-play:hover:not(:disabled)',
]) {
  test(`opaque gradient text >= 4.5:1: ${selector}`,()=>{
    const rule=declarations(selector);
    const foreground=rule.match(/(?:^|;)\s*color\s*:\s*(#[a-f0-9]+)/i)?.[1];
    const stops=rule.match(/(?:^|;)\s*background\s*:\s*linear-gradient\(([^)]+)\)/)?.[1].match(/#[a-f0-9]+/gi);
    assert.ok(foreground && stops?.length===2, 'Expected an explicit opaque two-stop gradient');
    for(const stop of stops) assert.ok(contrast(foreground,stop)>=4.5, `${foreground} on ${stop}: ${contrast(foreground,stop).toFixed(2)}`);
  });
}

test('current tabs and selected rows retain a marker with shadows disabled', () => {
  for (const name of ['authoring-main-tabs', 'forge-document-tabs']) {
    const selector = `.authoring-shell .authoring-tools .${name} button[aria-current="page"]`;
    assert.equal(propertyValueForMarker(selector, 'border-bottom'), '3px solid #245572');
  }
  for (const selector of ['.authoring-shell .forge-project-documents button[aria-current="page"]',
    '.asset-import-list button[aria-pressed="true"]', '.asset-library-page .asset-result-card[aria-pressed="true"]']) {
    assert.equal(propertyValueForMarker(selector, 'background-size'), '3px 100%');
    assert.match(propertyValueForMarker(selector, 'background-image'), /#245572/);
  }
  function propertyValueForMarker(selector, property) {
    return resolveValue(propertiesOf(declarations(selector)).get(property));
  }
});

test('NPC hit targets match the rendered labels and fit two lines', async () => {
  const marker = propertiesOf(declarations('.map-npc-markers .map-npc-marker'));
  const rust = await readFile(new URL('../apps/forge_studio/src/authoring_viewport/npc_markers.rs', import.meta.url), 'utf8');
  const [, width, height] = rust.match(/const LABEL_SIZE: Vec2 = Vec2::new\(([\d.]+), ([\d.]+)\)/);
  assert.equal(marker.get('width'), Number(width) + 'px');
  assert.equal(marker.get('height'), Number(height) + 'px');
  assert.equal(marker.get('box-sizing'), 'border-box');
  assert.ok(Number(height) >= 2 * parseFloat(marker.get('line-height')) + 6);
});

test('hover on an inactive tab cannot mimic the selected tab', () => {
  const button = '.authoring-shell .authoring-tools .authoring-main-tabs button';
  const active = button + '[aria-current="page"]';
  const hovered = button + ':hover:not(:disabled):not([aria-current="page"])';
  assert.notDeepEqual(backgroundStops(active), backgroundStops(hovered));
  assert.deepEqual(backgroundStops(active), backgroundStops(active + ':hover:not(:disabled)'));
  assert.ok(contrast(resolveValue(palette.get('--studio-action')), backgroundStops(active)[0]) >= 3);
});

for (const selector of [
  '.asset-import-list button[aria-pressed="true"]',
  '.asset-library-page .asset-result-card[aria-pressed="true"]',
]) {
  test(`hover retains the selected asset marker: ${selector}`, () => {
    const active = propertiesOf(declarations(selector));
    const hovered = propertiesOf(declarations(selector + ':hover:not(:disabled)'));
    for (const key of ['background-image', 'background-size', 'border-color']) {
      assert.ok(active.has(key));
      assert.equal(hovered.get(key), active.get(key));
    }
  });
}

test('the loading spinner overrides the compositing reset only when motion is allowed', () => {
  const reset = css.indexOf('.authoring-shell *, .authoring-shell *::before, .authoring-shell *::after');
  const spin = css.search(/\.forge-loading-spinner\s*\{[^}]*animation:\s*forge-map-spin [^}]*!important/);
  const reduced = css.search(/@media\s*\(prefers-reduced-motion:\s*reduce\)\s*\{\s*\.forge-loading-spinner\s*\{animation:\s*none !important/);
  assert.ok(reset >= 0 && spin > reset && reduced > spin);
});
