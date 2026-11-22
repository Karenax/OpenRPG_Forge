import io
import unittest

from PIL import Image, PngImagePlugin
from png_exact_metadata_delta import make, restore


def png(date, color=(1, 2, 3, 4)):
    image = Image.new('RGBA', (4, 4), color)
    metadata = PngImagePlugin.PngInfo()
    metadata.add_text('Date', date)
    out = io.BytesIO()
    image.save(out, 'PNG', pnginfo=metadata)
    return out.getvalue()


class DeltaTests(unittest.TestCase):
    def test_restores_exact_metadata_and_checks_base(self):
        base, old = png('today'), png('yesterday')
        recipe = make(base, old)
        self.assertEqual(restore(base, recipe), old)
        with self.assertRaises(ValueError):
            restore(png('other'), recipe)

    def test_rejects_different_image_data_and_bad_crc(self):
        with self.assertRaisesRegex(ValueError, 'critical'):
            make(png('same'), png('same', (1, 2, 3, 5)))
        damaged = bytearray(png('x'))
        damaged[20] ^= 1
        with self.assertRaises(ValueError):
            make(png('x'), bytes(damaged))


if __name__ == '__main__':
    unittest.main()
