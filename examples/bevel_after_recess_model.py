"""Generate the exact five-command bevel-after-recess regression artifacts."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from modeling_workflows import load_regression, run_fixture, write_json


def run_example(binary: str, output: Path, *, overwrite: bool = False) -> dict:
    output = output.resolve()
    report_path = output.with_suffix(".json")
    if report_path.exists() and not overwrite:
        raise FileExistsError("report exists; use --overwrite")
    fixture = load_regression()
    record = run_fixture(binary, output, fixture, overwrite=overwrite,
                         suffix_fixture_id=False, source_after_command=4)
    report = {"schema_version": 1, "fixture_id": fixture["id"],
              "fixture_sha256": hashlib.sha256(Path(fixture["commands_path"]).read_bytes()).hexdigest(),
              "command_count": 5, "gate": "open" if record["expected_failure"] else "passed",
              **record}
    write_json(report_path, report)
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/bevel-after-recess-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output, overwrite=args.overwrite), indent=2))


if __name__ == "__main__":
    main()
