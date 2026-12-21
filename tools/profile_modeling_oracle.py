"""Check native profile modeling evidence without operating the desktop.

A profile record passed to verify_run(run) has these keys:
  profile ('max'/'blender'/'maya'), project_id (fresh UUID), editor_sha256,
  profile_observed (literal preset label observed in the native editor),
  native_entries (the complete scene.command_log entries, starting with the cube),
  start and final ({revision, digest, vertices, faces, selection} from independent reads),
  steps (four {command, before, after, preview} in Bevel/Extrude/Inset/Loop order),
  undos (in observed order, one {command, after} per Undo; command is the name of
  the history entry being reversed, after is the independently read snapshot).
Each preview has {source: 'windows-uia' or 'visible-editor', label, text, revision,
  digest}; text is the actual 'Preview: N vertices / M faces' line, and revision
  and digest are from the committed scene while the draft is open. Before/after
  use the same snapshot fields as start/final. An observer must actually inspect
  the active operation, not infer its name from a button in the operation chooser.
The runner obtains OS input/preview evidence; journals alone cannot prove that
input was native, and origin labels are caller-supplied, not authentication.
verify_matrix(runs) checks reports from three runs. CLI: pass one or three JSON
paths; --journal-only checks native_entries without attesting to any UI evidence.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
from uuid import UUID


PROFILES = {"max": "3ds Max", "blender": "Blender", "maya": "Maya"}
OPERATIONS = {"mesh.bevel_edges": "Bevel selection", "mesh.extrude": "Extrude",
              "mesh.inset": "Inset", "mesh.loop_cut": "Loop cut"}
SELECTION = {"scene.select_objects", "scene.select_object", "scene.clear_selection",
             "mesh.select_vertices", "mesh.select_edges", "mesh.select_faces", "selection.modify_components"}


def require(ok, why):
    if not ok:
        raise ValueError(why)


def digest(value, label):
    require(isinstance(value, str) and re.fullmatch(r"[a-fA-F0-9]{64}", value), f"invalid {label}")
    return value.lower()


def counts(item):
    values = tuple(item.get(k) for k in ("vertices", "faces"))
    require(all(type(x) is int and x > 0 for x in values), "invalid observed mesh counts")
    return values


def valid_id(value):
    return type(value) is int and value > 0


def valid_edge(edge):
    return (isinstance(edge, dict) and set(edge) == {'from', 'to'}
            and valid_id(edge['from']) and valid_id(edge['to']) and edge['from'] < edge['to'])


def snapshot(item, revision, content, *, allow_inactive=False):
    require(isinstance(item, dict) and type(item.get("revision")) is int
            and item["revision"] == revision and item.get("digest") == content,
            f"scene observation does not match journal revision {revision}")
    sel = item.get("selection")
    require(isinstance(sel, dict) and 'active_object' in sel
            and ((valid_id(sel['active_object']) and sel['active_object'] == 1)
                 or (allow_inactive and sel['active_object'] is None))
            and all(isinstance(sel.get(k), list) for k in ('vertices', 'edges', 'faces'))
            and all(valid_id(i) for i in sel['vertices'] + sel['faces'])
            and all(valid_edge(e) for e in sel['edges'])
            and (sel['active_object'] is not None or not any(sel[k] for k in ('vertices', 'edges', 'faces'))),
            f"invalid cube/component selection at {revision}")
    return counts(item)


def verify_journal(entries):
    """Return the four journal entries and undo labels; never attest to a preview."""
    require(isinstance(entries, list) and 9 <= len(entries) <= 1024, "expected a bounded complete fixture journal")
    edits, applied, undone = [], [], []
    previous = None
    for idx, entry in enumerate(entries):
        require(isinstance(entry, dict) and type(entry.get('revision_after')) is int
                and entry['revision_after'] == idx + 1, 'missing or misordered journal revision')
        for k in ('sequence', 'revision_before'):
            if k in entry:
                require(type(entry[k]) is int and entry[k] == idx, f'discontinuous {k}')
        before = digest(entry.get('digest_before'), 'digest_before')
        after = digest(entry.get('digest_after'), 'digest_after')
        require(idx == 0 or before == previous, 'broken forward content digest chain')
        previous = after
        op, origin = entry.get('operation'), entry.get('origin')
        require(isinstance(op, dict) and isinstance(origin, dict), 'missing journal operation/origin')
        if op.get('type') == 'execute':
            commands = op.get('commands')
            require(not undone and isinstance(commands, list) and len(commands) == 1
                    and isinstance(commands[0], dict), 'injected batch or edit during undo')
            name = commands[0].get('command')
            if idx == 0:
                require(name == 'scene.create_cube' and origin == {'client':'core','action':'scene.execute'}
                        and commands[0].get('args') == {'name':'Cube','size':2.0}, 'not the native startup cube')
                continue
            require(origin == {'client':'native','action':name}, 'non-native or inconsistent command attribution')
            if name in OPERATIONS:
                require(commands[0].get('args', {}).get('object_id') == 1 and before != after,
                        'edit must change the fixture cube content')
                edits.append((name, entry))
            else:
                require(name in SELECTION, f'non-fixture edit: {name!r}')
            applied.append((name, before, after))
        elif op.get('type') == 'undo':
            require(origin == {'client':'native','action':'history.undo'} and applied,
                    'undo must be native and have a preceding transaction')
            name, prev_before, prev_after = applied.pop()
            require(before == prev_after and after == prev_before, f'undo did not reverse {name}')
            undone.append(name)
        else:
            raise ValueError(f'unexpected journal operation: {op.get("type")}')
    require([k for k, _ in edits] == list(OPERATIONS), 'expected exactly Bevel, Extrude, Inset, Loop cut in order')
    require(not applied and previous == entries[0]['digest_after'], 'did not undo to the original selected cube')
    return edits, undone


def verify_run(run):
    profile = run.get('profile')
    require(profile in PROFILES and run.get('profile_observed') == PROFILES[profile], 'preset not observed in the UI')
    require(isinstance(run.get('project_id'), str) and UUID(run['project_id']).int != 0, 'missing project UUID')
    editor = digest(run.get('editor_sha256'), 'editor SHA-256')
    entries = run.get('native_entries')
    edits, undone = verify_journal(entries)
    base = entries[0]['digest_after']
    start, final = run.get('start'), run.get('final')
    require(snapshot(start, 1, base) == (8, 6) and snapshot(final, len(entries), base) == (8, 6)
            and start['selection'] == final['selection']
            and all(not start['selection'][k] for k in ('edges', 'faces', 'vertices')), 'initial cube was not restored')
    steps = run.get('steps')
    require(isinstance(steps, list) and len(steps) == len(edits), 'incomplete operation observations')
    topology = (8, 6)
    seen = {}

    def observe(item, revision, content, **options):
        shape = snapshot(item, revision, content, **options)
        state = (shape, item['selection'])
        require(content not in seen or seen[content] == state,
                f'inconsistent observations of the same content at revision {revision}')
        seen[content] = state
        return shape

    observe(start, 1, base)
    for step, (name, entry) in zip(steps, edits):
        rev = entry['revision_after']
        require(step.get('command') == name, 'wrong observed operation')
        require(observe(step.get('before'), rev-1, entry['digest_before']) == topology, 'unexpected pre-edit topology')
        selection = step['before']['selection']
        component = 'edges' if name in ('mesh.bevel_edges', 'mesh.loop_cut') else 'faces'
        require(len(selection[component]) == 1, f'{name} requires one selected {component[:-1]}')
        arguments = entry['operation']['commands'][0]['args']
        target = ([arguments.get('edge')] if name == 'mesh.loop_cut' else
                  arguments.get('edges' if component == 'edges' else 'face_ids'))
        require(target == selection[component], f'{name} journal target differs from selected component')
        after = observe(step.get('after'), rev, entry['digest_after'])
        require(after[0] > topology[0] and after[1] > topology[1], f'{name} did not add fixture geometry')
        preview = step.get('preview')
        require(isinstance(preview, dict) and preview.get('source') in ('windows-uia', 'visible-editor')
                and preview.get('label') == OPERATIONS[name], f'{name} has no observed active preview')
        require(type(preview.get('revision')) is int and preview['revision'] == rev-1
                and preview.get('digest') == entry['digest_before'], f'{name} preview changed committed state')
        require(preview.get('text') == f'Preview: {after[0]} vertices / {after[1]} faces',
                f'{name} preview does not agree with applied geometry')
        topology = after
    undos = run.get('undos')
    require(isinstance(undos, list) and len(undos) == len(undone), 'missing native Undo observations')
    last_topology = topology
    expected = {step['command']: counts(step['before']) for step in steps}
    for observation, name, entry in zip(undos, undone, entries[-len(undone):]):
        rev = entry['revision_after']
        require(observation.get('command') == name, f'wrong reversed history label at {rev}')
        restored = observe(observation.get('after'), rev, entry['digest_after'], allow_inactive=True)
        require(restored == expected.get(name, last_topology), f'wrong restored topology after undo of {name}')
        last_topology = restored
    observe(final, len(entries), base)
    return {'profile':profile, 'project_id':str(UUID(run['project_id'])), 'editor_sha256':editor,
            'geometry_checkpoints': [[8, 6], *[list(counts(s['after'])) for s in steps]],
            'undo_steps':len(undone), 'base_digest':base}


def verify_matrix(runs):
    require(isinstance(runs, list) and len(runs) == 3, 'expected three separate profile runs')
    results = [verify_run(run) for run in runs]
    require({r['profile'] for r in results} == set(PROFILES), 'duplicate or missing preset')
    require(len({r['project_id'] for r in results}) == 3, 'reused document across presets')
    require(len({r['editor_sha256'] for r in results}) == 1, 'mixed editor builds')
    return results


def main():
    parser = argparse.ArgumentParser(description='Check observed native cube workflows against the complete transaction journals.')
    parser.add_argument('records', type=Path, nargs='+', help='one profile JSON file, or three files for the build matrix')
    parser.add_argument('--binary', type=Path, help='also compare the editor file to the recorded SHA-256')
    parser.add_argument('--journal-only', action='store_true', help='check the command journal and reverse digests only')
    args = parser.parse_args()
    if args.journal_only and (len(args.records) != 1 or args.binary):
        parser.error('--journal-only accepts one record and no --binary')
    try:
        runs = [json.loads(p.read_text(encoding='utf-8-sig')) for p in args.records]
        if args.journal_only:
            edits, undone = verify_journal(runs[0]['native_entries'])
            print(json.dumps({'scope': 'journal only; no UI or build verification',
                              'edits': [name for name, _ in edits], 'undo_steps': len(undone),
                              'selection_undos': sum(name in SELECTION for name in undone)}, indent=2))
            return
        results = [verify_run(runs[0])] if len(runs) == 1 else verify_matrix(runs)
        if args.binary:
            h = hashlib.sha256()
            with args.binary.open('rb') as f:
                for block in iter(lambda: f.read(1024*1024), b''):
                    h.update(block)
            require(results[0]['editor_sha256'] == h.hexdigest(), 'recorded hash does not match editor')
    except (OSError, ValueError, TypeError, AttributeError, KeyError) as err:
        parser.exit(1, f'evidence rejected: {err}\n')
    print(json.dumps({'scope':'single profile' if len(runs)==1 else 'three-profile matrix', 'runs':results}, indent=2))


if __name__ == '__main__':
    main()
