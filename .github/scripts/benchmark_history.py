"""The nightly benchmarks' history and the page that draws it.

The scores are kept on the website alone, `benchmarks/history.json` beside
the specification's book, and every benchmark run puts the whole history
into its artifact too (`docs/design/execution.md`, "The history on the
website"). `gather` makes the history afresh each time, as a union by run
and never by appending: the site's file, the whole history in the newest
artifact that holds one, and the scores of every artifact
`are-we-fast-yet-<commit>` that has not expired and came from a run on
`master`. A file GitHub's cache serves late is healed by that. When the
site's file cannot be read or is malformed, `gather` ends with exit status
1 and writes nothing, so that the caller publishes nothing. An artifact
that cannot be read or is malformed is left out with a warning.

The site answering 404 is the first publication, or a lost site, and the
artifacts are then the only source: each has to be sound, and one has to
hold a run. Where there is no artifact either, there is no history:
`gather` warns, writes nothing and ends with exit status 0.

`page` writes the page: one HTML file, `benchmark_history.html` with the
history put into it.

Usage:
  benchmark_history.py gather --repository <owner/name> --output <history.json>
      [--run <id> --commit <sha> --branch <name>
       --scores <scores.csv> --figures <bench-parse.json>]
  benchmark_history.py page --history <history.json> --output <index.html>

`gather` reads the artifacts through `gh`, which needs `GH_TOKEN` with
`actions: read`. The options from `--run` on add the run that calls it,
whose artifact is not uploaded yet, unless its branch is not `master`.
"""

import argparse
import csv
import datetime
import http.client
import io
import json
import math
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request
import zipfile

FORMAT = 1
BRANCH = "master"
SIDES = ("java", "python", "ns-next")
ARTIFACT_PREFIX = "are-we-fast-yet-"
SCORES_FILE = "scores.csv"
FIGURES_FILE = "bench-parse.json"
HISTORY_FILE = "history.json"

