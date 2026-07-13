import html.parser
import pathlib
import sqlite3
import subprocess


DOCS_DIR = pathlib.Path(__file__).resolve().parent.parent


connection = sqlite3.connect(":memory:")
connection.executescript((DOCS_DIR / "design" / "schema.sql").read_text())
integrity = connection.execute("PRAGMA integrity_check").fetchone()[0]
if integrity != "ok":
    raise SystemExit(f"SQLite integrity_check failed: {integrity}")
table_count = connection.execute(
    "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"
).fetchone()[0]


class PrototypeParser(html.parser.HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.inline_scripts: list[str] = []
        self._script: list[str] | None = None

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag == "script" and not any(name == "src" for name, _ in attrs):
            self._script = []

    def handle_data(self, data: str) -> None:
        if self._script is not None:
            self._script.append(data)

    def handle_endtag(self, tag: str) -> None:
        if tag == "script" and self._script is not None:
            self.inline_scripts.append("".join(self._script))
            self._script = None


parser = PrototypeParser()
parser.feed((DOCS_DIR / "prototype" / "index.html").read_text())
parser.close()
for script in parser.inline_scripts:
    subprocess.run(["node", "--check", "-"], input=script, text=True, check=True)

print(
    f"Validated SQLite schema ({table_count} tables, integrity_check={integrity}) "
    f"and prototype HTML/JavaScript ({len(parser.inline_scripts)} inline scripts)."
)
