"""The tests of `benchmark_history.py`, run by `cargo nextest run` through
`xtask/src/benchmark_history.rs` and so by the commit gate, and by hand as

  python -E -S -B .github/scripts/test_benchmark_history.py

Nothing is downloaded: the site and GitHub's answers are stood in for. The
page's arithmetic runs under Node where there is one, which GitHub's runners
have.
"""

import contextlib
import http.client
import io
import json
import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import unittest
import urllib.error
import zipfile
from unittest import mock

import benchmark_history as history

REPOSITORY = "Someone/ns-next"
SITE = "https://someone.github.io/ns-next/benchmarks/history.json"
HOSTILE = "</script><script>alert(1)</script><!-- \u2028 {{HISTORY}} &amp; \\"


def commit_of(run):
    return f"{run:040x}"


def date_of(run):
    return f"2026-12-{run:02}T03:30:00Z"


def record(run, score=1.5):
    return {
        "run": run,
        "commit": commit_of(run),
        "date": date_of(run),
        "programs": {"Bounce": {"java": 10.0, "ns-next": score}},
        "sets": {},
    }


def history_of(*records):
    return history.written_history({run["run"]: run for run in records}).encode()


def scores_of(score="1.5"):
    return f"side,program,runs_per_second\njava,Bounce,10.0\nns-next,Bounce,{score}\n".encode()


class GitHub:
    """The artifacts GitHub lists and hands out."""

    def __init__(self):
        self.listed = []
        self.archives = {}

    def add(
        self,
        run,
        files,
        created=None,
        expired=False,
        branch="master",
        home=1,
        name="are-we-fast-yet-",
    ):
        number = 100 + len(self.listed)
        self.listed.append(
            {
                "id": number,
                "name": f"{name}{commit_of(run)}",
                "expired": expired,
                "created_at": created or date_of(run),
                "workflow_run": {
                    "id": run,
                    "head_branch": branch,
                    "head_sha": commit_of(run),
                    "head_repository_id": home,
                    "repository_id": 1,
                },
            }
        )
        packed = io.BytesIO()
        with zipfile.ZipFile(packed, "w") as archive:
            for name, data in files.items():
                archive.writestr(name, data)
        self.archives[f"repos/{REPOSITORY}/actions/artifacts/{number}/zip"] = packed.getvalue()
        return number

    def ask(self, *arguments):
        if "--paginate" in arguments:
            return "\n".join(json.dumps(artifact) for artifact in self.listed).encode()
        return self.archives[arguments[-1]]


