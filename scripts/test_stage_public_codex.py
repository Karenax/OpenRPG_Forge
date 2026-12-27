"""Offline synthetic staging checks. No site is published."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location('stage_public_codex', Path(__file__).with_name('Stage-PublicCodex.py'))
stage = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(stage)


class PublicCodexTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / 'source'
        self.ui = self.root / 'canonical'
        self.policy = self.root / 'policy.json'
        self.ui.mkdir()
        self.source.mkdir()

        def write(path, text):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding='utf-8')

        def write_json(path, value):
            write(path, json.dumps(value, ensure_ascii=False))

        card = '<a class="library-card" href="codex/#guide"><div class="library-card-art"><img src="codex/assets/test.webp"></div></a>'
        page = ('<html lang="fr"><head><title>Test</title><meta name="description" content="Test">'
                '<meta property="og:url" content="https://example.org/forge/">'
                '<link rel="stylesheet" href="assets/style.css"></head><body>' + card + card + '</body></html>')
        write(self.source / 'index.html', page)
        write(self.source / 'manifeste.html', page)
        write(self.source / 'assets/style.css', 'body{}')
        write(self.source / 'codex/index.html',
              '<html lang="fr"><head><title>Codex</title><meta name="description" content="Codex">'
              '<script src="app.js"></script><script src="codex-core.js"></script>'
              '<script src="content.js"></script><link href="styles.css"></head>'
              '<body><main id="main" tabindex="-1"></main></body></html>')
        image = self.source / 'codex/assets/test.webp'
        image.parent.mkdir(parents=True)
        image.write_bytes(b'synthetic illustration')
        image_hash = hashlib.sha256(image.read_bytes()).hexdigest()
        sources = self.source / 'codex/sources'
        write_json(sources / 'bestiary-asset-provenance.json',
                   {'distribution_review': 'required-before-external-release'})
        write_json(sources / 'web-derivatives.json', {'files': [
            {'source': 'assets/guide/test.png', 'web': 'assets/test.webp', 'web_sha256': image_hash}]})
        write_json(sources / 'manifest.json', {'sources': [
            {'path': 'docs/guide.md', 'sha256': 'a' * 64, 'destination': 'assets/guide/test.png',
             'private_notes': 'SYNTHETIC-PRIVATE-MANIFEST'}]})
        content = {'schema': 2, 'guide': [{
            'id': 'public-guide', 'title': 'Guide public', 'group': 'Premiers pas',
            'html': '<p>Règle publique.</p><figure><img src="assets/guide/test.png"></figure>',
            'text': 'Guide public Règle publique. ![figure](assets/guide/test.png)',
            'sourceText': 'SYNTHETIC-PRIVATE-SOURCE ![figure](assets/guide/test.png)',
            'private_notes': 'SYNTHETIC-PRIVATE-NOTES',
            'source': 'docs/guide.md', 'toc': [], 'editorialNotes': []}],
            'talents': [], 'creatures': [], 'guideVersion': '0.1',
            'bestiaryVersion': '1', 'bestiaryExpansion': {}}
        content['guide'].append({
            'id': 'technical', 'title': 'Annexe', 'group': 'Annexes techniques',
            'html': 'SYNTHETIC-PRIVATE-ANNEX', 'text': 'SYNTHETIC-PRIVATE-ANNEX',
            'sourceText': 'SYNTHETIC-PRIVATE-ANNEX',
        })
        write(self.ui / 'content.js', stage.CONTENT_PREFIX + json.dumps(content, ensure_ascii=False) + ';')
        for name in ('app.js', 'codex-core.js', 'public-codex.css'):
            write(self.ui / name, '/* public fixture */')
        write(self.ui / 'styles.css', "body{background:linear-gradient(white,black),url('assets/aube.png') center/cover}")

        site_files = {}
        for path in self.source.rglob('*'):
            if path.is_file() and not path.is_relative_to(self.source / 'codex/assets'):
                site_files[path.relative_to(self.source).as_posix()] = [stage.input_digest(path)]
        policy = {'schema': 1, 'site_files': site_files,
                  'canonical_files': {p.name: stage.input_digest(p) for p in self.ui.iterdir()},
                  'renderer_files': {name: stage.input_digest(stage.RENDER_PUBLIC.parent / name)
                                     for name in ('render-public-pages.mjs', 'split-codex-content.mjs')}}
        write_json(self.policy, policy)
        self.patches = [patch.object(stage, 'COMMON_UI', self.ui),
                        patch.object(stage, 'PUBLIC_INPUT_POLICY', self.policy)]
        for item in self.patches:
            item.start()
            self.addCleanup(item.stop)

    def test_public_excerpt_replays_without_illustrations(self):
        def snapshot(root):
            return {p.relative_to(root).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
                    for p in root.rglob('*') if p.is_file()}
        before = snapshot(self.source)
        first, replay = self.root / 'first', self.root / 'replay'
        stage.stage(self.source, first)
        stage.stage(self.source, replay)
        self.assertEqual(snapshot(first), snapshot(replay))
        self.assertEqual(before, snapshot(self.source))
        self.assertFalse((first / 'codex/assets').exists())
        manifest = stage.read_json(first / 'codex/sources/manifest.json')
        self.assertIsNone(manifest['sources'][0]['destination'])
        self.assertEqual(manifest['sources'][0]['distribution_status'], 'withheld')
        page = (first / 'codex/guide/public-guide/index.html').read_text(encoding='utf-8')
        self.assertIn('Règle publique.', page)
        self.assertNotIn('assets/guide/test.png', page)
        public_payload = '\n'.join(p.read_text(encoding='utf-8-sig')
                                   for p in (first / 'codex').rglob('*')
                                   if p.is_file() and p.suffix in {'.json', '.js', '.html'})
        for marker in ('SYNTHETIC-PRIVATE-SOURCE', 'SYNTHETIC-PRIVATE-NOTES',
                       'SYNTHETIC-PRIVATE-ANNEX', 'SYNTHETIC-PRIVATE-MANIFEST', 'docs/guide.md'):
            self.assertNotIn(marker, public_payload)
        self.assertFalse((first / 'codex/guide/technical').exists())

    def test_unknown_file_and_changed_canonical_content_are_refused(self):
        foreign = self.source / 'private-player.json'
        foreign.write_text('{"private":"SYNTHETIC-PLAYER-DATA"}', encoding='utf-8')
        output = self.root / 'output'
        with self.assertRaisesRegex(ValueError, 'Undeclared or changed'):
            stage.stage(self.source, output)
        self.assertFalse(output.exists())
        foreign.unlink()
        (self.ui / 'content.js').write_text('SYNTHETIC-PRIVATE-CONTENT', encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'Canonical public input changed'):
            stage.stage(self.source, output)
        self.assertFalse(output.exists())

    def test_private_references_are_rejected_even_in_pinned_input(self):
        for value in (r'C:\Users\Fiction\save.json', '/home/fiction/save.json',
                      'file:///tmp/fiction', 'https://fiction:password@example.org/',
                      'Bearer SYNTHETIC_ACCESS_TOKEN', '/etc/fiction/private.json',
                      'ghp_SYNTHETIC01234567890123456789'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                stage.require_portable_text({'nested': [value]})
        stage.require_portable_text({'asset': 'assets/guide/test.webp',
                                     'url': 'https://example.org/forge/'})

    def test_creature_page_preserves_optional_animation(self):
        template = (self.source / 'codex/index.html').read_text(encoding='utf-8')
        without = stage.direct_page(template, '../../', 'Créature', 'Description', '<p>Public</p>', creature=True)
        self.assertIn('<p>Public</p>', without)
        animated = template.replace('</head>', '<script defer src="../assets/bestiaire.js"></script></head>')
        with_animation = stage.direct_page(animated, '../../', 'Créature', 'Description', '<p>Public</p>', creature=True)
        self.assertIn('../../../assets/bestiaire.js', with_animation)


if __name__ == '__main__':
    unittest.main()
