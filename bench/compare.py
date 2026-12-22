"""Compares throughput and peak memory, and prints a Markdown table.

    cargo build --release -p rattlejson-bench -p rattlejson-measure
    python bench/compare.py [--rattle PATH] [--mib 8] [--seconds 1] [--rounds 3]

PATH is a program that Rattle built, as bazel-bin/bench/native/measure. Each
operation runs in a process of its own, so that one's memory doesn't count for
another. The programs take turns, and each figure is the median of the rounds.
Peak memory is known on Linux only.
"""

import argparse
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = ".exe" if sys.platform == "win32" else ""
DOCUMENTS = {"records": "Records", "numbers": "Numbers", "strings": "Strings"}


def run(program, *arguments):
    out = subprocess.run([program, *map(str, arguments)], check=True, capture_output=True, text=True).stdout
    rate, peak = out.split()
    return float(rate), int(peak)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--rattle", type=Path)
    parser.add_argument("--mib", type=int, default=8)
    parser.add_argument("--seconds", type=float, default=1)
    parser.add_argument("--rounds", type=int, default=3)
    options = parser.parse_args()

    release = ROOT / "target" / "release"
    ours, serde = release / f"rattlejson-measure{EXE}", release / f"rattlejson-bench{EXE}"
    programs = {}
    if options.rattle:
        programs["RattleJSON, built by Rattle"] = (options.rattle.resolve(), ("parse", "validate", "write"))
    programs["RattleJSON, built by rustc"] = (ours, ("parse", "validate", "write"))
    programs["serde_json, built by rustc"] = (serde, ("parse", "write"))

    with tempfile.TemporaryDirectory() as folder:
        subprocess.run([serde, "documents", folder, str(options.mib)], check=True)
        results = {}
        for _ in range(options.rounds):
            for document in DOCUMENTS:
                file = Path(folder) / f"{document}.json"
                for name, (program, operations) in programs.items():
                    for operation in operations:
                        results.setdefault((document, name, operation), []).append(
                            run(program, operation, file, options.seconds)
                        )
        sizes = {document: (Path(folder) / f"{document}.json").stat().st_size for document in DOCUMENTS}

    def rate(*key):
        return f"{statistics.median(r for r, _ in results[key]):.0f}" if key in results else "–"

    def memory(*key):
        peak = statistics.median(p for _, p in results[key]) if key in results else 0
        return f"{peak * 1024 / sizes[key[0]]:.1f}×" if peak else "–"

    print("| Document | Program | Parse | Validate | Write | Peak memory, parsing | Peak memory, validating |")
    print("|---|---|---:|---:|---:|---:|---:|")
    for document, title in DOCUMENTS.items():
        for name in programs:
            rates = " | ".join(rate(document, name, operation) for operation in ("parse", "validate", "write"))
            peaks = f"{memory(document, name, 'parse')} | {memory(document, name, 'validate')}"
            print(f"| {title} | {name} | {rates} | {peaks} |")
    print()
    print(
        f"Rates are in MiB/s on documents of {options.mib} MiB, and memory is a multiple of the document's size, "
        "which includes the document itself."
    )


if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    main()
