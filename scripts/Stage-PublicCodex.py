"""Stage a public site with the illustrations pending distribution review excluded."""

import argparse
import hashlib
from html import escape, unescape
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import urljoin, urlsplit
from xml.etree import ElementTree


CONTENT_PREFIX = 'window.FORGE_CONTENT = '
LOCAL_PATH = re.compile(r'^(?:[a-z]:|[/\\]|file:)', re.IGNORECASE)
LOCAL_REFERENCE = re.compile(r'(?<![\w/])(?:[a-z]:[/\\]|file:[/\\]|\\\\[^\\\s]+\\)', re.IGNORECASE)
PUBLIC_TEXT_TYPES = {'.css', '.html', '.js', '.json', '.md', '.svg', '.txt', '.webmanifest', '.xml'}
COMMON_UI = Path(__file__).resolve().parents[1] / 'apps' / 'forge_launcher' / 'canonical-ui'
RENDER_PUBLIC = COMMON_UI.parent / 'scripts' / 'render-public-pages.mjs'


def read_json(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


def require_portable_text(value, field='content'):
    if isinstance(value, dict):
        for key, child in value.items():
            require_portable_text(key, field)
            require_portable_text(child, f'{field}.{key}')
    elif isinstance(value, list):
        for index, child in enumerate(value):
            require_portable_text(child, f'{field}[{index}]')
    elif isinstance(value, str) and LOCAL_REFERENCE.search(value):
        raise ValueError(f'Local filesystem reference in {field}')


def require_portable_public_files(root):
    for path in root.rglob('*'):
        suffix = path.suffix.lower()
        if suffix not in PUBLIC_TEXT_TYPES or not path.is_file():
            continue
        relative = path.relative_to(root).as_posix()
        text = path.read_text(encoding='utf-8-sig')
        require_portable_text(unescape(text), relative)
        if suffix == '.json':
            require_portable_text(json.loads(text), relative)


def versioned_index(index, assets):
    for name, payload in assets.items():
        version = hashlib.sha256(payload).hexdigest()[:16]
        index, changed = re.subn(
            rf'(?P<attribute>\b(?:src|href)="){re.escape(name)}(?:\?[^"]*)?"',
            lambda match: f'{match["attribute"]}{name}?v={version}"',
            index,
        )
        if changed != 1:
            raise ValueError(f'Expected one public Codex reference to {name}')
    return index


def page_meta(page, pattern):
    value = re.search(pattern, page)
    if value is None:
        raise ValueError(f'Metadata missing from site template: {pattern}')
    return unescape(value.group(1).strip())


def serialize_page_meta(page, url, visual, icon, page_type):
    title = page_meta(page, r'<title>([^<]+)</title>')
    description = page_meta(page, r'<meta name="description" content="([^"]+)">')
    metadata = {
        'og:title': title,
        'og:description': description,
        'og:type': page_type,
        'og:url': url,
        'og:image': visual,
    }
    for key in ('og:title', 'og:description'):
        existing = re.search(rf'<meta property="{key}" content="([^"]+)">', page)
        if existing:
            metadata[key] = unescape(existing.group(1).strip())
    page = re.sub(r'<meta property="og:[^"]+"[^>]*>', '', page)
    page = re.sub(r'<link rel="canonical"[^>]*>', '', page)
    if not re.search(r'<link rel="icon"(?:\s|/?>)', page):
        page = page.replace('</head>', f'<link rel="icon" href="{escape(icon)}">\n</head>', 1)
    tags = ''.join(f'<meta property="{key}" content="{escape(value)}">\n'
                   for key, value in metadata.items())
    return page.replace('</head>', f'<link rel="canonical" href="{escape(url)}">\n{tags}</head>', 1)


def direct_page(template, codex_prefix, title, description, body):
    page = re.sub(r'\n[ \t]*<script\b[^>]*></script>', '', template)
    page = re.sub(r'<noscript>.*?</noscript>', '', page, flags=re.DOTALL)
    page = re.sub(r'<button id="motion"[^>]*>[^<]*</button>', '', page)
    page = re.sub(r'<div id="announcer"[^>]*></div>', '', page)
    page = re.sub(r'href="([^"]+)"',
                  lambda match: match[0] if match[1] == '#main'
                  else f'href="{codex_prefix}{match[1]}"', page)
    page = re.sub(r'<title>[^<]+</title>', lambda _: f'<title>{escape(title)} — OpenRPG Forge</title>', page)
    page = re.sub(r'<meta name="description" content="[^"]+">',
                  lambda _: f'<meta name="description" content="{escape(description)}">', page)
    page = page.replace('<body>', '<body class="reading paused">', 1)
    page, count = re.subn(r'<main id="main" tabindex="-1"></main>',
                          lambda _: '<main id="main" tabindex="-1" class="codex-direct">'
                          f'<div class="codex-main">{body}</div></main>', page)
    if count != 1:
        raise ValueError('The public Codex template must have exactly one main region')
    return page


def direct_catalog(pages):
    headings = {'guide': 'Guide du joueur', 'bestiaire': 'Bestiaire'}
    sections = []
    for kind, title in headings.items():
        groups = {}
        for page in pages:
            if page['type'] == kind:
                groups.setdefault(page['group'], []).append(page)
        lists = []
        for group, items in groups.items():
            links = ''.join(f'<li><a href="../{escape(item["path"])}">{escape(item["title"])}</a></li>'
                            for item in items)
            lists.append(f'<h3>{escape(group)}</h3><ul>{links}</ul>')
        sections.append(f'<section><h2 id="{kind}">{title}</h2>{"".join(lists)}</section>')
    return f'<h1>Fiches du codex</h1><article class="article-body">{"".join(sections)}</article>'


def stage_direct_pages(codex, index, pages, codex_url, image):
    urls = []
    paths = set()
    for page in pages:
        key = page['path']
        if (key in paths or page['type'] not in {'guide', 'bestiaire'}
                or not re.fullmatch(r'[a-z0-9][a-z0-9._-]*', page['id'])
                or key != f'{page["type"]}/{page["id"]}/'):
            raise ValueError(f'Invalid or repeated Codex page: {key}')
        paths.add(key)
        url = urljoin(codex_url, key)
        directory = codex / key
        directory.mkdir(parents=True, exist_ok=True)
        article = direct_page(index, '../../', page['title'], page['description'], page['body'])
        (directory / 'index.html').write_text(
            serialize_page_meta(article, url, image, '../../../assets/forge-mark.svg', 'article'),
            encoding='utf-8',
        )
        urls.append(url)
    catalog_url = urljoin(codex_url, 'fiches/')
    catalog_dir = codex / 'fiches'
    catalog_dir.mkdir(exist_ok=True)
    catalog = direct_page(index, '../', 'Fiches du codex',
                          'Consultez les règles du guide du joueur et les fiches du bestiaire.',
                          direct_catalog(pages))
    (catalog_dir / 'index.html').write_text(
        serialize_page_meta(catalog, catalog_url, image, '../../assets/forge-mark.svg', 'website'),
        encoding='utf-8',
    )
    return [catalog_url, *urls]


def stage_landing_in_text_edition(generated, homepage):
    card_image = re.compile(r'(<a class="library-card)(" href="codex/#(?:guide|bestiaire)">)'
                            r'<div class="library-card-art"><img\b[^>]*\bsrc="codex/assets/[^\"]+"[^>]*></div>')
    homepage, removed = card_image.subn(r'\1 library-card-text\2', homepage)
    if removed != 2 or re.search(r'\b(?:src|srcset)="[^\"]*codex/assets/', homepage):
        raise ValueError('The public landing page has unrecognized Codex illustrations')
    homepage = homepage.replace('leurs pages complètes, leurs illustrations et leurs outils de recherche',
                                'leurs pages complètes et leurs outils de recherche')
    homepage = homepage.replace('51 créatures et 56 planches.', '51 créatures.')
    css = generated / 'assets' / 'style.css'
    style = css.read_bytes() + b'\n.library-cards .library-card-text{grid-template-columns:minmax(0,1fr)}\n'
    css.write_bytes(style)
    return versioned_index(homepage, {'assets/style.css': style})


def stage_page_metadata(generated, index, pages):
    landing = generated / 'index.html'
    manifeste = generated / 'manifeste.html'
    homepage = landing.read_text(encoding='utf-8')
    base = page_meta(homepage, r'<meta property="og:url" content="([^"]+)">')
    base_parts = urlsplit(base)
    if (base_parts.scheme != 'https' or not base_parts.hostname or base_parts.username
            or base_parts.query or base_parts.fragment or not base_parts.path.endswith('/')):
        raise ValueError('The site base must be an absolute HTTPS directory URL')
    image = urljoin(base, 'assets/world-valley.webp')
    manifesto_url = urljoin(base, 'manifeste.html')
    codex_url = urljoin(base, 'codex/')
    homepage = stage_landing_in_text_edition(generated, homepage)
    landing.write_text(serialize_page_meta(homepage, base, image, 'assets/forge-mark.svg', 'website'),
                       encoding='utf-8')
    archive = manifeste.read_text(encoding='utf-8')
    manifeste.write_text(serialize_page_meta(archive, manifesto_url, image, 'assets/forge-mark.svg', 'article'),
                         encoding='utf-8')
    public_codex = generated / 'codex'
    direct_links = re.sub(r'<noscript>.*?</noscript>', lambda _: '<noscript><p class="notice">'
                          '<a href="fiches/">Consulter les fiches sans JavaScript</a>.</p></noscript>',
                          index, flags=re.DOTALL)
    (public_codex / 'index.html').write_text(
        serialize_page_meta(direct_links, codex_url, image, '../assets/forge-mark.svg', 'website'),
        encoding='utf-8',
    )
    page_urls = stage_direct_pages(public_codex, index, pages, codex_url, image)

    sitemap = ElementTree.Element('urlset', xmlns='http://www.sitemaps.org/schemas/sitemap/0.9')
    for url in (base, manifesto_url, codex_url, *page_urls):
        ElementTree.SubElement(ElementTree.SubElement(sitemap, 'url'), 'loc').text = url
    ElementTree.ElementTree(sitemap).write(generated / 'sitemap.xml', encoding='utf-8', xml_declaration=True)
    base_path = escape(base_parts.path)
    (generated / '404.html').write_text(
        '<!doctype html>\n<html lang="fr"><head><meta charset="utf-8">\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1">\n'
        '<meta name="robots" content="noindex"><title>Page introuvable — OpenRPG Forge</title>\n'
        f'<link rel="icon" href="{base_path}assets/forge-mark.svg"></head>\n'
        '<body><main><h1>Page introuvable</h1>\n'
        f'<p><a href="{base_path}">Revenir à l’accueil</a></p>\n'
        f'<p><a href="{base_path}codex/">Consulter le codex</a></p></main></body></html>\n',
        encoding='utf-8',
    )


def illustration_inventory(codex, images):
    tracked = set()
    for entry in images:
        relative = PurePosixPath(entry['web'])
        image = codex.joinpath(*relative.parts)
        if hashlib.sha256(image.read_bytes()).hexdigest() != entry['web_sha256'].lower():
            raise ValueError(f'Illustration differs from its manifest: {relative}')
        tracked.add(image)
    actual = {file for file in (codex / 'assets').rglob('*') if file.is_file()}
    if not tracked or tracked != actual:
        raise ValueError('The codex image inventory and the derivative manifest differ')
    return tracked


def stage(source, output):
    source, output = source.resolve(), output.resolve()
    if output.exists() or output.is_relative_to(source):
        raise ValueError('The output must be a fresh directory outside the source')

    codex = source / 'codex'
    sources = codex / 'sources'
    provenance = read_json(sources / 'bestiary-asset-provenance.json')
    if provenance['distribution_review'] != 'required-before-external-release':
        raise ValueError('This recipe is for the codex edition with pending illustrations')

    derivatives = read_json(sources / 'web-derivatives.json')
    images, source_records = [], []
    for entry in derivatives['files']:
        web = entry['web']
        relative = PurePosixPath(web)
        if ('\\' in web or ':' in web or '..' in relative.parts
                or len(relative.parts) < 2 or relative.parts[0] not in {'assets', 'sources'}):
            raise ValueError(f'Invalid derivative path: {relative}')
        (images if relative.parts[0] == 'assets' else source_records).append(entry)
    illustrations = illustration_inventory(codex, images)
    manifest = read_json(sources / 'manifest.json')
    excluded = {entry['source'] for entry in images}
    for entry in manifest['sources']:
        if LOCAL_PATH.match(entry['path']):
            raise ValueError('A source path is not portable')
        if entry['destination'] in excluded:
            entry['destination'] = None
            entry['distribution_status'] = 'withheld'

    content = (COMMON_UI / 'content.js').read_text(encoding='utf-8-sig').strip()
    if not content.startswith(CONTENT_PREFIX) or not content.endswith(';'):
        raise ValueError('Unrecognized codex content format')
    content = json.loads(content[len(CONTENT_PREFIX):-1])
    require_portable_text(content)

    index = (codex / 'index.html').read_text(encoding='utf-8')
    if index.count('<html lang="fr">') != 1:
        raise ValueError('Unrecognized public Codex page template')
    index = index.replace('<html lang="fr">', '<html lang="fr" data-forge-launcher="public" data-codex-pages="1">')
    index = re.sub(r'\b(\d+ créatures) illustrées\b', r'\1', index)
    styles = (COMMON_UI / 'styles.css').read_text(encoding='utf-8')
    styles, background_count = re.subn(r",url\('assets/aube\.png'\)\s+center/cover", '', styles)
    if background_count != 1:
        raise ValueError('Unrecognized codex background')
    styles += '\n' + (COMMON_UI / 'public-codex.css').read_text(encoding='utf-8')
    data = json.dumps(content, ensure_ascii=False, separators=(',', ':')).replace('<', '\\u003c')
    rendered = subprocess.run(['node', str(RENDER_PUBLIC)], input=data, encoding='utf-8',
                              stdout=subprocess.PIPE, check=True)
    publication = json.loads(rendered.stdout)
    pages = publication['pages']
    assets = {
        **{name: payload.encode('utf-8') for name, payload in publication['assets'].items()},
        'app.js': (COMMON_UI / 'app.js').read_bytes(),
        'codex-core.js': (COMMON_UI / 'codex-core.js').read_bytes(),
        'styles.css': styles.encode('utf-8'),
    }
    index = versioned_index(index, {name: payload for name, payload in assets.items() if not name.endswith('.json')})

    derivatives['withheld'] = images
    derivatives['files'] = source_records
    output.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix='.build-codex-', dir=output.parent) as temporary:
        generated = Path(temporary) / 'site'
        shutil.copytree(
            source, generated,
            ignore=lambda directory, names: {'assets'} if Path(directory) == codex else set(),
        )
        public_codex = generated / 'codex'
        for name, payload in assets.items():
            (public_codex / name).write_bytes(payload)
        stage_page_metadata(generated, index, pages)
        write_json(public_codex / 'sources' / 'manifest.json', manifest)
        write_json(public_codex / 'sources' / 'web-derivatives.json', derivatives)
        require_portable_public_files(generated)
        if output.exists():
            raise FileExistsError(output)
        generated.rename(output)
    print(f'{len(illustrations)} illustrations withheld | {len(content["guide"])} guide pages | '
          f'{len(content["creatures"])} creatures | {len(pages)} direct pages | {output}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    stage(args.source, args.output)
