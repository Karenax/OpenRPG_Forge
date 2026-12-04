"""Derive the local launcher codex from canonical Forge documents, without editing them."""
from pathlib import Path
import argparse
import hashlib
import html
import json
import re
import shutil
import unicodedata

DEFAULT_ROOT = Path(__file__).resolve().parents[3]
CANONICAL_UI = Path('apps/forge_launcher/canonical-ui')
HISTORICAL_ASSET_MANIFEST = r'E:\OpenRPG_Forge\OpenRPG_Forge\asset_manifests\packs\asset_vault_quaternius_dragon.json'
PORTABLE_ASSET_MANIFEST = 'asset_manifests/packs/asset_vault_quaternius_dragon.json'

def slug(text):
    text = unicodedata.normalize('NFKD', text).encode('ascii', 'ignore').decode().lower()
    return re.sub(r'[^a-z0-9]+', '-', text).strip('-')

def inline(text):
    # Source HTML is never executed. Canonical documents use this bounded Markdown subset.
    value = html.escape(text)
    value = re.sub(r'`([^`]+)`', r'<code>\1</code>', value)
    value = re.sub(r'\*\*(.+?)\*\*', r'<strong>\1</strong>', value)
    value = re.sub(r'(?<!\*)\*([^*]+)\*(?!\*)', r'<em>\1</em>', value)
    return value

def markdown(text, image_files):
    lines = re.sub(r'<!--.*?-->', '', text, flags=re.S).splitlines()
    out, toc, i = [], [], 0
    while i < len(lines):
        line = lines[i].strip()
        if not line:
            i += 1
            continue
        if line.startswith(('```', '~~~')):
            fence = line[:3]
            code = []
            i += 1
            while i < len(lines) and not lines[i].startswith(fence):
                code.append(lines[i]); i += 1
            out.append('<pre><code>' + html.escape('\n'.join(code)) + '</code></pre>')
        elif re.match(r'^#{1,6} ', line):
            heading = re.match(r'^(#+) (.*)', line)
            level = min(4, len(heading[1]))
            anchor = 'section-' + str(len(toc) + 1)
            title = heading[2].replace('`', '')
            toc.append({'id': anchor, 'title': title})
            out.append(f'<h{level} id="{anchor}">{inline(heading[2])}</h{level}>')
        elif re.match(r'^!\[.*\]\(.*\)$', line):
            match = re.match(r'^!\[(.*)\]\((.*)\)$', line)
            name = Path(match[2]).name
            image_files.add(name)
            out.append(f'<figure><img loading="lazy" src="assets/guide/{html.escape(name)}" alt="{html.escape(match[1])}"></figure>')
        elif line.startswith('|') and i + 1 < len(lines) and re.match(r'^\|[\s:|\-]+\|$', lines[i + 1].strip()):
            headers = [c.strip() for c in line.strip('|').split('|')]
            rows = []
            i += 2
            while i < len(lines) and lines[i].strip().startswith('|'):
                rows.append([c.strip() for c in lines[i].strip().strip('|').split('|')]); i += 1
            i -= 1
            # The blank character sheet stays compact; broad reference records keep every cell.
            skill_sheet = headers == ['Domaine', 'Compétence', 'Score', 'Traces', 'Preuve de palier', 'Acquis actifs']
            if len(headers) >= 6 and not skill_sheet:
                out.append('<div class="reference-records">')
                for row in rows:
                    assert len(row) == len(headers), f'Table column mismatch: {headers} / {row}'
                    out.append('<section class="reference-record">')
                    if 'Talent' in headers and row[0].isdigit():
                        name = row[headers.index('Talent')].replace('**', '')
                        anchor = 'talent-' + row[0]
                        toc.append({'id': anchor, 'title': name})
                        out.append(f'<h3 id="{anchor}">{inline(name)}</h3>')
                    out.append('<dl>')
                    for h, c in zip(headers, row):
                        out.append(f'<div><dt>{inline(h)}</dt><dd>{inline(c)}</dd></div>')
                    out.append('</dl></section>')
                out.append('</div>')
            else:
                out.append('<div class="table-scroll" role="region" aria-label="Tableau de référence" tabindex="0"><table><thead><tr>')
                out.extend('<th scope="col">' + inline(h) + '</th>' for h in headers)
                out.append('</tr></thead><tbody>')
                for row in rows:
                    out.append('<tr>' + ''.join('<td>' + inline(c) + '</td>' for c in row) + '</tr>')
                out.append('</tbody></table></div>')
        elif re.match(r'^(?:[-*] |\d+\. )', line):
            ordered = bool(re.match(r'^\d+\. ', line))
            tag = 'ol' if ordered else 'ul'
            item_pattern = re.compile(r'^(\d+)\. (.*)$' if ordered else r'^[-*] (.*)$')
            first = item_pattern.match(line)
            expected = int(first[1]) if ordered else 0
            start = f' start="{expected}"' if ordered and expected != 1 else ''
            out.append(f'<{tag}{start}>')
            while i < len(lines):
                item = item_pattern.match(lines[i].strip())
                if not item:
                    break
                number = int(item[1]) if ordered else 0
                value = f' value="{number}"' if ordered and number != expected else ''
                out.append(f'<li{value}>' + inline(item[2] if ordered else item[1]) + '</li>')
                expected = number + 1
                i += 1
            out.append('</' + tag + '>'); i -= 1
        elif re.match(r'^[-*_]{3,}$', line):
            out.append('<hr>')
        elif line.startswith('>'):
            quote=[]
            while i < len(lines) and lines[i].strip().startswith('>'):
                quote.append(inline(re.sub(r'^> ?', '', lines[i].strip()))); i += 1
            out.append('<blockquote>' + '<br>'.join(quote) + '</blockquote>'); i -= 1
        else:
            paragraph = [line]
            while i + 1 < len(lines) and lines[i + 1].strip() and not re.match(r'^(?:#|>|```|~~~|\||!\[|[-*] |\d+\. )', lines[i + 1].strip()):
                i += 1; paragraph.append(lines[i].strip())
            out.append('<p>' + '<br>'.join(inline(p) for p in paragraph) + '</p>')
        i += 1
    return ''.join(out), toc

