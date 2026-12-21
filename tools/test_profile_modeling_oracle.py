"""Offline fixture-verifier tests. Synthetic observations here are not native UI evidence."""
import copy
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from uuid import UUID


TOOL = Path(__file__).with_name('profile_modeling_oracle.py')
SPEC = importlib.util.spec_from_file_location('profile_modeling_oracle', TOOL)
oracle = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(oracle)


def content(index):
    return sha256(f'test state {index}'.encode()).hexdigest()


def example(profile='blender', project=1):
    edge, loop_edge = {'from': 2, 'to': 6}, {'from': 1, 'to': 5}
    transitions = [
        ('scene.create_cube', {'name': 'Cube', 'size': 2.0}, 8, 6, [], []),
        ('mesh.select_edges', {'object_id': 1, 'edges': [edge]}, 8, 6, [edge], []),
        ('mesh.bevel_edges', {'object_id': 1, 'edges': [edge], 'width': 0.1, 'segments': 4, 'profile': 0.5}, 16, 10, [], []),
        ('mesh.select_faces', {'object_id': 1, 'face_ids': [47]}, 16, 10, [], [47]),
        ('mesh.extrude', {'object_id': 1, 'face_ids': [47], 'distance': 0.4}, 24, 18, [], [67]),
        ('mesh.inset', {'object_id': 1, 'face_ids': [67], 'amount': 0.0152}, 32, 26, [], [87]),
        ('mesh.select_edges', {'object_id': 1, 'edges': [loop_edge]}, 32, 26, [loop_edge], []),
        ('mesh.loop_cut', {'object_id': 1, 'edge': loop_edge, 'position': 0.5}, 40, 34, [], []),
    ]
    states, steps, entries, undos = [], [], [], []
    for idx, (name, args, v, f, edges, faces) in enumerate(transitions):
        rev = idx + 1
        selection = {'active_object': 1, 'vertices': [], 'edges': edges, 'faces': faces}
        snap = {'revision': rev, 'digest': content(rev), 'selection': selection, 'vertices': v, 'faces': f}
        origin = {'client': 'native', 'action': name} if idx else {'client': 'core', 'action': 'scene.execute'}
        entries.append({'sequence': idx, 'revision_before': idx, 'revision_after': rev, 'origin': origin,
                        'digest_before': content(idx), 'digest_after': content(rev),
                        'operation': {'type': 'execute', 'commands': [{'command': name, 'args': args}]}})
        if name in oracle.OPERATIONS:
            steps.append({'command': name, 'before': copy.deepcopy(states[-1]), 'after': copy.deepcopy(snap),
                          'preview': {'source': 'windows-uia', 'label': oracle.OPERATIONS[name],
                                      'text': f'Preview: {v} vertices / {f} faces', 'revision': idx, 'digest': content(idx)}})
        states.append(snap)
    for i in reversed(range(1, len(states))):
        target = copy.deepcopy(states[i-1]); target['revision'] = len(entries) + 1
        entries.append({'sequence': len(entries), 'revision_before': len(entries), 'revision_after': target['revision'],
                        'origin': {'client': 'native', 'action': 'history.undo'}, 'operation': {'type': 'undo'},
                        'digest_before': states[i]['digest'], 'digest_after': target['digest']})
        undos.append({'command': transitions[i][0], 'after': target})
    return {'profile': profile, 'project_id': str(UUID(int=project)), 'editor_sha256': content(100),
            'profile_observed': oracle.PROFILES[profile], 'native_entries': entries,
            'start': states[0], 'final': copy.deepcopy(undos[-1]['after']), 'steps': steps, 'undos': undos}


