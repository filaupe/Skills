"""DocAtlas read-only validator. Python 3.10+, standard library only."""
from __future__ import annotations

import argparse
import json
import os
import re
import sys
import stat
from pathlib import Path
from urllib.parse import unquote, urlsplit

START = "<!-- doc-atlas:index -->"
END = "<!-- /doc-atlas:index -->"
HEADER = "| Assunto | Quando consultar | Documento / seção |"
MD = {".md", ".markdown"}
SKIP = {".git", ".svn", "node_modules", "vendor", "dist", "build", "target",
        "__pycache__", ".venv", "venv", ".cache", "coverage", "secrets", "credentials"}
LINK = re.compile(r'(?<!!)\[[^\]\n]+\]\(\s*(<[^>\n]+>|[^\s()]+)(?:\s+["\x27][^)\n]*["\x27])?\s*\)')
FENCE = re.compile(r"^\s{0,3}(~{3,}|\x60{3,})")
ATX = re.compile(r"^\s{0,3}#{1,6}\s+(.+?)\s*#*\s*$")
SETEXT = re.compile(r"^\s{0,3}(?:=+|-+)\s*$")
KEY = re.compile(r"^([a-zA-Z_][\w-]*):\s*(.*)$")
INLINE_CODE = re.compile(r"(\x60+).*?\1")
EXPLICIT_ID = re.compile(r'<(?:a|h[1-6])\b[^>]*\b(?:id|name)=["\x27]([^"\x27]+)["\x27]', re.I)


def archive_original(path: Path) -> bool:
    return "_archive" in (p.lower() for p in path.parts) and path.name.lower() != "index.md"


def blocked(path: Path) -> bool:
    for part in path.parts:
        low = part.lower()
        if low in SKIP or low.startswith(".env") or low.endswith((".pem", ".key", ".pfx")):
            return True
        if part.startswith(".") and part not in (".", ".."):
            return True
    return False


def safe_component(path: Path) -> bool:
    if path.is_symlink() or getattr(path, "is_junction", lambda: False)():
        return False
    # Python 3.10/3.11 lack Path.is_junction; do not traverse Windows reparse points.
    if os.name == "nt":
        try:
            attrs = getattr(path.lstat(), "st_file_attributes", 0)
            if attrs & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400):
                return False
        except FileNotFoundError:
            pass
        except OSError:
            return False
    return True


def visible(text: str) -> list[str]:
    """Mask fenced code, preserve line numbers; inline code masked for link checks."""
    result, fence = [], None
    for line in text.splitlines():
        m = FENCE.match(line)
        if fence:
            result.append("")
            if m and m[1][0] == fence[0] and len(m[1]) >= len(fence) and not line[m.end():].strip():
                fence = None
        elif m:
            fence = m[1]
            result.append("")
        else:
            result.append(line)
    return result


def links(line: str) -> list[str]:
    return [m[1].strip("<>") for m in LINK.finditer(INLINE_CODE.sub("", line))]


def headings(text: str) -> set[str]:
    result, counts = set(), {}
    prior = ""
    for line in visible(text):
        result.update(EXPLICIT_ID.findall(line))
        match = ATX.match(line)
        title = match[1] if match else prior.strip() if prior and SETEXT.match(line) else ""
        if title:
            title = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", title)
            title = re.sub(r"<[^>]+>", "", title).strip().lower()
            slug = re.sub(r"[^\w -]", "", title, flags=re.UNICODE).replace(" ", "-")
            n = counts.get(slug, 0)
            candidate = slug if not n else f"{slug}-{n}"
            while candidate in result:
                n += 1
                candidate = f"{slug}-{n}"
            counts[slug] = n + 1
            result.add(candidate)
        prior = line
    return result


def frontmatter(text: str) -> tuple[dict[str, str], list[str]]:
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return {}, []
    try:
        end = next(i for i in range(1, len(lines)) if lines[i].strip() == "---")
    except StopIteration:
        return {}, ["front matter sem fechamento"]
    fields, duplicates = {}, []
    current = None
    for line in lines[1:end]:
        match = KEY.match(line)
        if match:
            current, value = match.groups()
            if current in fields:
                duplicates.append(f"campo YAML duplicado: {current}")
            fields[current] = value
        elif current and (line.startswith((" ", "\t")) or line.startswith("- ")):
            fields[current] += "\n" + line.strip()
        elif line.strip() and not line.lstrip().startswith("#"):
            current = None
    return fields, duplicates


