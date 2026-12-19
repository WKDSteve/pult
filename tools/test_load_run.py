"""Tests of tools/load-run.py: `python -m unittest discover tools`. Only the arguments, no audio device."""

import contextlib
import importlib.util
import io
import pathlib
import tempfile
import types
import unittest
from unittest import mock

spec = importlib.util.spec_from_file_location(
    "load_run", pathlib.Path(__file__).with_name("load-run.py")
)
load_run = importlib.util.module_from_spec(spec)
spec.loader.exec_module(load_run)


def refused(argv):
    """Whether parsing `argv` ends with status 2, as argparse does on a wrong argument."""
    with contextlib.redirect_stderr(io.StringIO()):
        try:
            load_run.parse(argv)
        except SystemExit as end:
            return end.code == 2
    return False


class Arguments(unittest.TestCase):
    def test_without_options_pult_keeps_its_own_latency(self):
        args = load_run.parse(["pult.exe", "a", "out"])
        self.assertIsNone(args.latency_ms)
        self.assertEqual(args.quiet, load_run.QUIET)
        command = load_run.run_command(args.pult, "out/a.csv", args.latency_ms)
        self.assertNotIn("--latency-ms", command)
        self.assertEqual(command[1:3], ["run", "--from"])

    def test_the_latency_reaches_pult_run(self):
        args = load_run.parse(["pult.exe", "l20", "out", "--latency-ms", "20", "--quiet", "60"])
        self.assertEqual(args.quiet, 60)
        command = load_run.run_command(args.pult, "out/l20.csv", args.latency_ms)
        self.assertEqual(command[-2:], ["--latency-ms", "20"])
        self.assertIn("Voicemeeter In 5", command)

    def test_wrong_arguments_are_refused(self):
        self.assertTrue(refused(["pult.exe", "a"]))
        self.assertTrue(refused(["pult.exe", "a", "out", "--latency-ms", "0"]))
        self.assertTrue(refused(["pult.exe", "a", "out", "--latency-ms", "fast"]))
        self.assertTrue(refused(["pult.exe", "a", "out", "--quiet", "-1"]))
        self.assertTrue(refused(["pult.exe", "a", "out", "--repeat", "0"]))

    def test_load_and_one_run_are_the_default(self):
        args = load_run.parse(["pult.exe", "a", "out"])
        self.assertFalse(args.no_load)
        self.assertEqual(args.repeat, 1)

    def test_the_runs_of_a_call_are_labelled(self):
        self.assertEqual(load_run.run_labels("a", 1), ["a"])
        self.assertEqual(load_run.run_labels("a", 3), ["a-1", "a-2", "a-3"])


class Process:
    """A started program that ends when asked to."""

    def communicate(self, *_args, **_kwargs):
        return (None, None)


class Runs(unittest.TestCase):
    """`main` with the programs and the clock replaced: what starts, and what it prints."""

    def main(self, *options):
        """Runs `main`; returns what it started (as commands), how long it slept, and what it printed."""
        started, sleeps, printed = [], [], io.StringIO()
        fake = types.SimpleNamespace(
            Popen=lambda command, **_kw: started.append(command) or Process(),
            run=lambda command, **_kw: started.append(command) or types.SimpleNamespace(returncode=0),
            PIPE=-1, DEVNULL=-3, STDOUT=-2,
        )
        with tempfile.TemporaryDirectory() as out, \
                mock.patch.object(load_run, "subprocess", fake), \
                mock.patch.object(load_run.time, "sleep", sleeps.append), \
                mock.patch.object(load_run.shutil, "copy2"), \
                contextlib.redirect_stdout(printed):
            self.assertEqual(load_run.main(["pult.exe", "a", out, "--quiet", "5", *options]), 0)
        return started, sleeps, printed.getvalue()

    def test_without_load_no_build_starts(self):
        started, sleeps, printed = self.main("--no-load")
        self.assertFalse([c for c in started if c[0] == "cargo"], started)
        self.assertEqual(sleeps, [2, 5])  # the tone's head start, then one quiet period
        self.assertIn("a: no load", printed)

    def test_with_load_the_build_starts_between_two_quiet_periods(self):
        started, sleeps, printed = self.main()
        self.assertEqual(len([c for c in started if c[0] == "cargo"]), 1)
        self.assertEqual(sleeps, [2, 5, 5])
        self.assertIn("a: load ", printed)

    def test_repeat_runs_the_route_again_under_numbered_labels(self):
        started, _sleeps, printed = self.main("--no-load", "--repeat", "2")
        routes = [c for c in started if c[1:2] == ["run"]]
        self.assertEqual([pathlib.Path(c[c.index("--log") + 1]).name for c in routes], ["a-1.csv", "a-2.csv"])
        self.assertIn("a-1: no load", printed)
        self.assertIn("a-2: no load", printed)


class Isolation(unittest.TestCase):
    def test_the_run_has_its_own_config_folder_and_port(self):
        env = load_run.run_env(pathlib.Path("out/config-a"))
        self.assertEqual(env["PULT_CONFIG_DIR"], str(pathlib.Path("out/config-a")))
        self.assertTrue(1 <= int(env["PULT_PORT"]) <= 65535)


if __name__ == "__main__":
    unittest.main()
