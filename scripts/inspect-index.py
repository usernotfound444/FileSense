"""Read-only aggregate SQLite diagnostics. The immutable view omits uncheckpointed WAL changes."""
import argparse
import json
import sqlite3
from pathlib import Path
from sqlite_pages import page_usage

parser = argparse.ArgumentParser()
parser.add_argument("database", type=Path)
args = parser.parse_args()
path = args.database.resolve()
connection = sqlite3.connect(path.as_uri() + "?mode=ro&immutable=1", uri=True)
try:
    report = {
        "view": "immutable main database; uncheckpointed WAL is excluded",
        "database_bytes": path.stat().st_size,
        "wal_bytes": Path(str(path) + "-wal").stat().st_size if Path(str(path) + "-wal").exists() else 0,
        "page_size": connection.execute("PRAGMA page_size").fetchone()[0],
        "page_count": connection.execute("PRAGMA page_count").fetchone()[0],
        "free_pages": connection.execute("PRAGMA freelist_count").fetchone()[0],
    }
    try:
        report["table_bytes"] = dict(connection.execute(
            "SELECT name, sum(pgsize) FROM dbstat GROUP BY name ORDER BY sum(pgsize) DESC"
        ))
    except sqlite3.DatabaseError as error:
        roots = connection.execute("SELECT name,rootpage FROM sqlite_master WHERE rootpage>0").fetchall()
        try:
            report["table_bytes"] = page_usage(path, roots, report["page_size"])
            report["table_bytes_method"] = "B-tree page traversal, approximate for active databases"
        except (ValueError, OSError, IndexError) as parse_error:
            report["table_bytes_error"] = f"{error}; {parse_error}"
    print(json.dumps(report, indent=2))
finally:
    connection.close()
