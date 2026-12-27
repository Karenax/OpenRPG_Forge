"""Stage a public site with the illustrations pending distribution review excluded."""

import argparse
import hashlib
from html import escape, unescape
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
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
PUBLIC_INPUT_POLICY = Path(__file__).with_name('public-codex-inputs.json')
TEXT_INPUTS = {'.css', '.html', '.js', '.mjs', '.json', '.md', '.svg', '.txt', '.webmanifest', '.xml'}
PRIVATE_REFERENCE = re.compile(
    r'(?i)(?:\b(?:https?|ftp)://[^\s/@]+@|'
    r'(?<![\w/])/(?:Users|home|root|tmp|private|var|mnt|etc|opt|srv|Volumes|workspace)/[^\s"<>]+|'
    r'\b(?:gh[pousr]_[a-z0-9]{20,}|github_pat_[a-z0-9_]{20,}|'
    r'sk-[a-z0-9_-]{20,})\b|'
    r'\b(?:bearer\s+|(?:api[_-]?key|access[_-]?token|password)\s*[:=]\s*)[a-z0-9_./+-]{8,})'
)


def input_digest(path):
    data = path.read_bytes()
    if path.suffix.lower() in TEXT_INPUTS:
        # Match across Git's Windows and Unix line endings.
        data = path.read_text(encoding='utf-8-sig').encode('utf-8')
    return hashlib.sha256(data).hexdigest()


def validate_public_inputs(source):
    """Only admit the reviewed site inventory and pinned canonical UI inputs."""
    policy = read_json(PUBLIC_INPUT_POLICY)
    if policy['schema'] != 1:
        raise ValueError('Unsupported public input policy')
    allowed = policy['site_files']
    directories = {str(parent) for name in allowed
                   for parent in PurePosixPath(name).parents if str(parent) != '.'}
    for path in source.rglob('*'):
        info = path.lstat()
        if stat.S_ISLNK(info.st_mode) or getattr(info, 'st_file_attributes', 0) & 0x400:
            raise ValueError('Links are not admitted in public inputs')
        name = path.relative_to(source).as_posix()
        if name == 'codex/assets' or name.startswith('codex/assets/'):
            # The derivative inventory validates these separately.
            continue
        if path.is_dir():
            if name not in directories:
                raise ValueError('Undeclared public input directory')
        elif not path.is_file() or name not in allowed or input_digest(path) not in allowed[name]:
            raise ValueError('Undeclared or changed public input')
    for name, expected in policy['canonical_files'].items():
        if input_digest(COMMON_UI / name) != expected:
            raise ValueError('Canonical public input changed; review its publication scope')
    for name in ('render-public-pages.mjs', 'split-codex-content.mjs'):
        if input_digest(RENDER_PUBLIC.parent / name) != policy['renderer_files'][name]:
            raise ValueError('Public renderer changed; review its publication scope')


