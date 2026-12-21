"""Create three editable lesson starts, or check the supplied projects without rewriting them."""
from __future__ import annotations

import argparse
import os
from pathlib import Path

from ezee import Client
from modeling_workflows import check_checkpoint, load_fixtures, snapshot

LESSONS = {'beveled-prop': (5, 7), 'handle': (7, 9), 'chair': (18, 20)}
EXAMPLES = Path(__file__).resolve().parent


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', default=os.environ.get('EZEE_BINARY') or 'ezee')
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--check', action='store_true', help='verify the supplied files and solve each exercise in memory')
    mode.add_argument('--output', type=Path, help='create the projects here (existing files are refused)')
    args = parser.parse_args()
    directory = (args.output or EXAMPLES).resolve()
    fixtures = {f['id']: f for f in load_fixtures()}
    paths = {key: directory / f'lesson-{key}.ezee' for key in LESSONS}
    if args.output:
        if any(p.exists() for p in paths.values()):
            parser.error('an output project already exists; choose a fresh folder')
        directory.mkdir(parents=True, exist_ok=True)
    for name, (start, finish) in LESSONS.items():
        f = fixtures[name]
        points = {p['after_command']: p for p in f['checkpoints']}
        # A bare SDK session starts empty. Derive the learner's starting state
        # from the same numbered commands documented in the full exercise.
        with Client(args.binary) as source:
            for cmd in f['command_array'][:start]:
                source.command(cmd['command'], **cmd.get('args', {}))
            check_checkpoint(snapshot(source.inspect()), points[start], name)
            if args.output:
                source.save(paths[name])
        with Client(args.binary, project=paths[name]) as student:
            check_checkpoint(snapshot(student.inspect()), points[start], name)
            for cmd in f['command_array'][start:finish]:
                student.command(cmd['command'], **cmd.get('args', {}))
            check_checkpoint(snapshot(student.inspect()), points[finish], name)
            mesh = student.summary(target='source')['mesh']
            print(f"{name}: reproduced start; solved exercise -> {mesh['vertices']} vertices / {mesh['faces']} faces")


if __name__ == '__main__':
    main()
