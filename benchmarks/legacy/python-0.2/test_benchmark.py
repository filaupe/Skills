import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "benchmarks/retrieval.py"
spec = importlib.util.spec_from_file_location("retrieval", SCRIPT)
b = importlib.util.module_from_spec(spec)
spec.loader.exec_module(b)


class BenchmarkTests(unittest.TestCase):
    def test_small_stays_flat(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            questions = b.create_fixture(root, "adaptive", 2, 2)
            self.assertFalse((root / "docs/auth/README.md").exists())
            self.assertTrue(b.simulate(root, "adaptive", questions[0])["correct"])

    def test_large_hierarchy(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            questions = b.create_fixture(root, "adaptive", 3, 15)
            self.assertTrue((root / "docs/auth/README.md").exists())
            self.assertTrue(all(b.simulate(root, "adaptive", q)["correct"] for q in questions))

    def test_offline_variants_correct(self):
        result = b.run_benchmark(3, 15, 6)
        self.assertTrue(all(v["correct"] == 6 for v in result.values()))
        self.assertLess(result["adaptive"]["median_context_chars"], result["flat"]["median_context_chars"])

    def test_event_parser(self):
        events = [
            {"type": "item.completed", "item": {"type": "command_execution"}},
            {"type": "item.completed", "item": {"type": "agent_message", "text": "VALUE-01-01"}},
            {"type": "turn.completed", "usage": {"input_tokens": 100, "cached_input_tokens": 20, "output_tokens": 10}}
        ]
        result = b.parse_events("\n".join(json.dumps(e) for e in events))
        self.assertEqual(result["usage"]["input_tokens"], 100)
        self.assertEqual(result["tool_calls"], 1)
        self.assertEqual(result["answer"], "VALUE-01-01")
        self.assertIsNone(b.parse_events("")["usage"])


if __name__ == "__main__":
    unittest.main()
