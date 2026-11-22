import io
import unittest

from PIL import Image, PngImagePlugin
from classify_preview_pixel_groups import metadata


def make_image(date, gamma=None):
    image = Image.new('RGBA', (2, 2), (1, 2, 3, 4))
    info = PngImagePlugin.PngInfo()
    info.add_text('Date', date)
    output = io.BytesIO()
    image.save(output, format='PNG', pnginfo=info)
    return output.getvalue()


class MetadataTests(unittest.TestCase):
    def test_dates_are_retained_as_full_metadata_but_not_color(self):
        a = metadata(make_image('first'))
        b = metadata(make_image('second'))
        self.assertNotEqual(a[0], b[0])
        self.assertEqual(a[1], b[1])


if __name__ == '__main__':
    unittest.main()