def editorial_content(part_name, title, content):
    """Apply reviewed errata to the derivative only, and expose unresolved questions."""
    notes = []
    def replace_once(old, new):
        nonlocal content
        if content.count(old) != 1:
            raise ValueError(f'Editorial source changed: {part_name} / {title} / {old!r}')
        content = content.replace(old, new, 1)

    if (part_name, title) == ('01_foundations.md', 'La règle commune'):
        notes.append('Repères de lecture : 2d10 signifie lancer deux dés à dix faces et additionner leurs résultats. D18 désigne une difficulté de 18. Le symbole ⌊x⌋ conserve l’entier inférieur : ⌊44 ÷ 5⌋ = 8.')
    if (part_name, title) == ('03_talents.md', 'Ressources et résolution communes'):
        replace_once('         + Contexte\n```', '         + Contexte\n         + Aide\n```')
        notes.append('Erratum de cette adaptation : le terme « + Aide », omis dans ce résumé, est rétabli conformément à la règle commune. Le document source est conservé sans modification.')
    if (part_name, title) == ('05_implementation_contract.md', 'Résolution déterministe d’un test'):
        replace_once('"total": 24,', '"total": 26,')
        replace_once('"margin": 2,', '"margin": 4,')
        notes.append('Erratum de calcul dans l’exemple JSON : 6 + 5 + 8 + 6 + 2 − 1 + 0 = 26 ; contre 22, la marge vaut 4. La source affiche 24 et 2 ; le résultat reste une réussite fragile.')
    if (part_name, title) == ('04_play_rules.md', 'Exemples complets'):
        replace_once('- Négociation 40, soit +8 ;', '- Persuasion 40, soit +8 ;')
        notes.append('Harmonisation éditoriale : dans « La négociation du registre », « Négociation 40 » devient « Persuasion 40 », compétence du catalogue correspondant à l’action décrite. Le score et le calcul restent identiques.')
    if (part_name, title) == ('03_talents.md', 'Magie systémique'):
        replace_once('Un échec de marge 5 ou plus provoque', 'Un échec de 5 points ou plus (marge ≤ −5) provoque')
        notes.append('Harmonisation du talent 88, Rupture de trame : « échec de marge 5 ou plus » est explicité en « échec de 5 points ou plus (marge ≤ −5) », selon la convention de marge signée du manuel.')

    if (part_name, title) in {
        ('01_foundations.md', 'Trois façons de consulter ce manuel'),
        ('02_progression_skills.md', 'Créer son personnage'),
        ('03_talents.md', 'Acquisition, coût et rangs'),
    }:
        notes.append('Contradiction de conception non arbitrée : la création standard donne une compétence à 15 au maximum et demande de choisir un talent initial, mais tous les talents du catalogue exigent au moins une compétence à 25. Le niveau 2 accorde bien un point ; cette adaptation ne décide ni d’une exception aux prérequis ni d’une règle de report de son achat.')
    if (part_name, title) == ('04_play_rules.md', 'Dialogues, factions et crimes'):
        notes.append('Ambiguïté de conception non arbitrée : le contexte ajouté au seuil social et les bonus favorables à l’acteur ne sont pas distingués clairement dans la source. Cette adaptation conserve la formule et ne décide pas du signe ni du côté d’application de ces modificateurs.')
    if (part_name, title) == ('02_progression_skills.md', 'Créer son personnage'):
        notes.append('À préciser par le module : les origines, langues, contacts et équipements disponibles. Le manuel ne fournit pas de budget d’équipement initial ni de catalogue de formules magiques de départ ; aucun choix supplémentaire n’est inventé ici.')
    if (part_name, title) == ('04_play_rules.md', 'Magie systémique'):
        notes.append('À préciser par le module : les formules accessibles au départ, leurs sources d’apprentissage et leurs conditions concrètes, notamment la portée. Cette grammaire générale ne constitue pas un catalogue de sorts initialement connus.')
    if part_name == '06_player_aids.md' and title in {'Feuille de personnage', 'Journal d’apprentissage'}:
        notes.append('Modèle à consulter : les cases présentées ici ne sont pas saisissables et aucun personnage ni journal de partie n’est enregistré par cette page.')
    return content, notes

