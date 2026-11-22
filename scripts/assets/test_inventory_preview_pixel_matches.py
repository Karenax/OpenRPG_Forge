import io
import unittest

from PIL import Image
from inventory_preview_pixel_matches import pixel_hash


class PixelTests(unittest.TestCase):
    def test_different_png_encoding_same_pixels_and_alpha_is_compared(self):
        image = Image.new('RGBA', (4, 4), (10, 20, 30, 40))
        a, b = io.BytesIO(), io.BytesIO()
        image.save(a, format='PNG', compress_level=0)
        image.save(b, format='PNG', compress_level=9)
        self.assertNotEqual(a.getvalue(), b.getvalue())
        self.assertEqual(pixel_hash(a.getvalue()), pixel_hash(b.getvalue()))
        image.putpixel((0, 0), (10, 20, 30, 41))
        c = io.BytesIO()
        image.save(c, format='PNG')
        self.assertNotEqual(pixel_hash(a.getvalue()), pixel_hash(c.getvalue()))


if __name__ == '__main__':
    unittest.main()
