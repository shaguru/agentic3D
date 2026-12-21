"""Measure full scene.inspect replies before and after a real transform; no GPU or files written by the service."""
from __future__ import annotations

import argparse
import json
import platform
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
from benchmark_alpha import Client, dense_commands, sha256, stats

PROJECTS = ('examples/lesson-beveled-prop.ezee', 'examples/lesson-handle.ezee', 'examples/lesson-chair.ezee',
            'assets/samples/studio-enclosure.ezee', 'assets/samples/twist-column.ezee')


def measure(binary, path, samples):
    with Client(binary, project=path, timeout=90) as app:
        if path is None:
            app.batch(dense_commands(32, 12))  # 12 objects, 24,576 triangles
        initial = app.inspect()
        first = initial['objects'][0]
        transform = dict(first['transform'])
        x, y, z = transform['translation']
        dirty, warm = [], []
        for i in range(samples):
            transform['translation'] = [x + 0.5 + i, y, z]
            app.commands.scene_transform(object_id=first['id'], transform=transform)
            expected_revision = app.revision
            replies = []
            for times in (dirty, warm):
                start = time.perf_counter_ns()
                info = app.inspect()
                times.append((time.perf_counter_ns() - start) / 1e6)
                replies.append(info)
            if replies[0] != replies[1] or info['revision'] != expected_revision or info['digest'] == initial['digest']:
                raise ValueError('inspect did not return the committed scene')
            if info['objects'][0]['transform'] != transform or len(info['objects']) != initial['object_count']:
                raise ValueError('inspect omitted the edit or an object')
            app.undo()
            if app.inspect()['digest'] != initial['digest']:
                raise ValueError('Undo failed to restore the fixture')
        return {'fixture': path.relative_to(ROOT).as_posix() if path else '12-object 32x32 quad-grid assembly',
                'fixture_digest': initial['digest'], 'objects': len(initial['objects']),
                'source_triangles': sum(o['mesh']['triangles'] for o in initial['objects']),
                'post_edit': stats(dirty), 'repeat': stats(warm)}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True, help='Fresh JSON report path')
    p.add_argument('--samples', type=int, default=30, choices=range(20, 101), metavar='20..100')
    args = p.parse_args()
    if args.output.exists(): p.error('choose a fresh report path')
    binary = args.binary.resolve(strict=True); fingerprint = sha256(binary)
    results = [measure(binary, path, args.samples) for path in [*(ROOT / n for n in PROJECTS), None]]
    if sha256(binary) != fingerprint: raise RuntimeError('CLI changed during benchmark')
    passed = all(r[k]['max_ms'] < 200 for r in results for k in ('post_edit', 'repeat'))
    report = {'protocol': 1, 'binary_sha256': fingerprint, 'harness_sha256': sha256(Path(__file__)),
              'os': platform.platform(), 'processor': platform.processor(), 'samples_per_case': args.samples,
              'method': 'scene.inspect', 'strict_budget_ms': 200, 'all_observations_under_budget': passed,
              'fixtures': results}
    with args.output.open('x', encoding='utf-8') as stream: print(json.dumps(report, indent=2), file=stream)
    for r in results: print(f"{r['fixture']}: post-edit p95 {r['post_edit']['p95_ms']:.2f} ms; repeated p95 {r['repeat']['p95_ms']:.2f} ms; maximum {max(r['repeat']['max_ms'],r['post_edit']['max_ms']):.2f} ms")
    return 0 if passed else 1


if __name__ == '__main__':
    raise SystemExit(main())
