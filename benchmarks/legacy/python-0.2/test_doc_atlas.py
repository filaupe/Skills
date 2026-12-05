import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "plugins/doc-atlas/skills/doc-atlas/scripts/validate.py"
spec = importlib.util.spec_from_file_location("validate", SCRIPT)
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)


def index(rows, hub=False, schema=2):
    head = f"---\ndocumentation_schema: {schema}\n---\n\n" if hub else ""
    return head + "# Index\n\n" + v.START + "\n" + v.HEADER + "\n| --- | --- | --- |\n" + "".join(
        f"| {title} | Consultar {title} | [{title}]({target}) |\n"
        for title, target in rows
    ) + v.END + "\n"


class ValidatorTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)

    def put(self, path, text):
        p = self.root / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")

    def check(self, **kwargs):
        options = dict(root=self.root, index="docs/README.md", scopes=[], excludes=[],
                       index_chars=4000, index_entries=40, doc_chars=12000, allow_legacy=False)
        options.update(kwargs)
        return v.Validator(**options).run()

    def assert_error(self, result, term):
        self.assertFalse(result["ok"], result)
        self.assertTrue(any(term in e["message"] for e in result["errors"]), result)

    def test_flat_minimal_metadata_and_anchor(self):
        self.put("docs/README.md", index([("Auth", "auth.md#sessão"), ("Deploy", "deploy.md")], True))
        self.put("docs/auth.md", "# Autenticação\n\n## Sessão\n\n[Deploy](deploy.md#deploy)\n")
        self.put("docs/deploy.md", "# Deploy\n")
        self.put("AGENTS.md", "[Docs](docs/README.md)")
        self.assertTrue(self.check()["ok"])

    def test_hierarchy_and_monorepo(self):
        self.put("docs/README.md", index([("API", "../packages/api/docs/README.md")], True))
        self.put("packages/api/docs/README.md", index([("Auth", "auth.md")]))
        self.put("packages/api/docs/auth.md", "# Auth\n")
        result = self.check(scopes=["docs", "packages/api/docs"])
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["metrics"]["indexes"], 2)

    def test_orphan_document(self):
        self.put("docs/README.md", index([], True))
        self.put("docs/unused.md", "# Unused")
        self.assert_error(self.check(), "sem rota")

    def test_broken_link_and_anchor(self):
        self.put("docs/README.md", index([("A", "a.md#missing"), ("B", "b.md")], True))
        self.put("docs/a.md", "# A\n")
        result = self.check()
        self.assert_error(result, "link quebrado")
        self.assert_error(result, "âncora não encontrada")

    def test_duplicate_ids_and_missing_dependency(self):
        self.put("docs/README.md", index([("A", "a.md"), ("B", "b.md")], True))
        self.put("docs/a.md", "---\nid: A\ndepends_on: [B]\n---\n# A")
        self.put("docs/b.md", "---\nid: A\n---\n# B")
        result = self.check()
        self.assert_error(result, "id duplicado")
        self.assert_error(result, "dependência ausente")

    def test_valid_dependencies_and_legacy_metadata(self):
        self.put("docs/README.md", index([("A", "a.md"), ("B", "b.md")], True))
        self.put("docs/a.md", "---\nid: A\nowner: existing\nstatus: draft\ndepends_on:\n  - B\n---\n# A")
        self.put("docs/b.md", "---\nid: B\n---\n# B")
        self.assertTrue(self.check()["ok"])

    def test_duplicate_route(self):
        self.put("docs/README.md", index([("A", "a.md"), ("B", "a.md#a")], True))
        self.put("docs/a.md", "# A")
        self.assert_error(self.check(), "rota duplicada")

    def test_cycle(self):
        self.put("docs/README.md", index([("Area", "area/README.md")], True))
        self.put("docs/area/README.md", index([("Hub", "../README.md")]))
        self.assert_error(self.check(), "ciclo de índices")

    def test_archive_bytes_ignored(self):
        self.put("docs/README.md", index([("Legacy", "_archive/legacy/index.md")], True))
        self.put("docs/_archive/legacy/index.md", index([("Old", "old.md")]))
        raw = self.root / "docs/_archive/legacy/old.md"
        raw.write_bytes(b"\xff\x00 invalid UTF-8")
        digest = hashlib.sha256(raw.read_bytes()).hexdigest()
        result = self.check()
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["metrics"]["markdown_read"], 2)
        self.assertEqual(hashlib.sha256(raw.read_bytes()).hexdigest(), digest)

    def test_archive_raw_not_canonical(self):
        self.put("docs/README.md", index([("Raw", "_archive/old.md")], True))
        self.put("docs/_archive/old.md", "# Raw")
        self.assert_error(self.check(), "original de acervo")

    def test_excluded_paths_and_traversal(self):
        self.put("docs/README.md", index([("A", "a.md"), ("Outside", "../../outside.md")], True))
        self.put("docs/a.md", "# A\n")
        self.put("docs/node_modules/ignored.md", "# Ignored")
        self.put("docs/redirect.md", "# Redirect")
        result = self.check(excludes=["docs/redirect.md"])
        self.assert_error(result, "fora do projeto")
        self.assertFalse(any("sem rota" in e["message"] for e in result["errors"]), result)

    def test_symlink_not_followed(self):
        self.put("docs/README.md", index([("Link", "alias.md")], True))
        with tempfile.TemporaryDirectory() as other:
            target = Path(other) / "sensitive.md"
            target.write_text("DO NOT READ", encoding="utf-8")
            try:
                (self.root / "docs/alias.md").symlink_to(target)
            except OSError:
                self.skipTest("symlink creation unavailable")
            self.assert_error(self.check(), "inseguro")

    def test_fences_and_inline_code_ignored(self):
        self.put("docs/README.md", index([("A", "a.md")], True))
        self.put("docs/a.md", "# A\n\n~~~md\n[missing](x.md)\n~~~\n" +
                 "\x60[missing](x.md)\x60\n\n[Example](https://example.invalid)\n")
        self.assertTrue(self.check()["ok"])

    def test_budgets_and_read_only_reexecution(self):
        self.put("docs/README.md", index([("A", "a.md")], True))
        self.put("docs/a.md", "# A\n\n" + "text " * 300)
        def snapshot():
            return {p.relative_to(self.root): p.read_bytes() for p in self.root.rglob("*") if p.is_file()}
        before = snapshot()
        first = self.check(index_chars=20, doc_chars=20)
        second = self.check(index_chars=20, doc_chars=20)
        self.assertTrue(first["ok"])
        self.assertGreaterEqual(len(first["warnings"]), 2)
        self.assertEqual(first, second)
        self.assertEqual(before, snapshot())

    def test_legacy_preflight_and_future_schema(self):
        self.put("docs/README.md", index([], True, 1))
        self.assertFalse(self.check()["ok"])
        self.assertTrue(self.check(allow_legacy=True)["ok"])
        self.put("docs/README.md", index([], True, 3))
        self.assertFalse(self.check(allow_legacy=True)["ok"])

    def test_percent_encoded_path_and_repeat_anchor(self):
        self.put("docs/README.md", index([("A", "some%20file.md#same-1")], True))
        self.put("docs/some file.md", "# Same\n\n## Same\n")
        self.assertTrue(self.check()["ok"])


if __name__ == "__main__":
    unittest.main()
