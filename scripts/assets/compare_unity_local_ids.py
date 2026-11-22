"""Compare Unity YAML modulo the document-local object identifiers only."""
import re

HEADER = re.compile(r'(?m)^--- !u!(\d+) &(-?\d+)(?=\s|$)')
LOCAL_REF = re.compile(r'\{fileID: (-?\d+)\}')


def local_id_mapping(left, right):
    """Return a verified left-to-right mapping, or None if YAML differs.

    This comparison does not check external references to these IDs.
    """
    headers = [list(HEADER.finditer(text)) for text in (left, right)]
    if not headers[0] or len(headers[0]) != len(headers[1]):
        return None
    if [m.group(1) for m in headers[0]] != [m.group(1) for m in headers[1]]:
        return None
    def normalize(text, matches):
        ids = [m.group(2) for m in matches]
        if '0' in ids or len(ids) != len(set(ids)):
            raise ValueError('ambiguous Unity local identifiers')
        mapping = {value: '<local-%d>' % i for i, value in enumerate(ids)}
        text = HEADER.sub(lambda m: '--- !u!' + m.group(1) + ' &' + mapping[m.group(2)], text)
        return LOCAL_REF.sub(lambda m: '{fileID: ' + mapping.get(m.group(1), m.group(1)) + '}', text)
    if normalize(left, headers[0]) != normalize(right, headers[1]):
        return None
    return {a.group(2): b.group(2) for a, b in zip(*headers)}


def compare(left, right):
    return local_id_mapping(left, right) is not None