class Gathering(unittest.TestCase):
    def setUp(self):
        self.github = GitHub()

    def gathered(self, site, own=None):
        def fetch(address):
            self.assertEqual(address, SITE)
            return site

        self.log = io.StringIO()
        with contextlib.redirect_stderr(self.log):
            return history.gathered(REPOSITORY, own, fetch, self.github.ask)

    def warnings(self):
        return [line for line in self.log.getvalue().splitlines() if line.startswith("::warning::")]

    def refused(self, site, reason):
        with self.assertRaisesRegex(history.Refusal, reason):
            self.gathered(site)

    def test_the_union_takes_every_source_and_each_run_once(self):
        self.github.add(3, {"scores.csv": scores_of()})
        self.github.add(4, {"scores.csv": scores_of(), "history.json": history_of(record(2), record(3))})
        union = self.gathered(history_of(record(1), record(3)), record(5))
        self.assertEqual(sorted(union), [1, 2, 3, 4, 5])
        written = json.loads(history.written_history(union))
        self.assertEqual([run["run"] for run in written["runs"]], [1, 2, 3, 4, 5])
        self.assertEqual(history.parse_history(history.written_history(union), "it"), union)

    def test_a_site_served_stale_is_healed_by_the_artifacts(self):
        self.github.add(2, {"scores.csv": scores_of()})
        self.assertEqual(sorted(self.gathered(history_of(record(1)))), [1, 2])

    def test_only_the_newest_whole_history_is_taken(self):
        self.github.add(4, {"scores.csv": scores_of(), "history.json": history_of(record(2))})
        self.github.add(3, {"scores.csv": scores_of(), "history.json": history_of(record(1))})
        self.assertEqual(sorted(self.gathered(None)), [2, 3, 4])

    def test_a_404_is_filled_from_the_artifacts(self):
        self.github.add(1, {"scores.csv": scores_of()})
        self.assertEqual(sorted(self.gathered(None)), [1])
        self.github.add(4, {"scores.csv": scores_of(), "history.json": history_of(record(3))})
        self.assertEqual(sorted(self.gathered(None)), [1, 3, 4])

    def test_a_404_without_an_artifact_is_no_history(self):
        self.assertEqual(self.gathered(None), {})
        self.assertIn("there is no artifact", self.warnings()[0])

    def test_a_404_is_refused_where_the_artifacts_hold_no_run(self):
        self.github.add(1, {})
        self.refused(None, "neither .* nor an artifact holds a run")

    def test_a_history_without_a_run_is_refused(self):
        self.refused(b'{"format":1,"runs":[]}', "neither .* nor an artifact holds a run")

    def test_the_sites_record_of_a_run_wins_over_the_kept_one(self):
        self.github.add(4, {"scores.csv": scores_of(), "history.json": history_of(record(1, 9.0))})
        union = self.gathered(history_of(record(1, 2.0)))
        self.assertEqual(union[1]["programs"]["Bounce"]["ns-next"], 2.0)

    def test_a_second_run_of_a_commit_is_a_point_of_its_own(self):
        first, second = record(1), record(2)
        second["commit"] = first["commit"]
        self.assertEqual(sorted(self.gathered(history_of(first, second))), [1, 2])

    def test_a_run_attempted_again_counts_by_its_newest_artifact(self):
        self.github.add(1, {"scores.csv": scores_of("3.0")}, created="2026-12-02T00:00:00Z")
        self.github.add(1, {"scores.csv": scores_of("2.0")})
        union = self.gathered(history_of(record(1)))
        self.assertEqual(union[1]["programs"]["Bounce"]["ns-next"], 3.0)

    def test_an_attempt_that_timed_nothing_takes_no_scores_away(self):
        self.github.add(1, {"scores.csv": scores_of("2.0")})
        self.github.add(1, {"scores.csv": scores_of("")[:29]}, created="2026-12-02T00:00:00Z")
        self.assertEqual(sorted(self.gathered(None)), [1])

    def test_expired_foreign_and_branch_artifacts_are_left_out(self):
        self.github.add(1, {"scores.csv": scores_of()}, expired=True)
        self.github.add(2, {"scores.csv": scores_of()}, branch="feature/faster")
        self.github.add(3, {"scores.csv": scores_of()}, home=2)
        self.github.add(4, {"scores.csv": scores_of()})
        self.github.add(5, {"scores.csv": scores_of()}, name="archive-")
        self.github.listed.append({**self.github.listed[3], "id": 9, "workflow_run": None})
        self.assertEqual(sorted(self.gathered(None)), [4])

    def test_a_broken_file_is_refused(self):
        broken = [
            b"",
            b"<!DOCTYPE html>",
            history_of(record(1))[:-20],
            b"\xff\xfe",
            b"[" * 200_000,
            b'{"format":2,"runs":[]}',
            b'{"format":1}',
            b'{"format":1,"runs":[{}]}',
            b'{"format":1,"runs":[null]}',
        ]
        self.github.add(2, {"scores.csv": scores_of()})
        for data in broken:
            with self.subTest(data=data[:40]):
                self.refused(data, "github.io")

    def test_a_malformed_run_is_refused(self):
        changes = [
            {"run": "1"},
            {"run": True},
            {"commit": "../../evil"},
            {"commit": None},
            {"date": "yesterday"},
            {"date": "2026-13-41T03:30:00Z"},
            {"programs": []},
            {"programs": {"Bounce": {}}},
            {"programs": {"Bounce": {"ns-next": 0}}},
            {"programs": {"Bounce": {"ns-next": "1"}}},
            {"programs": {"Bounce": {"ruby": 1.0}}},
            {"programs": {}},
            {"sets": {"lex": {"bytes": 1}}},
            {"more": 1},
        ]
        for change in changes:
            with self.subTest(change=change):
                document = {"format": 1, "runs": [{**record(1), **change}]}
                self.refused(json.dumps(document).encode(), "holds a run with")

    def test_a_number_json_does_not_have_and_a_run_twice_are_refused(self):
        infinite = history_of(record(1)).replace(b"1.5", b"Infinity")
        self.refused(infinite, "no JSON")
        huge = history_of(record(1)).replace(b"1.5", b"1e999")
        self.refused(huge, "malformed score")
        twice = json.dumps({"format": 1, "runs": [record(1), record(1)]}).encode()
        self.refused(twice, "twice")

    def test_a_broken_artifact_is_left_out_and_named(self):
        site = history_of(record(1))
        self.github.add(2, {"scores.csv": scores_of()})
        number = self.github.add(3, {"scores.csv": scores_of("fast")})
        self.assertEqual(sorted(self.gathered(site)), [1, 2])
        self.assertEqual(len(self.warnings()), 1)
        self.assertIn(f"artifact {number} ", self.warnings()[0])

        address = f"repos/{REPOSITORY}/actions/artifacts/{number}/zip"
        self.github.archives[address] = b"no archive"
        self.assertEqual(sorted(self.gathered(site)), [1, 2])
        self.assertIn(f"artifact {number} is no sound archive", self.warnings()[0])

    def test_a_damaged_archive_is_left_out_whatever_it_raises(self):
        site = history_of(record(1))
        number = self.github.add(2, {})
        packed = io.BytesIO()
        with zipfile.ZipFile(packed, "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("scores.csv", scores_of())
        damaged = bytearray(packed.getvalue())
        # The first byte of the data, behind the header and the name.
        damaged[30 + len("scores.csv")] = 0
        address = f"repos/{REPOSITORY}/actions/artifacts/{number}/zip"
        self.github.archives[address] = bytes(damaged)
        self.assertEqual(sorted(self.gathered(site)), [1])
        self.assertIn("while decompressing", self.warnings()[0])

        self.github.archives[address] = packed.getvalue()
        for error in (EOFError(), RuntimeError("encrypted"), ValueError("negative seek")):
            with (
                self.subTest(error=error),
                mock.patch.object(zipfile.ZipFile, "read", side_effect=error),
            ):
                self.assertEqual(sorted(self.gathered(site)), [1])
                self.assertIn(type(error).__name__, self.warnings()[0])

    def test_an_artifact_that_cannot_be_downloaded_is_left_out(self):
        self.github.add(2, {"scores.csv": scores_of()})
        self.github.add(3, {"scores.csv": scores_of()})
        ask = self.github.ask

        def failing(*arguments):
            if arguments[-1].endswith("/101/zip"):
                raise history.Refusal("HTTP 502")
            return ask(*arguments)

        self.github.ask = failing
        self.assertEqual(sorted(self.gathered(history_of(record(1)))), [1, 2])
        self.assertIn("HTTP 502", self.warnings()[0])

    def test_a_broken_artifact_after_a_404_is_refused(self):
        self.github.add(1, {"scores.csv": scores_of()})
        self.github.add(2, {"scores.csv": scores_of("fast")})
        self.refused(None, "malformed scores")

    def test_the_newest_whole_history_is_left_out_where_it_is_broken(self):
        self.github.add(2, {"scores.csv": scores_of(), "history.json": b"{"})
        self.assertEqual(sorted(self.gathered(history_of(record(1)))), [1, 2])
        self.assertEqual(len(self.warnings()), 1)
        self.refused(None, "no JSON")

    def test_an_older_whole_history_is_not_read(self):
        self.github.add(2, {"scores.csv": scores_of(), "history.json": b"{"})
        self.github.add(3, {"scores.csv": scores_of(), "history.json": history_of(record(1))})
        self.assertEqual(sorted(self.gathered(None)), [1, 2, 3])
        self.assertEqual(self.warnings(), [])

    def test_a_text_from_an_artifact_is_no_command_of_the_log(self):
        self.github.add(2, {"scores.csv": scores_of("fast")}, name="are-we-fast-yet-\r\n::error::%0A")
        self.gathered(history_of(record(1)))
        [line] = self.warnings()
        self.assertIn("are-we-fast-yet-%0D%0A::error::%250A", line)
        self.assertNotRegex(self.log.getvalue(), r"(?m)^::error::")
        self.assertEqual(
            history.log_command("error", "one%\r\n::warning::two"),
            "::error::one%25%0D%0A::warning::two",
        )


class Measuring(unittest.TestCase):
    def measured(self, scores, figures=None):
        return history.measured(1, commit_of(1), date_of(1), scores, figures, "it")

    def test_a_missing_score_is_left_out_and_never_a_zero(self):
        scores = b"side,program,runs_per_second\njava,CD,2.0\nns-next,CD,\njava,Json,\n"
        self.assertEqual(self.measured(scores)["programs"], {"CD": {"java": 2.0}})
        with self.assertRaises(history.Refusal):
            self.measured(b"side,program,runs_per_second\njava,CD,0.0\n")

    def test_a_run_that_timed_nothing_is_none(self):
        self.assertIsNone(self.measured(None))
        self.assertIsNone(self.measured(b"side,program,runs_per_second\n"))

    def test_the_sets_are_kept_and_one_without_input_is_not(self):
        figures = {
            "sets": [
                {"name": "lex", "bytes": 10, "bytes_per_second": 20.4},
                {"name": "parse-next", "bytes": 0, "bytes_per_second": None},
            ]
        }
        run = self.measured(None, json.dumps(figures).encode())
        self.assertEqual(run["sets"], {"lex": {"bytes": 10, "bytes_per_second": 20}})

    def test_malformed_figures_are_refused(self):
        unnamed = '{"sets":[{"name":7,"bytes":1,"bytes_per_second":1}]}'
        for text in (unnamed, "[]", "{}", '{"sets":[{}]}', '{"sets":[{"name":"lex","bytes":1,"bytes_per_second":-1}]}'):
            with self.subTest(text=text), self.assertRaises(history.Refusal):
                self.measured(None, text.encode())


class Reading(unittest.TestCase):
    def setUp(self):
        patch = mock.patch.object(history, "SECONDS_BETWEEN_ATTEMPTS", 0)
        patch.start()
        self.addCleanup(patch.stop)

    def test_only_a_404_is_no_file(self):
        def answering(code):
            return mock.patch(
                "urllib.request.urlopen",
                side_effect=lambda *_, **__: (_ for _ in ()).throw(
                    urllib.error.HTTPError(SITE, code, "no", {}, None)
                ),
            )

        with answering(404):
            self.assertIsNone(history.download(SITE))
        for code in (403, 410, 500, 503):
            with self.subTest(code=code), answering(code) as asked:
                with self.assertRaisesRegex(history.Refusal, "cannot be read"):
                    history.download(SITE)
                self.assertEqual(asked.call_count, 3)

    def test_a_download_cut_short_is_tried_again(self):
        response = mock.MagicMock()
        response.__enter__.return_value.read.side_effect = [http.client.IncompleteRead(b"{"), b"{}"]
        with mock.patch("urllib.request.urlopen", return_value=response):
            self.assertEqual(history.download(SITE), b"{}")

    def test_a_failure_of_gh_is_refused_with_what_it_said(self):
        failure = subprocess.CalledProcessError(1, "gh", stderr=b"HTTP 502")
        with mock.patch("subprocess.run", side_effect=failure):
            with self.assertRaisesRegex(history.Refusal, "HTTP 502"):
                history.ask_github("repos")


class Calling(unittest.TestCase):
    """The command line, as the workflows call it."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = pathlib.Path(directory.name)
        self.output = self.directory / "history.json"
        (self.directory / "scores.csv").write_bytes(scores_of())

    def gather(self, site, branch="master"):
        arguments = ["gather", "--repository", REPOSITORY, "--output", str(self.output)]
        arguments += ["--run", "7", "--commit", commit_of(7), "--branch", branch]
        arguments += ["--scores", str(self.directory / "scores.csv")]
        arguments += ["--figures", str(self.directory / "bench-parse.json")]
        real = history.gathered
        with (
            mock.patch.object(
                history,
                "gathered",
                lambda repository, own: real(repository, own, lambda _: site, GitHub().ask),
            ),
            contextlib.redirect_stderr(io.StringIO()),
        ):
            history.main(arguments)

    def runs(self):
        return sorted(history.parse_history(self.output.read_bytes(), "it"))

    def test_the_calling_run_is_added_on_master_alone(self):
        self.gather(history_of(record(1)))
        self.assertEqual(self.runs(), [1, 7])
        self.gather(history_of(record(1)), "feature/faster")
        self.assertEqual(self.runs(), [1])

    def test_a_refusal_fails_and_writes_nothing(self):
        with self.assertRaisesRegex(SystemExit, "^::error::"):
            self.gather(b"broken")
        self.assertFalse(self.output.exists())

    def test_no_history_writes_nothing_and_succeeds(self):
        self.gather(None, "feature/faster")
        self.assertFalse(self.output.exists())


class Page(unittest.TestCase):
    TEMPLATE = "<script>{{HISTORY}}</script>"

    def test_hostile_text_cannot_leave_its_element(self):
        run = record(1)
        run["programs"][HOSTILE] = {"ns-next": 1.0}
        text = history_of(run).decode()
        page = history.written_page(self.TEMPLATE, text)
        inside = page.removeprefix("<script>").removesuffix("</script>")
        self.assertNotIn("<", inside)
        self.assertEqual(json.loads(inside), json.loads(text))

    def test_a_template_without_its_one_marker_is_refused(self):
        for template in ("", self.TEMPLATE * 2, self.TEMPLATE + "{{OTHER}}"):
            with self.subTest(template=template), self.assertRaises(history.Refusal):
                history.written_page(template, "{}")

    def test_the_page_loads_one_pinned_and_checked_file(self):
        template = history.TEMPLATE.read_text(encoding="utf-8")
        page = history.written_page(template, history_of(record(1)).decode())
        found = re.search(r'<script type="importmap">(.*?)</script>', page, re.DOTALL)
        modules = json.loads(found.group(1))
        address = modules["imports"]["echarts"]
        self.assertEqual(list(modules["imports"]), ["echarts"])
        self.assertEqual(list(modules["integrity"]), [address])
        self.assertRegex(modules["integrity"][address], r"^sha384-[A-Za-z0-9+/]{64}$")
        self.assertRegex(address, r"^https://cdn\.jsdelivr\.net/npm/echarts@\d+\.\d+\.\d+/")
        self.assertNotRegex(page, r"<script[^>]*\ssrc|<link[^>]*stylesheet|@import|innerHTML|float:")


NODE = shutil.which("node")


@unittest.skipIf(NODE is None and "CI" not in os.environ, "no Node on PATH")
class Arithmetic(unittest.TestCase):
    """The page's script up to where it writes, run on a history of its own."""

    def answers(self, runs, expression):
        template = history.TEMPLATE.read_text(encoding="utf-8")
        script = template.split('<script type="module">')[1].split("// What is written.")[0]
        script = script.replace('import * as echarts from "echarts";', "")
        scores = json.dumps(json.dumps({"runs": runs}))
        source = (
            f"const document = {{ getElementById: () => ({{ textContent: {scores} }}) }};\n"
            f"{script}\n"
            "function inBothViews(answer) {\n"
            "  return Object.values(measures).map((view) => {\n"
            "    measure = view;\n"
            "    return answer();\n"
            "  });\n"
            "}\n"
            f"console.log(JSON.stringify(inBothViews(() => {expression})));\n"
        )
        done = subprocess.run(
            [NODE, "--input-type=module"], input=source.encode(), capture_output=True, check=False
        )
        self.assertEqual(done.returncode, 0, done.stderr.decode())
        return json.loads(done.stdout)

    def run_of(self, run, sets=None, **scores):
        programs = {name: {"java": 10.0, "ns-next": score} for name, score in scores.items()}
        return {**record(run), "programs": programs, "sets": sets or {}}

    def test_the_change_counts_a_program_the_first_run_lacks(self):
        runs = [self.run_of(1, Bounce=5.0), self.run_of(2, Bounce=5.0, New=1.0)]
        runs.append(self.run_of(3, Bounce=5.0, New=4.0))
        self.assertEqual(self.answers(runs, "changeRatio(overallCurve)"), [2, 2])

    def test_the_change_leaves_out_a_program_one_of_the_two_runs_lacks(self):
        runs = [self.run_of(1, Bounce=2.0, Gone=9.0), self.run_of(2, Bounce=4.0, New=1.0)]
        self.assertEqual(self.answers(runs, "changeRatio(overallCurve)"), [2, 2])
        changes = "programCurves.map((curve) => changeRatio(curve))"
        self.assertEqual(self.answers(runs, changes), [[2, None, None]] * 2)

    def test_the_overall_curve_is_the_geometric_mean_of_each_view(self):
        runs = [self.run_of(1, Bounce=1.0, List=4.0), self.run_of(2, Bounce=4.0, List=16.0)]
        [java, first] = self.answers(runs, "runs.map((run) => overallCurve.valueIn(run, measure.changing))")
        for actual, expected in zip(java + first, [0.2, 0.8, 1, 4], strict=True):
            self.assertAlmostEqual(actual, expected)

    def with_python(self, run, **scores):
        """A run of (ns-next's, CPython's) scores, Java's 10."""
        record = self.run_of(run, **{name: pair[0] for name, pair in scores.items()})
        for name, (_, python) in scores.items():
            if python is not None:
                record["programs"][name]["python"] = python
        return record

    def test_the_comparison_draws_ns_next_against_java_and_against_python(self):
        runs = [self.with_python(1, Bounce=(8.0, 2.0), List=(2.0, 1.0), New=(9.0, None))]
        runs.append(self.with_python(2, Bounce=(20.0, 2.0), List=(5.0, 0.5)))
        lines = "[...programCurves, overallCurve].map((curve) => linesOf(curve).map((line) => line.values))"
        bounce, listed, new, mean = self.answers(runs, lines)[0]
        self.assertEqual(bounce, [[0.8, 2], [4, 10]])
        self.assertEqual(listed, [[0.2, 0.5], [2, 10]])
        self.assertEqual(new, [[0.9, None]])
        for actual, expected in zip(mean[0] + mean[1], [0.144 ** (1 / 3), 1, 8**0.5, 10], strict=True):
            self.assertAlmostEqual(actual, expected)

    def test_the_scores_are_each_sides_own(self):
        runs = [self.with_python(1, Bounce=(8.0, 2.0)), self.with_python(2, Bounce=(4.0, 6.0))]
        runs[1]["programs"]["Bounce"]["java"] = 20.0
        lines = "[...programCurves, overallCurve].map((curve) => linesOf(curve).map((line) => line.values))"
        bounce, mean = self.answers(runs, lines)[1]
        self.assertEqual(bounce, [[10, 20], [8, 4], [2, 6]])
        for actual, expected in zip(sum(mean, []), [1, 2, 1, 0.5, 1, 3], strict=True):
            self.assertAlmostEqual(actual, expected)

    def test_a_line_without_a_value_is_left_out(self):
        sets = {"lex": {"bytes": 1, "bytes_per_second": 1}}
        runs = [self.with_python(1, Bounce=(1.0, None), List=(1.0, 1.0), Lone=(1.0, 1.0))]
        runs.append({**self.with_python(2, Bounce=(1.0, None)), "sets": sets})
        runs[0]["programs"]["Lone"] = {"python": 1.0}
        names = "curves.map((curve) => linesOf(curve).map((line) => line.name))"
        comparison, score = self.answers(runs, names)
        both = ["against Java", "against CPython"]
        self.assertEqual(comparison, [both, both[:1], both, both[:1], ["ns-next"]])
        three = ["Java", "ns-next", "CPython"]
        self.assertEqual(score, [three, three[:2], three, three[2:], ["ns-next"]])

    def test_a_run_only_one_line_has_a_value_for_is_present(self):
        runs = [self.with_python(1, Bounce=(1.0, 1.0)), self.run_of(2), self.with_python(3, Bounce=(1.0, 1.0))]
        del runs[2]["programs"]["Bounce"]["java"]
        present = "presentIn(linesOf(programCurves[0]))"
        self.assertEqual(self.answers(runs, present), [[0, 2]] * 2)

    def test_the_change_is_ns_nexts_own(self):
        runs = [self.with_python(1, Bounce=(2.0, 1.0)), self.with_python(2, Bounce=(4.0, 9.0))]
        changes = "[overallCurve, ...programCurves].map((curve) => changeRatio(curve))"
        self.assertEqual(self.answers(runs, changes), [[2, 2]] * 2)

    def test_both_axes_have_the_same_number_of_steps(self):
        lists = [[1, 9], [100, 101], [0.001, 0.0013], [7], [None], [3, 4000], [0.5, 0.52, 0.9]]
        scales = f"{json.dumps(lists)}.flatMap((left, _index, all) => all.map((right) => "
        scales += "[left, right, scalesOf([{ values: left }, { values: right }])]))"
        for left, right, pair in self.answers([self.run_of(1, Bounce=1.0)], scales)[0]:
            with self.subTest(left=left, right=right):
                self.assertEqual(*(scale["last"] - scale["first"] for scale in pair))
                for values, scale in zip((left, right), pair, strict=True):
                    self.assertGreaterEqual(scale["first"], 0)
                    for value in filter(None, values):
                        self.assertLessEqual(scale["first"] * scale["step"], value)
                        self.assertGreaterEqual(scale["last"] * scale["step"], value)

    def test_the_axes_are_those_of_the_view(self):
        runs = [self.with_python(1, Bounce=(3.0, 0.02)), self.with_python(2, Bounce=(6.0, 0.01))]
        runs[1]["sets"] = {"lex": {"bytes": 1, "bytes_per_second": 1 << 20}}
        types = "curves.map((curve) => axesOf({ ...curve, lines: linesOf(curve) }).map((axis) => axis.type))"
        comparison, score = self.answers(runs, types)
        self.assertEqual(comparison, [["value", "value"], ["value", "value"], ["value"]])
        self.assertEqual(score, [["value"], ["log"], ["value"]])

    def test_an_axis_whose_line_is_hidden_has_no_range(self):
        runs = [self.with_python(1, Bounce=(5.0, 1.0))]
        axis = "axesOf({ ...programCurves[0], lines: linesOf(programCurves[0]) })[0]"
        # ECharts' extent of no value at all.
        ranges = f"[[0.5, 0.5], [Infinity, -Infinity]].map(([min, max]) => [{axis}.min({{ min, max }}), "
        ranges += f"{axis}.max({{ min, max }})].map(Number.isFinite))"
        runs[0]["programs"]["Bounce"]["java"] = 10.0
        script = f"measure === measures.comparison ? {ranges} : null"
        self.assertEqual(self.answers(runs, script)[0], [[True, True], [False, False]])

    def test_a_missing_value_is_none(self):
        figures = {"lex": {"bytes": 1, "bytes_per_second": 1 << 21}}
        runs = [self.run_of(1, Bounce=1.0), self.run_of(2, {**figures, "constructor": figures["lex"]})]
        values = "setCurves.map((curve) => runs.map((run) => String(curve.valueIn(run))))"
        self.assertEqual(self.answers(runs, values)[0], [["null", "2"], ["null", "2"]])
        self.assertEqual(self.answers(runs, "changeRatio(overallCurve)"), [None, None])
        self.assertEqual(self.answers(runs[:1], "changeRatio(overallCurve)"), [None, None])


if __name__ == "__main__":
    unittest.main()
