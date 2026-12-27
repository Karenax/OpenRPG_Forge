import { readFileSync } from 'node:fs';
import { loadCodexModule, publicCodexContent, splitCodexContent, withoutCodexIllustrations } from './split-codex-content.mjs';

const input = JSON.parse(readFileSync(0, 'utf8'));
const restoreOVH = process.argv[2] === '--restore-ovh';
const content = publicCodexContent(restoreOVH ? input : withoutCodexIllustrations(input));
const renderPublicPages = loadCodexModule(new URL('../canonical-ui/app.js', import.meta.url));
const core = loadCodexModule(new URL('../canonical-ui/codex-core.js', import.meta.url));
process.stdout.write(JSON.stringify({ pages: renderPublicPages(content, core, restoreOVH), assets: splitCodexContent(content, core) }));
