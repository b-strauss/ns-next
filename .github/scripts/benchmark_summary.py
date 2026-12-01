"""The nightly Are We Fast Yet run's summary (`.github/workflows/benchmarks.yml`).

Reads the scores the run wrote -- `side,program,runs_per_second`, a side
`java`, `python` or `ns-next`, an empty score for a program that answered
none -- and writes Markdown to standard output: how ns-next stands against
Java and against CPython, overall as the geometric mean of the programs'
ratios and program by program, each ratio said as how many times faster or
slower ns-next is; the runs per second themselves folded away beneath.

Usage: benchmark_summary.py <scores.csv> <commit>
"""

import csv
import math
import sys

PROGRAMS_IN_ORDER = (
    "Bounce", "CD", "DeltaBlue", "DeltaBlueTon80", "Havlak", "Json", "List",
    "Mandelbrot", "NBody", "Permute", "Queens", "Richards", "RichardsTon80",
    "Sieve", "Storage", "Towers",
)

# Within this band a ratio reads as a draw, since a shared runner's nights
# differ by ten to twenty percent.
DRAW_BAND = 0.10


def read_scores(path):
    scores = {}
    with open(path, newline="", encoding="utf-8") as file:
        for row in csv.DictReader(file):
            value = row["runs_per_second"].strip()
            scores[(row["side"], row["program"])] = float(value) if value else None
    return scores


def ratio_of(scores, program, other_side):
    ns_next = scores.get(("ns-next", program))
    other = scores.get((other_side, program))
    if not ns_next or not other:
        return None
    return ns_next / other


def said(ratio):
    """A ratio as a reader takes it in: a mark, then how many times faster or slower."""
    if ratio is None:
        return "—"
    if abs(ratio - 1) <= DRAW_BAND:
        return f"⚪ about equal ({ratio:.2f}×)"
    if ratio > 1:
        return f"🟢 {ratio:.2f}× faster"
    return f"🔴 {1 / ratio:.2f}× slower"


def geometric_mean(ratios):
    present = [ratio for ratio in ratios if ratio]
    if not present:
        return None
    return math.exp(sum(math.log(ratio) for ratio in present) / len(present))


def score_text(value):
    return "—" if value is None else f"{value:,.3f}"


def main(arguments):
    if len(arguments) != 2:
        sys.exit(__doc__)
    scores = read_scores(arguments[0])
    commit = arguments[1]
    against_java = {program: ratio_of(scores, program, "java") for program in PROGRAMS_IN_ORDER}
    against_python = {program: ratio_of(scores, program, "python") for program in PROGRAMS_IN_ORDER}

    lines = [
        f"## Are We Fast Yet: ns-next against Java and CPython (`{commit}`)",
        "",
        "| | against Java | against CPython |",
        "|---|---|---|",
        f"| **All programs** (geometric mean) | **{said(geometric_mean(against_java.values()))}** "
        f"| **{said(geometric_mean(against_python.values()))}** |",
    ]
    for program in PROGRAMS_IN_ORDER:
        lines.append(f"| {program} | {said(against_java[program])} | {said(against_python[program])} |")
    lines += [
        "",
        "ns-next's runs per second over the other side's; within "
        f"{DRAW_BAND:.0%} a draw, as a shared runner's nights differ by that much. "
        "Amazon Corretto 27, CPython 3.15, ns-next's release build; "
        "`--warm-up 2000 --measure 3000`, one process a program.",
        "",
        "<details><summary>Runs per second</summary>",
        "",
        "| Program | Java | CPython | ns-next |",
        "|---|---:|---:|---:|",
    ]
    for program in PROGRAMS_IN_ORDER:
        lines.append(
            f"| {program} | {score_text(scores.get(('java', program)))} "
            f"| {score_text(scores.get(('python', program)))} "
            f"| {score_text(scores.get(('ns-next', program)))} |"
        )
    lines += ["", "</details>", ""]
    print("\n".join(lines))


if __name__ == "__main__":
    main(sys.argv[1:])
