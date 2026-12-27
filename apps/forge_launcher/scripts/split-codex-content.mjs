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

// The site receives only the declared documentary edition. The local reader
// also has technical annexes and source text that the public reader never uses.
export function publicCodexContent(content) {
  const pick = (value, fields) => Object.fromEntries(
    fields.filter(key => Object.hasOwn(value, key)).map(key => [key, value[key]])
  );
  const guide = content.guide.filter(page => page.group !== 'Annexes techniques').map(page => ({
    ...pick(page, ['id', 'title', 'displayTitle', 'skillId', 'group', 'html', 'text',
      'toc', 'editorialNotes', 'domain', 'domainIntro']),
    source: 'Guide du joueur · édition de conception',
  }));
  const guideIds = new Set(guide.map(page => page.id));
  const talents = content.talents.filter(talent => guideIds.has(talent.pageId)).map(talent =>
    pick(talent, ['id', 'title', 'category', 'pageId', 'cost', 'requirements', 'effect', 'limits'])
  );
  const creatures = content.creatures.map(creature => ({
    ...pick(creature, ['schema_version', 'creature_id', 'name', 'subtitle', 'editorial_status',
      'canonicality', 'origin_notes', 'major', 'major_dossier', 'classification', 'physique', 'habitats',
      'ecology', 'senses', 'communication', 'signs', 'demeanor', 'rules', 'field_knowledge',
      'encounter_use', 'salvage', 'plates', 'illustration_status']),
    source: 'Bestiaire · édition de conception',
  }));
  return {
    ...pick(content, ['schema', 'guideVersion', 'bestiaryVersion', 'bestiaryExpansion', 'illustrationsWithheld']),
    guide, talents, creatures,
  };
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