def catalogue_entries(title, body):
    """Split domains before skills so a domain preamble never joins the previous skill."""
    domains = re.split(r'^### (.+)$', body, flags=re.M)
    catalogue = domains[0]
    skills = []
    for domain, section in zip(domains[1::2], domains[2::2]):
        sheets = re.split(r'^#### (.+)$', section, flags=re.M)
        introduction = sheets[0]
        catalogue += '### ' + domain + introduction
        for name, content in zip(sheets[1::2], sheets[2::2]):
            skills.append({
                'name': name.replace('`', ''), 'content': content,
                'sourceText': '#### ' + name + content,
                'domain': domain, 'domainIntro': introduction.strip(),
            })
    return [{'name': title, 'content': catalogue, 'sourceText': '## ' + title + body}] + skills

def compile_handbook(root):
    """Return guide pages, talents and image names without writing or copying any file."""
    root = Path(root)
    handbook, talents = [], []
    images = set()
    groups = ['Premiers pas', 'Personnage et compétences', 'Talents', 'Règles de jeu', 'Annexes techniques', 'Aides de jeu']
    parts = sorted((root / 'docs/design/player-handbook/parts').glob('*.md'))
    assert len(parts) == 6, 'Expected six canonical handbook parts'
    for number, part in enumerate(parts):
        text = part.read_text(encoding='utf-8-sig')
        # Each H2 section is a reading page; nested headings remain local navigation.
        sections = re.split(r'^## (.+)$', text, flags=re.M)
        preamble = re.sub(r'^# .+$|<!--.*?-->', '', sections[0], flags=re.M).strip()
        entries = ([{'name': 'Ouverture du chapitre', 'content': preamble, 'sourceText': sections[0]}] if preamble else [])
        entries += [{'name': title, 'content': body, 'sourceText': '## ' + title + body} for title, body in zip(sections[1::2], sections[2::2])]
        for entry in entries:
            # The 42 skill sheets get individual routes rather than a single enormous chapter.
            entries_for_page = catalogue_entries(entry['name'], entry['content']) if entry['name'] == 'Catalogue universel des compétences' else [entry]
            for item in entries_for_page:
                name = item['name']
                content, notes = editorial_content(part.name, name, item['content'])
                rendered, toc = markdown(content, images)
                page_id = f'g{number+1}-' + slug(name)
                skill = re.match(r'^\d+\. (.+) \(([a-z_]+)\)$', name)
                page = {'id': page_id, 'title': name, 'displayTitle': skill[1] if skill else name, 'skillId': skill[2] if skill else None, 'group': groups[number], 'html': rendered, 'toc': toc, 'text': name + '\n' + content, 'source': part.relative_to(root).as_posix(), 'sourceText': item['sourceText'], 'editorialNotes': notes}
                if skill:
                    page.update({'domain': item['domain'], 'domainIntro': item['domainIntro']})
                handbook.append(page)
                if number == 2:
                    for line in content.splitlines():
                        if not re.match(r'^\| \d+ \|', line):
                            continue
                        cells = [cell.strip() for cell in line.strip().strip('|').split('|')]
                        assert len(cells) == 6
                        talents.append({'id': 'talent-' + cells[0], 'title': cells[1].replace('**',''), 'category': name, 'pageId': page_id, 'cost': cells[2], 'requirements': cells[3], 'effect': cells[4], 'limits': cells[5]})
    return handbook, talents, images