class OracleTests(unittest.TestCase):
    def test_three_profiles_and_interleaved_selection_undos(self):
        runs = [example(key, i+1) for i, key in enumerate(('max', 'blender', 'maya'))]
        self.assertEqual([r['undo_steps'] for r in oracle.verify_matrix(runs)], [7, 7, 7])
        for field, wrong in [('editor_sha256', content(0)), ('project_id', runs[0]['project_id'])]:
            with self.subTest(field=field):
                altered = copy.deepcopy(runs); altered[-1][field] = wrong
                with self.assertRaises(ValueError): oracle.verify_matrix(altered)
        with self.assertRaisesRegex(ValueError, 'duplicate or missing'):
            oracle.verify_matrix([runs[0], runs[1], example('blender', 4)])

    def test_reject_edited_journal_and_foreign_commands(self):
        for key, wrong in [('sequence', 3), ('revision_before', 3), ('revision_after', 3),
                           ('origin', {'client': 'agent', 'action': 'mesh.select_edges'}), ('digest_before', content(0))]:
            with self.subTest(field=key):
                entries = example()['native_entries']; entries[1][key] = wrong
                with self.assertRaises(ValueError): oracle.verify_journal(entries)
        entries = example()['native_entries']; entries[1]['origin']['action'] = 'mesh.transform_vertices'
        entries[1]['operation']['commands'][0]['command'] = 'mesh.transform_vertices'
        with self.assertRaisesRegex(ValueError, 'non-fixture edit'): oracle.verify_journal(entries)
        entries = example()['native_entries']; entries[2]['operation']['commands'] *= 2
        with self.assertRaisesRegex(ValueError, 'batch'): oracle.verify_journal(entries)
        entries = example()['native_entries']; entries[8]['digest_after'] = content(222)
        with self.assertRaisesRegex(ValueError, 'undo did not reverse'): oracle.verify_journal(entries)
        with self.assertRaisesRegex(ValueError, 'did not undo'): oracle.verify_journal(example()['native_entries'][:-1])

    def test_observations_must_match_targets_preview_and_undo(self):
        for field, wrong in [('text', 'Preview: 8 vertices / 6 faces'), ('source', 'inferred'),
                             ('label', 'Loop cut'), ('revision', 99), ('digest', content(77))]:
            with self.subTest(field=field):
                report = example(); report['steps'][0]['preview'][field] = wrong
                with self.assertRaisesRegex(ValueError, 'preview'): oracle.verify_run(report)
        report = example(); report['steps'][0]['before']['selection']['edges'][0]['to'] = 7
        with self.assertRaisesRegex(ValueError, 'journal target'): oracle.verify_run(report)
        report = example(); report['undos'][0]['after']['faces'] = 6
        with self.assertRaises(ValueError): oracle.verify_run(report)
        report = example(); del report['undos'][1]
        with self.assertRaisesRegex(ValueError, 'missing native Undo'): oracle.verify_run(report)
        report = example(); report['undos'][1]['command'] = 'mesh.inset'
        with self.assertRaisesRegex(ValueError, 'history label'): oracle.verify_run(report)
        report = example(); report['final']['selection']['vertices'] = [1]
        with self.assertRaisesRegex(ValueError, 'cube was not restored'): oracle.verify_run(report)

    def test_cli_separates_journal_history_from_native_reports_and_matches_binary(self):
        with tempfile.TemporaryDirectory() as td:
            path, binary = Path(td)/'report.json', Path(td)/'test.bin'
            binary.write_bytes(b'synthetic build')
            report = example()
            def run(*args):
                return subprocess.run([sys.executable, str(TOOL), str(path), *args], capture_output=True, text=True)
            path.write_text(json.dumps({'native_entries': report['native_entries']}))
            proc = run('--journal-only'); self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertEqual(json.loads(proc.stdout)['selection_undos'], 3)
            self.assertNotEqual(run().returncode, 0)
            path.write_text(json.dumps(report)); self.assertNotEqual(run('--binary', str(binary)).returncode, 0)
            report['editor_sha256'] = sha256(binary.read_bytes()).hexdigest(); path.write_text(json.dumps(report))
            proc = run('--binary', str(binary)); self.assertEqual(proc.returncode, 0, proc.stderr)


if __name__ == '__main__':
    unittest.main()
