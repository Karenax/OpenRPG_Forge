import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

export function loadCodexModule(path) {
  const module = { exports: {} };
  runInNewContext(readFileSync(path, 'utf8'), { module, URLSearchParams }, { filename: String(path) });
  return module.exports;
}

export function withoutCodexIllustrations(content) {
  const guideFigure = /<figure>\s*<img\b[^>]*\bsrc="assets\/guide\/[^"]+"[^>]*>\s*<\/figure>/g;
  const markdownImage = /!\[([^\]\n]*)\]\([^\n)]+\)/g;
  const guide = content.guide.map(page => {
    const html = page.html.replace(guideFigure, '');
    if (html.includes('src="assets/guide/')) {
      throw new Error('Unrecognized guide illustration markup in ' + page.id);
    }
    return {
      ...page,
      html,
      text: page.text.replace(markdownImage, '$1'),
      sourceText: page.sourceText.replace(markdownImage, '$1'),
    };
  });
  const creatures = content.creatures.map(creature => ({ ...creature, plates: [], illustration_status: 'planned' }));
  return { ...content, guide, creatures, illustrationsWithheld: true };
}

export function splitCodexContent(content, core) {
  const payloads = {
    guide: { guide: content.guide, talents: content.talents },
    bestiaire: { creatures: content.creatures },
  };
  const assets = {};
  const files = {};
  for (const [section, payload] of Object.entries(payloads)) {
    const json = JSON.stringify(payload) + '\n';
    const fingerprint = createHash('sha256').update(json).digest('hex').slice(0, 16);
    const name = `codex-${section}.${fingerprint}.json`;
    files[section] = name;
    assets[name] = json;
  }
  const manifest = {
    summary: core.contentSummary(content),
    guideVersion: content.guideVersion,
    bestiaryVersion: content.bestiaryVersion,
    bestiaryExpansion: content.bestiaryExpansion,
    illustrationsWithheld: content.illustrationsWithheld,
    files,
  };
  assets['content.js'] = 'window.FORGE_CODEX = ' + JSON.stringify(manifest).replaceAll('<', '\\u003c') + ';\n';
  return assets;
}
