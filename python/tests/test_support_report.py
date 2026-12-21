import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from ezee import Client, support

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get('EZEE_BINARY', str(ROOT / 'target/debug' / ('ezee.exe' if os.name == 'nt' else 'ezee')))


class SupportReportTests(unittest.TestCase):
    def test_real_cli_exports_aggregate_counts_without_project_or_asset_data(self):
        secret = 'PRIVATE-marker-4f6e8e'
        with tempfile.TemporaryDirectory(prefix=secret) as tmp:
            project = Path(tmp) / (secret + '.ezee')
            with Client(BINARY) as app:
                obj = app.create_cube(secret)
                app.create_material({'name': secret, 'base_color': [1, 1, 1, 1], 'roughness': 0.5, 'metallic': 0.0, 'base_color_texture': {'path': secret+'.png', 'color_space': 'srgb'}})
                app.assign_material(obj, secret); app.save(project)
                project_id = app.project_id
            before = project.read_bytes()
            result = subprocess.run([sys.executable, '-m', 'ezee.support', project, '--binary', BINARY], capture_output=True, check=True)
            text = result.stdout.decode(); data = json.loads(text)
            self.assertNotIn(secret, text); self.assertNotIn(project_id, text); self.assertEqual(result.stderr, b'')
            self.assertEqual(data['assets'], {'references_by_status': {'missing': 1}})
            self.assertEqual(data['scene']['source_mesh']['vertices'], 8)
            self.assertEqual(project.read_bytes(), before)
            # On a corrupt document the original parser diagnostic is also private.
            project.write_text(secret)
            broken = support.report(BINARY, project)
            self.assertEqual(broken['scene'], {'error': 'invalid_json'}); self.assertNotIn(secret, str(broken))

    def test_unrecognized_error_codes_and_asset_statuses_do_not_escape(self):
        marker = r'C:\private\token=abcdefghijk'
        result = subprocess.CompletedProcess([], 1, stdout=b'', stderr=json.dumps({'code': marker, 'message': marker}).encode())
        with patch.object(support.subprocess, 'run', return_value=result):
            self.assertEqual(support.query(BINARY, 'assets'), (None, 'cli_failure'))
        mocked = [(None, 'invalid_json'), ([{'status': marker, 'path': marker, 'token': marker}], None)]
        with patch.object(support, 'query', side_effect=mocked):
            data = support.report(sys.executable, 'unused')
        self.assertEqual(data['assets'], {'references_by_status': {'other': 1}}); self.assertNotIn('private', str(data))