def scalar(raw: str) -> str | None:
    raw = raw.strip()
    if not raw or "\n" in raw or raw.startswith(("[", "{", "&", "*", "!", "|", ">")):
        return None
    if raw.startswith('"'):
        try:
            value = json.loads(raw)
            return value if isinstance(value, str) else None
        except ValueError:
            return None
    if raw.startswith("'"):
        return raw[1:-1].replace("''", "'") if raw.endswith("'") else None
    return re.split(r"\s+#", raw, maxsplit=1)[0].strip()


def dependencies(raw: str) -> list[str] | None:
    raw = raw.strip()
    if raw == "[]" or not raw:
        return []
    if raw.startswith("[") and raw.endswith("]"):
        values = raw[1:-1].split(",")
    elif all(line.startswith("- ") for line in raw.splitlines()):
        values = [line[2:] for line in raw.splitlines()]
    else:
        return None
    result = [scalar(value) for value in values]
    return result if all(result) else None


class Validator:
    def __init__(self, root: Path, index: str, scopes: list[str], excludes: list[str],
                 index_chars: int, index_entries: int, doc_chars: int, allow_legacy: bool):
        self.root = root.resolve(strict=True)
        if not self.root.is_dir():
            raise ValueError("root deve ser diretório")
        self.errors, self.warnings = [], []
        self.cache, self.meta, self.anchor_cache = {}, {}, {}
        self.coverage, self.indexes, self.visiting = set(), set(), set()
        self.routed, self.ids, self.deps = {}, {}, []
        self.index_chars, self.index_entries, self.doc_chars = index_chars, index_entries, doc_chars
        self.allow_legacy = allow_legacy
        self.excludes = []
        for item in excludes:
            self.excludes.append(self.relative(item))
        self.index = self.relative(index)
        self.scopes = [self.relative(item) for item in scopes] or [self.index.parent]

    def relative(self, path: str | Path) -> Path:
        path = Path(path)
        if path.is_absolute() or path.drive or ".." in path.parts:
            raise ValueError(f"caminho deve ser relativo à raiz e sem '..': {path}")
        return path

    def issue(self, kind: str, path: Path, message: str, line: int | None = None):
        (self.errors if kind == "error" else self.warnings).append(
            {"path": path.as_posix(), "line": line, "message": message}
        )

    def excluded(self, path: Path) -> bool:
        return blocked(path) or any(path == p or p in path.parents for p in self.excludes)

    def safe(self, path: Path) -> bool:
        if self.excluded(path):
            return False
        current = self.root
        for part in path.parts:
            current = current / part
            if not safe_component(current):
                return False
        return True

    def read(self, path: Path) -> str | None:
        if path in self.cache:
            return self.cache[path]
        if not self.safe(path) or archive_original(path):
            return None
        try:
            text = (self.root / path).read_text(encoding="utf-8-sig")
        except (OSError, UnicodeError) as exc:
            self.issue("error", path, f"não foi possível ler: {exc}")
            return None
        self.cache[path] = text
        fields, issues = frontmatter(text)
        self.meta[path] = fields
        for issue in issues:
            self.issue("error", path, issue)
        if "id" in fields:
            ident = scalar(fields["id"])
            if not ident:
                self.issue("warning", path, "id não interpretável no subconjunto YAML suportado")
            elif ident in self.ids:
                self.issue("error", path, f"id duplicado {ident}: {self.ids[ident].as_posix()}")
            else:
                self.ids[ident] = path
        if "depends_on" in fields:
            dep = dependencies(fields["depends_on"])
            if dep is None:
                self.issue("warning", path, "depends_on não interpretável; confira manualmente")
            else:
                self.deps.extend((path, ident) for ident in dep)
        if len(text) > self.doc_chars and START not in text:
            self.issue("warning", path, f"documento longo: {len(text)} caracteres")
        return text

    def target(self, source: Path, raw: str, line: int, index_entry: bool = False):
        try:
            parsed = urlsplit(raw)
        except ValueError:
            self.issue("error", source, f"link inválido: {raw}", line)
            return None
        if parsed.scheme or parsed.netloc:
            if index_entry:
                self.issue("error", source, f"entrada deve apontar para arquivo local: {raw}", line)
            return None
        value = unquote(parsed.path)
        if value.startswith(("/", "\\")) or "\\" in value:
            self.issue("error", source, f"link local não relativo: {raw}", line)
            return None
        parts = list(source.parent.parts) if value else list(source.parts)
        if value:
            for component in value.split("/"):
                if component in ("", "."):
                    continue
                if component == "..":
                    if not parts:
                        self.issue("error", source, f"link fora do projeto: {raw}", line)
                        return None
                    parts.pop()
                else:
                    parts.append(component)
        path = Path(*parts)
        if path.drive or path.is_absolute():
            self.issue("error", source, f"link fora do projeto: {raw}", line)
            return None
        if not self.safe(path):
            self.issue("warning" if not index_entry else "error", source,
                       f"link excluído ou inseguro (não seguido): {raw}", line)
            return None
        if not (self.root / path).exists():
            self.issue("error", source, f"link quebrado: {raw}", line)
            return None
        if index_entry and (self.root / path).is_dir():
            self.issue("error", source, f"entrada deve apontar para documento: {raw}", line)
            return None
        if parsed.fragment and path.suffix.lower() in MD and not archive_original(path):
            text = self.read(path)
            if text is not None:
                if path not in self.anchor_cache:
                    self.anchor_cache[path] = headings(text)
                if unquote(parsed.fragment) not in self.anchor_cache[path]:
                    self.issue("error", source, f"âncora não encontrada: {raw}", line)
        return path

    def inventory(self):
        for scope in self.scopes:
            if not self.safe(scope) or not (self.root / scope).is_dir():
                self.issue("error", scope, "escopo inválido ou excluído")
                continue
            for directory, dirs, files in os.walk(self.root / scope, followlinks=False):
                relative = Path(directory).relative_to(self.root)
                dirs[:] = sorted(d for d in dirs if self.safe(relative / d))
                for name in sorted(files):
                    path = relative / name
                    if path.suffix.lower() in MD and self.safe(path) and not archive_original(path):
                        self.coverage.add(path)

    def visit(self, path: Path):
        if path in self.visiting:
            self.issue("error", path, "ciclo de índices")
            return
        if path in self.indexes:
            return
        text = self.read(path)
        if text is None:
            self.issue("error", path, "índice inacessível")
            return
        self.indexes.add(path)
        self.visiting.add(path)
        fields = self.meta[path]
        schema = scalar(fields.get("documentation_schema", ""))
        if path == self.index:
            if schema != "2" and not (self.allow_legacy and ("documentation_schema" not in fields or schema == "1")):
                self.issue("error", path, "hub requer documentation_schema: 2")
        elif "documentation_schema" in fields:
            self.issue("error", path, "marcador de schema permitido somente no hub")
        if len(text) > self.index_chars:
            self.issue("warning", path, f"índice longo: {len(text)} caracteres (limite orientativo {self.index_chars})")
        lines = visible(text)
        starts = [i for i, line in enumerate(lines) if line.strip() == START]
        ends = [i for i, line in enumerate(lines) if line.strip() == END]
        if len(starts) != 1 or len(ends) != 1 or starts[0] >= ends[0]:
            self.issue("error", path, "esperado um bloco doc-atlas:index completo")
            self.visiting.remove(path)
            return
        body = lines[starts[0] + 1:ends[0]]
        if not body or body[0].strip() != HEADER:
            self.issue("error", path, "cabeçalho de índice inválido")
        if len(body) < 2 or not re.fullmatch(r"\s*\|\s*:?-+:?\s*\|\s*:?-+:?\s*\|\s*:?-+:?\s*\|\s*", body[1]):
            self.issue("error", path, "separador de tabela inválido")
        rows = [(starts[0] + i + 2, line) for i, line in enumerate(body[2:], 2) if line.strip()]
        if len(rows) > self.index_entries:
            self.issue("warning", path, f"índice com {len(rows)} entradas (limite orientativo {self.index_entries})")
        for number, row in rows:
            candidates = links(row)
            if not row.strip().startswith("|") or len(candidates) != 1:
                self.issue("error", path, "entrada deve ter exatamente um link local", number)
                continue
            target = self.target(path, candidates[0], number, True)
            if target is None:
                continue
            if archive_original(target):
                if "_archive" not in (p.lower() for p in path.parts):
                    self.issue("error", path, "original de acervo no catálogo principal", number)
                continue
            if target.suffix.lower() not in MD:
                if "_archive" not in (p.lower() for p in path.parts):
                    self.issue("error", path, "entrada canônica deve apontar para Markdown", number)
                continue
            if target in self.routed:
                self.issue("error", path, f"rota duplicada para {target.as_posix()}", number)
            else:
                self.routed[target] = path
            target_text = self.read(target)
            if target_text is not None and (any(line.strip() == START for line in visible(target_text)) or target == self.index):
                self.visit(target)
        self.visiting.remove(path)

    def run(self):
        self.inventory()
        self.visit(self.index)
        for path in sorted(self.coverage | set(self.routed)):
            text = self.read(path)
            if text is None:
                continue
            if path not in self.indexes and any(line.strip() == START for line in visible(text)):
                self.issue("error", path, "índice sem rota a partir do hub")
            if path not in self.indexes and "documentation_schema" in self.meta[path]:
                self.issue("error", path, "marcador de schema permitido somente no hub")
            if path not in self.indexes and path not in self.routed:
                self.issue("error", path, "documento sem rota no catálogo")
        # Validate local links once per cached canonical Markdown, not raw archives.
        processed = set()
        while set(self.cache) - processed:
            for path in sorted(set(self.cache) - processed):
                processed.add(path)
                for number, line in enumerate(visible(self.cache[path]), 1):
                    for raw in links(line):
                        self.target(path, raw, number)
        for path, ident in self.deps:
            if ident not in self.ids:
                self.issue("error", path, f"dependência ausente: {ident}")
        for name in ("README.md", "AGENTS.md"):
            path = Path(name)
            if path == self.index or not self.safe(path) or not (self.root / path).is_file():
                continue
            try:
                content = (self.root / path).read_text(encoding="utf-8-sig")
            except (OSError, UnicodeError):
                self.issue("warning", path, "não foi possível verificar entrada para o hub")
                continue
            candidates = [raw for line in visible(content) for raw in links(line)]
            # Only check discovery, not unrelated README/AGENTS links.
            def points_to_hub(raw):
                try:
                    parsed = urlsplit(raw)
                    return (not parsed.scheme and not parsed.netloc and
                            Path(unquote(parsed.path)) == self.index)
                except ValueError:
                    return False
            if not any(points_to_hub(raw) for raw in candidates):
                self.issue("warning", path, "entrada direta para o hub não encontrada")
        # Deduplicate diagnostics from checking both table and normal links.
        for issues in (self.errors, self.warnings):
            issues[:] = list({json.dumps(item, sort_keys=True): item for item in issues}.values())
        return {"ok": not self.errors, "errors": self.errors, "warnings": self.warnings,
                "metrics": {"documents_in_scope": len(self.coverage), "indexes": len(self.indexes),
                            "routes": len(self.routed), "markdown_read": len(self.cache)}}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path("."))
    parser.add_argument("--index", default="docs/README.md")
    parser.add_argument("--scope", action="append", default=[], help="documentation root; repeatable")
    parser.add_argument("--exclude", action="append", default=[], help="relative path; repeatable")
    parser.add_argument("--index-chars", type=int, default=4000)
    parser.add_argument("--index-entries", type=int, default=40)
    parser.add_argument("--doc-chars", type=int, default=12000)
    parser.add_argument("--allow-legacy", action="store_true", help="preflight of prepared migration")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    try:
        if min(args.index_chars, args.index_entries, args.doc_chars) <= 0:
            raise ValueError("limites devem ser positivos")
        result = Validator(args.root, args.index, args.scope, args.exclude, args.index_chars,
                           args.index_entries, args.doc_chars, args.allow_legacy).run()
    except (ValueError, OSError) as exc:
        parser.error(str(exc))
    if args.json:
        print(json.dumps(result, ensure_ascii=True, indent=2))
    else:
        for kind in ("errors", "warnings"):
            for item in result[kind]:
                line = f":{item['line']}" if item["line"] else ""
                print(f"{kind.upper()} {item['path']}{line}: {item['message']}")
        print(f"DocAtlas: {len(result['errors'])} error(s), {len(result['warnings'])} warning(s). {result['metrics']}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
