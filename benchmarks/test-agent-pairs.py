"""Offline tests for paired runner planning and artifact production."""
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch


spec = importlib.util.spec_from_file_location("agent_pairs", Path(__file__).with_name("run-agent-pairs.py"))
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class AgentPairs(unittest.TestCase):
    def test_plan(self):
        plan = list(runner.cohort(runner.CLIENTS, 7, 3))
        self.assertEqual(len(plan), 63)
        self.assertEqual(plan[0][3], ("control", "docatlas"))
        self.assertEqual(plan[1][3], ("docatlas", "control"))
        self.assertEqual({p[0] for p in plan}, set(runner.CLIENTS))

    def test_each_adapter_emits_matching_offline_pair(self):
        text = "auth-session em docs/session.md"
        streams = {
            "codex": [{"type": "item.completed", "item": {"type": "agent_message", "text": text}}, {"type": "turn.completed"}],
            "claude": [{"type": "result", "subtype": "success", "is_error": False, "result": text}],
            "antigravity": [{"event": "result", "result": {"status": "SUCCESS", "response": text}}],
        }
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            profile = dict(executable="fake-native", version="1.0", provider="synthetic", model="test", effort="low")
            fake_keys = {"DOCATLAS_BENCH_" + key: "test-only" for key in runner.AUTH.values()}
            for client in runner.CLIENTS:
                with self.subTest(client=client):
                    launches = []

                    def fake_process(argv, *, cwd, env, stdin, stdout, stderr, timeout):
                        launches.append((argv, cwd, env))
                        for event in streams[client]:
                            stdout.write(runner.encoded(event) + b"\n")
                        return SimpleNamespace(returncode=0)

                    with patch.dict(runner.os.environ, fake_keys), patch.object(runner.subprocess, "run", fake_process):
                        for arm in ("control", "docatlas"):
                            self.assertTrue(runner.run_arm(output, "run", client, profile, runner.CASES[0], 0, arm,
                                                          output / "docatlas", 60, "expected-config"))
                    manifests = [json.loads((p.parent / "manifest.json").read_bytes()) for _, p, _ in launches]
                    for key in ("pair_id", "config_sha256", "fixture_sha256", "prompt_sha256", "rtk_enabled"):
                        self.assertEqual(manifests[0][key], manifests[1][key])
                    self.assertTrue(all(m["task_success"] is None for m in manifests))
                    self.assertTrue(all(json.loads((p.parent / "status.json").read_bytes())["markers_match"]
                                        for _, p, _ in launches))
                    self.assertNotIn("docatlas", json.loads((launches[0][1].parent / "mcp.json").read_bytes())["mcpServers"])
                    self.assertIn("docatlas", json.loads((launches[1][1].parent / "mcp.json").read_bytes())["mcpServers"])
                    control_guide = launches[0][1] / ("CLAUDE.md" if client == "claude" else "AGENTS.md")
                    self.assertNotIn("doc-atlas:", control_guide.read_text(encoding="utf-8"))
                    self.assertEqual(launches[0][0][-1], launches[1][0][-1])
                    self.assertNotEqual(launches[0][2]["HOME"], launches[1][2]["HOME"])
                    self.assertEqual(set(runner.AUTH.values()).intersection(launches[0][2]), {runner.AUTH[client]})

    def test_matrix_continues_after_timeout_and_error(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            calls = 0

            def fake_process(argv, **kwargs):
                nonlocal calls
                calls += 1
                if calls == 1:
                    raise runner.subprocess.TimeoutExpired(argv, 60)
                if calls == 2:
                    kwargs["stdout"].write(b'{"type":"result","subtype":"success","is_error":false,"result":"resposta"}\n')
                    return SimpleNamespace(returncode=7)
                if calls == 3:
                    raise OSError("executable unavailable")
                stdout = kwargs["stdout"]
                stdout.write(b'{"type":"result","subtype":"success","is_error":false,"result":"resposta"}\n')
                return SimpleNamespace(returncode=0)

            profile = dict(executable="fake-native", version="1.0", provider="test", model="test", effort="low")
            with patch.dict(runner.os.environ, {"DOCATLAS_BENCH_ANTHROPIC_API_KEY": "test-only"}), patch.object(
                runner.subprocess, "run", fake_process
            ):
                failures = runner.run_matrix(runner.cohort(["claude"], 1, 2), root, "run",
                                             {"claude": profile}, root / "docatlas", 60, {"claude": "config"})
            self.assertEqual(calls, 4)
            self.assertEqual(failures, 3)
            statuses = [json.loads(p.read_bytes()) for p in root.glob("*/status.json")]
            self.assertEqual(len(statuses), 4)
            self.assertEqual(sum(s["timed_out"] for s in statuses), 1)
            self.assertEqual(sum(s["start_error"] for s in statuses), 1)
            self.assertEqual(sum(s["execution_ok"] for s in statuses), 1)
            manifests = [json.loads(p.read_bytes()) for p in root.glob("*/manifest.json")]
            self.assertEqual(sum(m["task_success"] is False for m in manifests), 3)
            self.assertEqual(sum(m["task_success"] is None for m in manifests), 1)

    def test_matrix_stops_if_an_arm_changes_the_fixture(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def modifies_fixture(*args, **kwargs):
                (kwargs["cwd"] / "README.md").write_text("changed", encoding="utf-8")
                return SimpleNamespace(returncode=0)

            profile = dict(executable="fake-native", version="1.0", provider="test", model="test", effort="low")
            with patch.dict(runner.os.environ, {"DOCATLAS_BENCH_ANTHROPIC_API_KEY": "test-only"}), patch.object(
                runner.subprocess, "run", modifies_fixture
            ):
                with self.assertRaisesRegex(RuntimeError, "fixture changed"):
                    runner.run_matrix(runner.cohort(["claude"], 1, 2), root, "run",
                                      {"claude": profile}, root / "docatlas", 60, {"claude": "config"})
            statuses = [json.loads(p.read_bytes()) for p in root.glob("*/status.json")]
            self.assertEqual(len(statuses), 1)
            self.assertFalse(statuses[0]["fixture_unchanged"])


if __name__ == "__main__":
    unittest.main()
