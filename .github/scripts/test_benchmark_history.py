"""The tests of `benchmark_history.py`, run by `cargo nextest run` through
`xtask/src/benchmark_history.rs` and so by the commit gate, and by hand as

  python -E -S -B .github/scripts/test_benchmark_history.py

Nothing is downloaded: the site and GitHub's answers are stood in for.
"""

import contextlib
import io
import json
import pathlib
import re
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

    def add(self, run, files, created=None, expired=False, branch="master", home=1):
        number = 100 + len(self.listed)
        self.listed.append(
            {
                "id": number,
                "name": f"are-we-fast-yet-{commit_of(run)}",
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

        with contextlib.redirect_stderr(io.StringIO()):
            return history.gathered(REPOSITORY, own, fetch, self.github.ask)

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

    def test_a_404_is_filled_from_the_artifacts_and_refused_without_any(self):
        self.refused(None, "404 and no artifact")
        self.github.add(1, {"scores.csv": scores_of()})
        self.assertEqual(sorted(self.gathered(None)), [1])

    def test_a_history_without_a_run_is_refused(self):
        self.refused(b'{"format":1,"runs":[]}', "no source holds a run")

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
        self.github.listed.append({**self.github.listed[-1], "id": 9, "workflow_run": None})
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

    def test_a_broken_artifact_is_refused_and_named(self):
        number = self.github.add(1, {"scores.csv": scores_of("fast")})
        self.refused(history_of(record(1)), f"artifact {number} .*malformed scores")
        self.github.archives = dict.fromkeys(self.github.archives, b"no archive")
        self.refused(history_of(record(1)), f"artifact {number} is no archive")

    def test_a_smaller_union_is_refused(self):
        with self.assertRaisesRegex(history.Refusal, r"lacks runs the site has: \[2\]"):
            history.check_nothing_lost({1: record(1), 2: record(2)}, {1: record(1), 3: record(3)})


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
        for text in ("[]", "{}", '{"sets":[{}]}', '{"sets":[{"name":"lex","bytes":1,"bytes_per_second":-1}]}'):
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
                self.assertEqual(asked.call_count, history.ATTEMPTS)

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


if __name__ == "__main__":
    unittest.main()