def read_json(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


def public_manifest(manifest):
    """Keep provenance hashes and admitted destinations without local source paths."""
    sources = []
    for entry in manifest['sources']:
        source_id = hashlib.sha256(entry['path'].encode('utf-8')).hexdigest()
        item = {'source_id': source_id, 'sha256': entry['sha256'],
                'destination': entry.get('destination')}
        if entry.get('distribution_status') == 'withheld':
            item['distribution_status'] = 'withheld'
        sources.append(item)
    return {'schema': 2, 'notice': 'Documentary sources remain private to the project.',
            'sources': sources}


def public_derivatives(derivatives, images, source_records, restore_ovh):
    # Source paths and generation metadata are local provenance. Public
    # destinations are retained for the admitted downloadable files.
    def public_file(entry):
        return {key: entry[key] for key in ('web', 'web_sha256', 'dimensions') if key in entry}
    files = derivatives['files'] if restore_ovh else source_records
    return {'schema': 1, 'files': [public_file(entry) for entry in files],
            'withheld_count': 0 if restore_ovh else len(images)}


def require_portable_text(value, field='content'):
    if isinstance(value, dict):
        for key, child in value.items():
            require_portable_text(key, field)
            require_portable_text(child, f'{field}.{key}')
    elif isinstance(value, list):
        for index, child in enumerate(value):
            require_portable_text(child, f'{field}[{index}]')
    elif isinstance(value, str) and (LOCAL_REFERENCE.search(value) or PRIVATE_REFERENCE.search(value)):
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


def direct_page(template, codex_prefix, title, description, body, *, creature=False):
    page = re.sub(r'\n[ \t]*<script\b[^>]*></script>', '', template)
    if not creature:
        page = re.sub(r'\n[ \t]*<link rel="stylesheet" href="\.\./assets/fiches-animation\.css(?:\?[^"]*)?">', '', page)
    else:
        animation = re.search(r'<script defer src="(\.\./assets/bestiaire\.js(?:\?[^"]*)?)"></script>', template)
        if animation:
            page = page.replace('</head>', f'<script defer src="{codex_prefix}{animation[1]}"></script></head>', 1)
    page = re.sub(r'<noscript>.*?</noscript>', '', page, flags=re.DOTALL)
    page = re.sub(r'<button id="motion"[^>]*>[^<]*</button>', '', page)
    page = re.sub(r'<div id="announcer"[^>]*></div>', '', page)
    page = re.sub(r'href="([^"]+)"',
                  lambda match: match[0] if match[1] == '#main' or urlsplit(match[1]).scheme
                  else f'href="{codex_prefix}{match[1]}"', page)
    page = re.sub(r'<title>[^<]+</title>', lambda _: f'<title>{escape(title)} — OpenRPG Forge</title>', page)
    page = re.sub(r'<meta name="description" content="[^"]+">',
                  lambda _: f'<meta name="description" content="{escape(description)}">', page)
    # Static articles keep the site menu even without the interactive reader.
    navigation = re.search(r'<script [^>]*src="(\.\./assets/navigation\.js(?:\?[^"]*)?)"', template)
    if navigation:
        script = f'<script defer src="{codex_prefix}{navigation[1]}"></script>'
        page = page.replace('</head>', script + '</head>', 1)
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
        body = re.sub(r'((?:src|href)=")assets/(guide|bestiary)/', r'\1../../assets/\2/', page['body'])
        article = direct_page(index, '../../', page['title'], page['description'], body, creature=page['type'] == 'bestiaire')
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


def stage_page_metadata(generated, index, pages, *, restore_ovh=False):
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
    if restore_ovh:
        if base != 'https://karenax.net/openrpgforge/':
            raise ValueError('Restoration is restricted to the existing OVH site')
        homepage = versioned_index(homepage, {'assets/style.css': (generated / 'assets/style.css').read_bytes()})
    else:
        homepage = stage_landing_in_text_edition(generated, homepage)
    landing.write_text(serialize_page_meta(homepage, base, image, 'assets/forge-mark.svg', 'website'),
                       encoding='utf-8')
    archive = manifeste.read_text(encoding='utf-8')
    manifeste.write_text(serialize_page_meta(archive, manifesto_url, image, 'assets/forge-mark.svg', 'article'),
                         encoding='utf-8')
    section_urls = []
    for name in ('studio.html', 'avancement.html'):
        section = generated / name
        if section.is_file():
            url = urljoin(base, name)
            html = serialize_page_meta(section.read_text(encoding='utf-8'), url, image,
                                       'assets/forge-mark.svg', 'website')
            section.write_text(html, encoding='utf-8')
            section_urls.append(url)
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
    for url in (base, manifesto_url, *section_urls, codex_url, *page_urls):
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


# Only refer to the unchanged WebP inventory already hosted on karenax.net.
# The restoration payload never uploads artwork or grants distribution rights.
OVH_WEBP_MANIFEST = 'af280056634e2667cf1b3d10dd4180d4f9eca437372e5533e6de29d59eceb9c2'


def restore_ovh_links(content, images, sources):
    fingerprint = hashlib.sha256((sources / 'web-derivatives.json').read_bytes()).hexdigest()
    if fingerprint != OVH_WEBP_MANIFEST:
        raise ValueError('OVH illustration inventory changed. Review before restoring links.')
    paths = {image['source']: image['web'] for image in images}
    for creature in content['creatures']:
        for plate in creature['plates']:
            plate['image'] = PurePosixPath(paths['assets/bestiary/' + plate['image']]).name
    for page in content['guide']:
        page['html'] = re.sub(r'src="(assets/guide/[^"]+)"',
                              lambda m: f'src="{paths[m[1]]}"', page['html'])


def stage(source, output, *, restore_ovh=False):
    source, output = source.resolve(), output.resolve()
    if output.exists() or output.is_relative_to(source):
        raise ValueError('The output must be a fresh directory outside the source')
    validate_public_inputs(source)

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
    excluded = set() if restore_ovh else {entry['source'] for entry in images}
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
    if restore_ovh:
        restore_ovh_links(content, images, sources)
    require_portable_text(content)

    index = (codex / 'index.html').read_text(encoding='utf-8')
    if index.count('<html lang="fr">') != 1:
        raise ValueError('Unrecognized public Codex page template')
    index = index.replace('<html lang="fr">', '<html lang="fr" data-forge-launcher="public" data-codex-pages="1">')
    if not restore_ovh:
        index = re.sub(r'\b(\d+ créatures) illustrées\b', r'\1', index)
    styles = (COMMON_UI / 'styles.css').read_text(encoding='utf-8')
    styles, background_count = re.subn(r",url\('assets/aube\.png'\)\s+center/cover", '', styles)
    if background_count != 1:
        raise ValueError('Unrecognized codex background')
    styles += '\n' + (COMMON_UI / 'public-codex.css').read_text(encoding='utf-8')
    data = json.dumps(content, ensure_ascii=False, separators=(',', ':')).replace('<', '\\u003c')
    command = ['node', str(RENDER_PUBLIC)] + (['--restore-ovh'] if restore_ovh else [])
    rendered = subprocess.run(command, input=data, encoding='utf-8',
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

    public_sources = public_manifest(manifest)
    public_assets = public_derivatives(derivatives, images, source_records, restore_ovh)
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
        stage_page_metadata(generated, index, pages, restore_ovh=restore_ovh)
        write_json(public_codex / 'sources' / 'manifest.json', public_sources)
        write_json(public_codex / 'sources' / 'web-derivatives.json', public_assets)
        require_portable_public_files(generated)
        if output.exists():
            raise FileExistsError(output)
        generated.rename(output)
    status = 'existing OVH links restored' if restore_ovh else 'illustrations withheld'
    print(f'{len(illustrations)} {status} | {len(content["guide"])} guide pages | '
          f'{len(content["creatures"])} creatures | {len(pages)} direct pages | {output}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--restore-ovh', action='store_true',
                        help='Restore links to the existing OVH WebP inventory without copying it')
    args = parser.parse_args()
    stage(args.source, args.output, restore_ovh=args.restore_ovh)
