"""The nightly parser benchmarks' summary (`.github/workflows/benchmarks.yml`).

Reads the JSON `ns-next-analyzer bench-parse --json` wrote -- the build,
the runs a set and a record a set with its files, bytes, passes a run and
the median, minimum and maximum of a pass in seconds and the bytes per
second at the median, the figures null for a set with no input -- and
writes Markdown to standard output: a table of the sets, a pass's median
in milliseconds with its range, and the throughput.

A shared runner's nights differ by ten to twenty percent, so the table
shows a large regression, never a small change; the development
machine's figures are `docs/design/frontend.md`'s, "Benchmarks".

Usage: parse_benchmark_summary.py <bench-parse.json> <commit>
"""

import json
import sys


def milliseconds(seconds):
    return "—" if seconds is None else f"{seconds * 1000:,.3f}"


def mebibytes_per_second(rate):
    return "—" if rate is None else f"{rate / (1 << 20):,.1f}"


def main(arguments):
    if len(arguments) != 2:
        sys.exit(__doc__)
    with open(arguments[0], encoding="utf-8") as file:
        document = json.load(file)
    commit = arguments[1]
    lines = [
        f"## Parser benchmarks: `ns-next-analyzer bench-parse` (`{commit}`)",
        "",
        "| Set | Files | Bytes | Median (ms) | Min (ms) | Max (ms) | MiB/s |",
        "|---|---:|---:|---:|---:|---:|---:|",
    ]
    for record in document["sets"]:
        lines.append(
            f"| {record['name']} | {record['files']:,} | {record['bytes']:,} "
            f"| {milliseconds(record['median_seconds'])} "
            f"| {milliseconds(record['minimum_seconds'])} "
            f"| {milliseconds(record['maximum_seconds'])} "
            f"| {mebibytes_per_second(record['bytes_per_second'])} |"
        )
    lines += [
        "",
        f"A pass is the set's operation over every text of it; {document['runs']} runs "
        "a set after a warm-up, each run as many passes as last a second, the "
        f"median, minimum and maximum a pass's. A {document['build']} build. "
        "A shared runner's nights differ by ten to twenty percent: a large "
        "regression shows, a small change does not.",
        "",
    ]
    print("\n".join(lines))


if __name__ == "__main__":
    main(sys.argv[1:])
