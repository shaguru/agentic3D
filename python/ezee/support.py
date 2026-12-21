"""Print a local, shareable EZEE diagnostic summary. No files are written or uploaded."""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

# Only fixed labels and aggregate counts may enter the report. CLI text, paths,
# names, IDs, content hashes and newly added fields stay local by default.
ERROR_CODES = frozenset('invalid_argument invalid_mesh unsupported_schema modifier_evaluation_failed io_error invalid_json'.split())
ASSET_STATES = frozenset('ready unresolved missing invalid_path outside_project too_large decode_error unsupported_format budget_exceeded'.split())


def count(value):
    if type(value) is not int or not 0 <= value <= (2**63 - 1):
        raise ValueError('invalid_count')
    return value


def query(binary, *args):
    try:
        result = subprocess.run([binary, *args], capture_output=True, timeout=60, stdin=subprocess.DEVNULL)
        if result.returncode:
            error = json.loads(result.stderr).get('code')
            return None, error if isinstance(error, str) and error in ERROR_CODES else 'cli_failure'
        return json.loads(result.stdout), None
    except subprocess.TimeoutExpired:
        return None, 'timeout'
    except (AttributeError, OSError, ValueError):
        return None, 'cli_failure'


def report(binary, project):
    resolved = shutil.which(str(binary))
    if not resolved:
        raise ValueError('binary_unavailable')
    binary = Path(resolved).resolve(strict=True)
    digest = hashlib.sha256()
    with binary.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    output = {'report_version': 1, 'cli_sha256': digest.hexdigest()}
    # Use separate read-only probes so a missing texture or unreadable project
    # can still produce an actionable classification, without its error string.
    scene, err = query(binary, 'summary', project, '--include-hidden', '--target', 'source', '--max-objects', '1')
    if err:
        output['scene'] = {'error': err}
    else:
        output['scene'] = {key: count(scene[key]) for key in ('object_count', 'material_count', 'schema_version')}
        output['scene']['source_mesh'] = {k: count(scene['mesh'][k]) for k in ('vertices', 'edges', 'faces', 'triangles', 'boundary_edges')}
    assets, err = query(binary, 'assets', project)
    if err:
        output['assets'] = {'error': err}
    else:
        if not isinstance(assets, list):
            raise ValueError('invalid_assets')
        states = Counter()
        for asset in assets:
            state = asset.get('status')
            states[state if isinstance(state, str) and state in ASSET_STATES else 'other'] += 1
        output['assets'] = {'references_by_status': dict(states)}
    return output


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('project', type=Path)
    parser.add_argument('--binary', default=os.environ.get('EZEE_BINARY') or 'ezee')
    args = parser.parse_args(argv)
    try:
        output = report(args.binary, args.project)
    except (OSError, ValueError, AttributeError, KeyError, TypeError):
        print('Could not create a diagnostic summary. Check the CLI and project locally.', file=sys.stderr)
        return 1
    print(json.dumps(output, indent=2, sort_keys=True))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
