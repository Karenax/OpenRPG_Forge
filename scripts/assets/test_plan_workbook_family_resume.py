import hashlib
from pathlib import Path
import tempfile
import unittest
import zipfile
from xml.sax.saxutils import escape

import plan_workbook_family_resume as planner


class WorkbookFamilyResumeTests(unittest.TestCase):
    def workbook(self, root, duplicate=False):
        path = Path(root) / 'fixture.xlsx'
        ns = planner.NS[1:-1]
        sheets = ''.join(f'<sheet name="{name}" sheetId="{i}"/>' for i, name in
                         enumerate(['a', 'b', 'c', 'd', 'Tâches Unity'], 1))
        rows = []
        for i, (state, task) in enumerate([('Source seule à convertir', 'one'),
                                           ('Variante à convertir', 'one' if duplicate else 'two'),
                                           ('Modèle présent au Vault', 'three')], 7):
            fields = {'C': 'pack', 'E': state, 'F': '0', 'G': 'a' * 32, 'I': task, 'N': 'inventory'}
            cells = ''.join(f'<c r="{col}{i}" t="inlineStr"><is><t>{escape(value)}</t></is></c>'
                            for col, value in fields.items())
            rows.append(f'<row r="{i}">{cells}</row>')
        with zipfile.ZipFile(path, 'w') as archive:
            archive.writestr('xl/workbook.xml', f'<workbook xmlns="{ns}"><sheets>{sheets}</sheets></workbook>')
            archive.writestr('xl/worksheets/sheet5.xml', f'<worksheet xmlns="{ns}"><sheetData>{"".join(rows)}</sheetData></worksheet>')
        return path, hashlib.sha256(path.read_bytes()).hexdigest()

    def test_grouping_and_no_qualification_from_pointers(self):
        with tempfile.TemporaryDirectory() as root:
            path, pin = self.workbook(root)
            result = planner.read_plan(path, pin, 'pack')
            self.assertEqual((result['tasks'], result['open_tasks'], result['qualified_skips']), (3, 2, 0))
            self.assertEqual(len(result['groups']), 2)
            self.assertTrue(all(x['decision'] == 'blocked' for x in result['groups']))
            self.assertTrue(all(x['geometry'] == 'unknown' for x in result['witnesses']))
            self.assertEqual(result, planner.read_plan(path, pin, 'pack'))
            with self.assertRaisesRegex(ValueError, 'SHA-256'):
                planner.read_plan(path, '0' * 64)

    def test_duplicate_task_refused(self):
        with tempfile.TemporaryDirectory() as root:
            path, pin = self.workbook(root, duplicate=True)
            with self.assertRaisesRegex(ValueError, 'duplicate task'):
                planner.read_plan(path, pin)


if __name__ == '__main__':
    unittest.main()
