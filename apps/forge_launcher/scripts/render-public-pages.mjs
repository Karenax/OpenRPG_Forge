import { readFileSync } from 'node:fs';
import { loadCodexModule, splitCodexContent, withoutCodexIllustrations } from './split-codex-content.mjs';

const content = withoutCodexIllustrations(JSON.parse(readFileSync(0, 'utf8')));
const renderPublicPages = loadCodexModule(new URL('../canonical-ui/app.js', import.meta.url));
const core = loadCodexModule(new URL('../canonical-ui/codex-core.js', import.meta.url));
process.stdout.write(JSON.stringify({ pages: renderPublicPages(content, core), assets: splitCodexContent(content, core) }));
