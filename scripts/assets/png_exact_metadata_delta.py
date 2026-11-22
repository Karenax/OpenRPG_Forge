"""Build a reversible PNG chunk delta against an image with the same pixel data."""
import base64
import hashlib
import struct
import zlib

SIGNATURE = b'\x89PNG\r\n\x1a\n'


def chunks(raw):
    if not raw.startswith(SIGNATURE):
        raise ValueError('not a PNG')
    at, out = len(SIGNATURE), []
    while at < len(raw):
        if len(raw) - at < 12:
            raise ValueError('truncated PNG')
        size = struct.unpack_from('>I', raw, at)[0]
        end = at + size + 12
        if end > len(raw):
            raise ValueError('truncated PNG chunk')
        chunk = raw[at:end]
        typ = chunk[4:8]
        if zlib.crc32(chunk[4:-4]) & 0xffffffff != struct.unpack('>I', chunk[-4:])[0]:
            raise ValueError('PNG CRC mismatch')
        out.append((typ, chunk))
        at = end
        if typ == b'IEND':
            if at != len(raw):
                raise ValueError('trailing PNG data')
            break
    if not out or out[0][0] != b'IHDR' or out[-1][0] != b'IEND':
        raise ValueError('invalid PNG structure')
    return out


def make(base, original):
    base_chunks, old_chunks = chunks(base), chunks(original)
    if [x[0] for x in base_chunks] != [x[0] for x in old_chunks]:
        raise ValueError('PNG chunk layouts differ')
    replacements = []
    for index, ((typ, a), (_, b)) in enumerate(zip(base_chunks, old_chunks)):
        if a != b:
            # PNG critical chunks use an uppercase first byte. Never share a
            # thumbnail when compressed image data or interpretation differ.
            if typ[0] & 0x20 == 0:
                raise ValueError('critical PNG chunk differs')
            replacements.append({'index': index, 'chunk_base64': base64.b64encode(b).decode('ascii')})
    recipe = {'schema': 'openrpg.png-ancillary-delta.v1',
              'base_sha256': hashlib.sha256(base).hexdigest(),
              'original_sha256': hashlib.sha256(original).hexdigest(),
              'original_bytes': len(original), 'replacements': replacements}
    if restore(base, recipe) != original:
        raise ValueError('PNG delta reconstruction failed')
    return recipe


def restore(base, recipe):
    if recipe.get('schema') != 'openrpg.png-ancillary-delta.v1' or hashlib.sha256(base).hexdigest() != recipe.get('base_sha256'):
        raise ValueError('wrong base PNG')
    parts = [chunk for _, chunk in chunks(base)]
    seen = set()
    for item in recipe['replacements']:
        index = item['index']
        if not isinstance(index, int) or index < 0 or index >= len(parts) or index in seen:
            raise ValueError('invalid chunk index')
        replacement = base64.b64decode(item['chunk_base64'], validate=True)
        # Validate framing, CRC, and same ancillary chunk type.
        if (len(replacement) < 12 or struct.unpack('>I', replacement[:4])[0] != len(replacement) - 12
                or replacement[4:8] != parts[index][4:8] or replacement[4] & 0x20 == 0
                or zlib.crc32(replacement[4:-4]) & 0xffffffff != struct.unpack('>I', replacement[-4:])[0]):
            raise ValueError('invalid replacement chunk')
        parts[index] = replacement
        seen.add(index)
    result = SIGNATURE + b''.join(parts)
    if len(result) != recipe.get('original_bytes') or hashlib.sha256(result).hexdigest() != recipe.get('original_sha256'):
        raise ValueError('reconstructed PNG mismatch')
    return result
