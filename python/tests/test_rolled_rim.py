"""The same open rim through the editor's shared command and agent transports."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from ezee import Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get('EZEE_BINARY', str(ROOT / 'target/debug' / ('ezee.exe' if os.name == 'nt' else 'ezee')))


class RolledRimContract(unittest.TestCase):
    def test_sheet_preview_history_reopen_and_mcp(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            root = Path(directory)
            obj = app.create_plane('Sheet', width=4, length=2)
            app.save(root / 'sheet.ezee')
            original = obj.inspect()['mesh']
            before = app.inspect()
            args = dict(object_id=int(obj), edge={'from': 2, 'to': 1}, radius=0.25,
                        segments=4, side='against_normal')
            commands = [{'command': 'mesh.roll_boundary_edge', 'args': args}]
            dry = app.batch(commands, dry_run=True)
            self.assertEqual(app.inspect(), before)
            result = app.commands.mesh_roll_boundary_edge(**args)
            self.assertEqual(dry['results'][0]['data'], result)
            mesh = obj.inspect()['mesh']
            self.assertEqual(mesh['faces'][:1], original['faces'])
            self.assertEqual(mesh['vertices'][:4], original['vertices'])
            self.assertEqual((len(mesh['vertices']), len(mesh['faces'])), (12, 5))
            lip = result['change']['selected_edges'][0]
            lip_positions = [v['position'] for v in mesh['vertices'] if v['id'] in lip.values()]
            self.assertEqual(sorted(lip_positions), [[-2, -1.25, -0.25], [2, -1.25, -0.25]])
            after = app.inspect()
            journal = app.command_log()
            with self.assertRaises(EzeeError):
                app.commands.mesh_roll_boundary_edge(**args)
            self.assertEqual(app.inspect(), after)
            self.assertEqual(app.command_log(), journal)
            app.undo()
            self.assertEqual(app.inspect()['digest'], before['digest'])
            self.assertEqual(obj.inspect()['mesh'], {**original, 'next_component_id': mesh['next_component_id']})
            app.redo()
            self.assertEqual(app.inspect()['digest'], after['digest'])
            app.save(root / 'rim.ezee')
            with Client(BINARY, project=root / 'rim.ezee') as reopened:
                self.assertEqual(reopened.inspect()['digest'], after['digest'])
            (root / 'base.ezee').write_text(json.dumps(journal['base']), encoding='utf-8')
            with Client(BINARY, project=root / 'base.ezee') as replay:
                replay.replay_command_log(journal)
                self.assertEqual(replay.inspect()['digest'], after['digest'])
            calls = [{'jsonrpc': '2.0', 'id': 1, 'method': 'initialize', 'params': {}},
                     {'jsonrpc': '2.0', 'id': 2, 'method': 'tools/call', 'params': {
                         'name': 'ezee_execute', 'arguments': {'project_id': before['project_id'],
                         'expected_revision': before['revision'], 'commands': commands}}}]
            proc = subprocess.run([sys.executable, '-m', 'ezee.mcp', '--binary', BINARY,
                                   '--project', str(root / 'sheet.ezee')],
                                  input=''.join(json.dumps(x) + '\n' for x in calls),
                                  text=True, capture_output=True, check=True, timeout=30)
            answer = json.loads(proc.stdout.splitlines()[-1])['result']
            self.assertFalse(answer['isError'], answer)
            self.assertEqual(answer['structuredContent']['results'][0]['data'], result)
            self.assertEqual(answer['structuredContent']['digest'], after['digest'])