def copy_frontend(root, output):
    template = root / CANONICAL_UI
    for name in ('index.html', 'app.js', 'codex-core.js', 'styles.css'):
        shutil.copyfile(template / name, output / name)


def build(root, art=None, output=None, *, check=False):
    root = root.resolve()
    if output is not None:
        output = output.resolve()
        if output == root / CANONICAL_UI:
            raise ValueError('Use the canonical content mode to refresh the launcher source')
        output.mkdir(parents=True, exist_ok=True)
    design = root / 'docs/design'
    manifest = {'schema': 1, 'notice': 'Local preview only. Canonical documents remain design proposals, not runtime qualification.', 'sources': []}
    def record(path, destination=None):
        if output is None:
            return
        resolved = path.resolve()
        if resolved.is_relative_to(root):
            source = resolved.relative_to(root).as_posix()
        else:
            source = f'external-source/{destination or resolved.name}'
        manifest['sources'].append({'path': source, 'sha256': hashlib.sha256(path.read_bytes()).hexdigest(), 'destination': destination})
    def copy(path, dest):
        if output is None:
            return
        target = output / dest
        target.parent.mkdir(parents=True, exist_ok=True)
        if path.resolve() != target.resolve():
            shutil.copy2(path, target)
        record(path, dest)
    handbook, talents, images = compile_handbook(root)
    for part in sorted((design / 'player-handbook/parts').glob('*.md')):
        record(part)
    bestiary_file = design / 'bestiary/bestiary.json'
    bestiary = json.loads(bestiary_file.read_text(encoding='utf-8-sig'))
    record(bestiary_file)
    if bestiary.get('expansion_wave', {}).get('research_document'):
        copy(bestiary_file.parent / bestiary['expansion_wave']['research_document'], 'sources/bestiary-research.md')
    creatures = []
    for relative in bestiary['entries']:
        path = bestiary_file.parent / relative
        creature = json.loads(path.read_text(encoding='utf-8-sig'))
        record(path)
        if 'origin_notes' in creature:
            creature['origin_notes'] = creature['origin_notes'].replace(HISTORICAL_ASSET_MANIFEST, PORTABLE_ASSET_MANIFEST)
        creature['source'] = path.relative_to(root).as_posix()
        for plate in creature['plates']:
            copy(design / 'assets/bestiary' / plate['image'], 'assets/bestiary/' + plate['image'])
        creatures.append(creature)
    for name in sorted(images):
        copy(design / 'assets/player-handbook' / name, 'assets/guide/' + name)
    for category in ['bestiary', 'player-handbook']:
        provenance = design / 'assets' / category / 'asset-provenance.json'
        copy(provenance, f'sources/{category}-asset-provenance.json')
        for record_file in json.loads(provenance.read_text(encoding='utf-8-sig')).get('record_files', []):
            copy(provenance.parent / record_file, 'sources/' + record_file)
    copy(art or root / CANONICAL_UI / 'assets/aube.png', 'assets/aube.png')
    data = {'schema': 2, 'guide': handbook, 'talents': talents, 'creatures': creatures, 'guideVersion': '0.1', 'bestiaryVersion': bestiary['bestiary_id'].rsplit('.v', 1)[-1], 'bestiaryExpansion': bestiary.get('expansion_wave')}
    content = ('window.FORGE_CONTENT = ' + json.dumps(data, ensure_ascii=False).replace('<', '\\u003c') + ';\n').encode('utf-8')
    content_path = (output or root / CANONICAL_UI) / 'content.js'
    if check:
        if content_path.read_bytes() != content:
            raise SystemExit(f'Stale generated content: {content_path}')
    else:
        content_path.write_bytes(content)
    if output is not None:
        (output / 'sources/manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding='utf-8')
        copy_frontend(root, output)
    print(f'{len(handbook)} guide pages, {len(creatures)} creatures, {len(images)} handbook images | {content_path}')


def main(default_output=None, default_art=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=DEFAULT_ROOT)
    parser.add_argument('--art', type=Path, default=default_art, help='Artwork to copy into a prototype output')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--output', type=Path, help='Generate the complete local prototype in this directory')
    mode.add_argument('--check', action='store_true', help='Verify the launcher content without rewriting it')
    args = parser.parse_args()
    output = None if args.check else args.output or default_output
    build(args.root, args.art, output, check=args.check)

if __name__ == '__main__':
    main()
