"""We preserve target coverage and exact test selection when splitting CI."""
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("ci_tests", Path(__file__).resolve().parents[1] / "ci-tests.py")
ci = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ci)


class CiTests(unittest.TestCase):
    def test_shards_cover_each_discovered_test_once_including_prefix_names(self):
        names = ci.cli_tests("alpha: test\nalpha_long: test\nnested::beta: test\nbench: benchmark\n\n3 tests, 1 benchmark\n")
        shards = [ci.partition(names, i, 4) for i in range(4)]
        self.assertEqual(sorted(n for shard in shards for n in shard), names)
        self.assertEqual(len(set(n for shard in shards for n in shard)), len(names))
        for index, count in [(-1, 4), (4, 4), (0, 0)]:
            with self.assertRaises(ValueError):
                ci.partition(names, index, count)

    def test_every_non_cli_integration_target_is_discovered_without_a_fixed_list(self):
        metadata = {"packages": [{"name": ci.PACKAGE, "targets": [
            {"name": name, "kind": [kind]} for name, kind in
            [("cli", "test"), ("identity", "test"), ("future_test", "test"), ("example", "example")]
        ]}]}
        commands = ci.module_commands(metadata)
        self.assertEqual([c[-1] for c in commands if "--test" in c], ["identity", "future_test"])
        self.assertTrue(all(flag in commands[0] for flag in ["--lib", "--bins", "--examples"]))
        self.assertIn("--doc", commands[-1])

    def test_cli_propagates_failure_and_preserves_ignored_test_policy(self):
        artifact = {"reason": "compiler-artifact", "executable": "/test/cli", "profile": {"test": True}, "target": {"name": "cli"}}
        calls = []

        def run(command, **kwargs):
            calls.append(command)
            if command[0] == "cargo":
                return subprocess.CompletedProcess(command, 0, json.dumps(artifact))
            return subprocess.CompletedProcess(command, int(command[2] == "fail"), "test output")

        with tempfile.TemporaryDirectory() as output, patch.object(ci.subprocess, "run", side_effect=run), patch.object(
            ci.subprocess, "check_output", return_value="fail: test\nignored: test\n"
        ), patch.dict(ci.os.environ, {"GITHUB_STEP_SUMMARY": ""}):
            self.assertEqual(ci.run_cli(0, 1, 1, output), 1)
            report = json.loads((Path(output) / "cli-timings-0.json").read_text())
        self.assertEqual(len(report["tests"]), 2)
        self.assertEqual(calls[1:], [["/test/cli", "--exact", n, "--nocapture"] for n in ["fail", "ignored"]])

    def test_missing_cli_artifact_and_empty_discovery_fail_closed(self):
        artifact = {"reason": "compiler-artifact", "executable": "/test/cli", "profile": {"test": True}, "target": {"name": "cli"}}
        for artifacts in [[], [artifact]]:
            with patch.object(ci.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, "\n".join(map(json.dumps, artifacts)))), patch.object(
                ci.subprocess, "check_output", return_value=""
            ), self.assertRaises(RuntimeError):
                ci.run_cli(0, 1, 1)


if __name__ == "__main__":
    unittest.main()