COMMIT = re.compile(r"[0-9a-f]{40}")
DATE = re.compile(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z")
DATE_FORMAT = "%Y-%m-%dT%H:%M:%SZ"

# A download fails now and then; a refusal costs a publication.
ATTEMPTS = 3
SECONDS_BETWEEN_ATTEMPTS = 5
SECONDS_FOR_A_DOWNLOAD = 120

TEMPLATE = pathlib.Path(__file__).with_name("benchmark_history.html")


class Refusal(Exception):
    """Why a source cannot be used, or nothing may be published."""


def log_command(command, message):
    """A line GitHub's log reads as a command, whatever the message quotes:
    a line break in it would let the next line be a command of its own."""
    escaped = str(message).replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    return f"::{command}::{escaped}"


# The history: `{"format": 1, "runs": [run, …]}`, the runs by date. A run
# is `{"run": id, "commit": sha, "date": date, "programs": {program: {side:
# runs per second}}, "sets": {set: {"bytes": n, "bytes_per_second": n}}}`; a
# program or a side without a score is left out, never a zero.


def positive(value):
    return (
        isinstance(value, (int, float))
        and not isinstance(value, bool)
        and math.isfinite(value)
        and value > 0
    )


def refuse_constant(constant):
    raise ValueError(f"{constant} is no number of JSON")


def parse_json(data, source):
    try:
        return json.loads(data, parse_constant=refuse_constant)
    except (ValueError, RecursionError) as error:
        raise Refusal(f"{source} is no JSON: {error}") from error


def check_run(run, source):
    """Holds a run read from a file to the history's form."""

    def require(condition, what):
        if not condition:
            raise Refusal(f"{source} holds a run with {what}")

    require(isinstance(run, dict), "no fields")
    require(set(run) == {"run", "commit", "date", "programs", "sets"}, "other fields")
    require(type(run["run"]) is int and run["run"] > 0, "a malformed id")
    require(isinstance(run["commit"], str) and COMMIT.fullmatch(run["commit"]), "a malformed commit")
    require(isinstance(run["date"], str) and DATE.fullmatch(run["date"]), "a malformed date")
    try:
        datetime.datetime.strptime(run["date"], DATE_FORMAT)
    except ValueError:
        require(False, "a date the calendar has not")
    require(isinstance(run["programs"], dict), "malformed programs")
    for scores in run["programs"].values():
        require(isinstance(scores, dict) and scores, "a program without scores")
        for side, score in scores.items():
            require(side in SIDES and positive(score), "a malformed score")
    require(isinstance(run["sets"], dict), "malformed sets")
    for figures in run["sets"].values():
        require(
            isinstance(figures, dict)
            and set(figures) == {"bytes", "bytes_per_second"}
            and all(positive(figure) for figure in figures.values()),
            "malformed figures of a set",
        )
    require(run["programs"] or run["sets"], "nothing timed")


def parse_history(data, source):
    """A history's runs by their id."""
    document = parse_json(data, source)
    if (
        not isinstance(document, dict)
        or document.get("format") != FORMAT
        or not isinstance(document.get("runs"), list)
    ):
        raise Refusal(f"{source} is no history of format {FORMAT}")
    runs = {}
    for run in document["runs"]:
        check_run(run, source)
        if run["run"] in runs:
            raise Refusal(f"{source} holds run {run['run']} twice")
        runs[run["run"]] = run
    return runs


def written_history(runs):
    in_order = sorted(runs.values(), key=lambda run: (run["date"], run["run"]))
    document = {"format": FORMAT, "runs": in_order}
    return json.dumps(document, separators=(",", ":"), allow_nan=False) + "\n"


def parse_scores(data, source):
    """The programs' scores of a `scores.csv`."""
    programs = {}
    try:
        for row in csv.DictReader(io.StringIO(data.decode("utf-8"), newline=""), strict=True):
            text = row["runs_per_second"].strip()
            if not text:
                continue
            score = float(text)
            if row["side"] not in SIDES or not row["program"] or not positive(score):
                raise ValueError(f"the row {row}")
            programs.setdefault(row["program"], {})[row["side"]] = score
    except (ValueError, KeyError, AttributeError, csv.Error) as error:
        raise Refusal(f"{source} holds malformed scores: {error}") from error
    return programs


def parse_figures(data, source):
    """The front end's sets of a `bench-parse.json`."""
    document = parse_json(data, source)
    sets = {}
    try:
        for record in document["sets"]:
            # A set with no input has no figures.
            if record["bytes_per_second"] is None:
                continue
            figures = {
                "bytes": record["bytes"],
                "bytes_per_second": round(record["bytes_per_second"]),
            }
            if not isinstance(record["name"], str) or not all(map(positive, figures.values())):
                raise ValueError(f"the set {record}")
            sets[record["name"]] = figures
    except (KeyError, TypeError, ValueError, OverflowError) as error:
        raise Refusal(f"{source} holds malformed figures: {error}") from error
    return sets


def measured(run, commit, date, scores, figures, source):
    """The run that left these files, `None` when it timed nothing."""
    record = {
        "run": run,
        "commit": commit,
        "date": date,
        "programs": {} if scores is None else parse_scores(scores, source),
        "sets": {} if figures is None else parse_figures(figures, source),
    }
    if not record["programs"] and not record["sets"]:
        return None
    check_run(record, source)
    return record


def attempted(action, what):
    """`action`'s answer, tried again after a failure it may not repeat."""
    for attempt in range(1, ATTEMPTS + 1):
        try:
            return action()
        except (OSError, http.client.HTTPException, subprocess.SubprocessError) as error:
            if attempt == ATTEMPTS:
                detail = getattr(error, "stderr", None)
                detail = detail.decode("utf-8", "replace").strip() if detail else error
                raise Refusal(f"{what} cannot be read: {detail}") from error
            time.sleep(SECONDS_BETWEEN_ATTEMPTS)


def download(address):
    """What `address` answers, `None` for a 404."""

    def fetch():
        try:
            with urllib.request.urlopen(address, timeout=SECONDS_FOR_A_DOWNLOAD) as response:
                return response.read()
        except urllib.error.HTTPError as error:
            if error.code == 404:
                return None
            raise

    return attempted(fetch, address)


def ask_github(*arguments):
    def ask():
        return subprocess.run(
            ["gh", "api", *arguments],
            check=True,
            capture_output=True,
            timeout=SECONDS_FOR_A_DOWNLOAD,
        ).stdout

    return attempted(ask, f"gh api {arguments[-1]}")


def site_address(repository):
    owner, _, name = repository.partition("/")
    return f"https://{owner.lower()}.github.io/{name}/benchmarks/{HISTORY_FILE}"


def benchmark_artifacts(repository, ask):
    """The benchmark runs' artifacts from `master`, the oldest first."""
    listed = ask(
        "--paginate",
        "--jq",
        ".artifacts[] | tojson",
        f"repos/{repository}/actions/artifacts?per_page=100",
    )
    artifacts = []
    for line in listed.decode("utf-8").splitlines():
        artifact = parse_json(line, "the list of artifacts")
        origin = artifact["workflow_run"]
        # A deleted run leaves none; a fork's branch may be called
        # `master` as well.
        if (
            artifact["name"].startswith(ARTIFACT_PREFIX)
            and not artifact["expired"]
            and origin
            and origin["head_branch"] == BRANCH
            and origin["head_repository_id"] == origin["repository_id"]
        ):
            artifacts.append(artifact)
    return sorted(artifacts, key=lambda artifact: (artifact["created_at"], artifact["id"]))


def files_of(artifact, repository, ask):
    data = ask(f"repos/{repository}/actions/artifacts/{artifact['id']}/zip")
    try:
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            return {
                name: archive.read(name)
                for name in (SCORES_FILE, FIGURES_FILE, HISTORY_FILE)
                if name in archive.namelist()
            }
    # A damaged archive raises whatever the byte it breaks on leads to: a
    # `zlib.error`, an `EOFError`, a `RuntimeError` and more.
    except Exception as error:
        raise Refusal(f"artifact {artifact['id']} is no sound archive: {error!r}") from error


def run_of(artifact, files, source):
    origin = artifact["workflow_run"]
    return measured(
        origin["id"],
        origin["head_sha"],
        artifact["created_at"],
        files.get(SCORES_FILE),
        files.get(FIGURES_FILE),
        source,
    )


def gathered(repository, own=None, fetch=download, ask=ask_github):
    """The union of every source, by run, empty where there is none at all;
    `own` is the calling run's record."""
    address = site_address(repository)
    published = fetch(address)
    on_site = {} if published is None else parse_history(published, address)

    def leave_out(refusal):
        if published is None:
            raise refusal
        print(log_command("warning", f"left out: {refusal}"), file=sys.stderr)

    from_artifacts = {}
    whole = None
    artifacts = benchmark_artifacts(repository, ask)
    for artifact in artifacts:
        source = f"artifact {artifact['id']} ({artifact['name']})"
        try:
            files = files_of(artifact, repository, ask)
            run = run_of(artifact, files, source)
        except Refusal as refusal:
            leave_out(refusal)
            continue
        # A run attempted again left an artifact an attempt; the newest
        # one that timed something counts.
        if run is not None:
            from_artifacts[run["run"]] = run
        if HISTORY_FILE in files:
            whole = (files[HISTORY_FILE], source)

    # The newest one alone: it holds what the older ones hold.
    kept = {}
    if whole is not None:
        try:
            kept = parse_history(*whole)
        except Refusal as refusal:
            leave_out(refusal)

    # The site's runs are all in it, whatever the other sources lack.
    union = {**kept, **on_site, **from_artifacts}
    if own is not None:
        union[own["run"]] = own
    if not union and published is None and not artifacts:
        reason = f"{address} answers 404 and there is no artifact: no history"
        print(log_command("warning", reason), file=sys.stderr)
        return {}
    if not union:
        raise Refusal(f"neither {address} nor an artifact holds a run")
    print(
        f"{len(union)} runs: {len(on_site)} on the site"
        f"{' (404)' if published is None else ''}, {len(kept)} in the newest whole "
        f"history, {len(from_artifacts)} artifacts' scores",
        file=sys.stderr,
    )
    return union


def written_page(template, history):
    """The template with the history in its script element of JSON, where no
    `<` is left that could end the element."""
    before, marker, after = template.partition("{{HISTORY}}")
    if not marker or "{{" in before + after:
        raise Refusal("the template does not hold the marker {{HISTORY}} once and no other")
    return before + history.strip().replace("<", "\\u003c") + after


def own_run(options):
    if options.run is None or options.branch != BRANCH:
        return None

    def optional(path):
        file = pathlib.Path(path) if path else None
        return file.read_bytes() if file and file.exists() else None

    now = datetime.datetime.now(datetime.timezone.utc).strftime(DATE_FORMAT)
    scores, figures = optional(options.scores), optional(options.figures)
    return measured(options.run, options.commit, now, scores, figures, "this run")


def write(path, text):
    pathlib.Path(path).write_text(text, encoding="utf-8", newline="\n")


def parse_options(arguments):
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    commands = parser.add_subparsers(dest="command", required=True)
    gather = commands.add_parser("gather")
    gather.add_argument("--repository", required=True)
    gather.add_argument("--output", required=True)
    gather.add_argument("--run", type=int)
    gather.add_argument("--commit")
    gather.add_argument("--branch")
    gather.add_argument("--scores")
    gather.add_argument("--figures")
    page = commands.add_parser("page")
    page.add_argument("--history", required=True)
    page.add_argument("--output", required=True)
    return parser.parse_args(arguments)


def main(arguments):
    options = parse_options(arguments)
    try:
        if options.command == "gather":
            runs = gathered(options.repository, own_run(options))
            if runs:
                write(options.output, written_history(runs))
        else:
            data = pathlib.Path(options.history).read_bytes()
            history = written_history(parse_history(data, options.history))
            write(options.output, written_page(TEMPLATE.read_text(encoding="utf-8"), history))
    except Refusal as refusal:
        sys.exit(log_command("error", refusal))


if __name__ == "__main__":
    main(sys.argv[1:])
