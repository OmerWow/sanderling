"""Makes the SQLite files in the folder `files`, with the SQLite that Python brings along.

python3 store/tests/make.py
"""

import os
import shutil
import sqlite3
import tempfile
from pathlib import Path

FILES = Path(__file__).parent / "files"
TABLES = """
CREATE TABLE plain (id INTEGER PRIMARY KEY, name TEXT, amount REAL, data BLOB, "odd, name" INT);
CREATE TABLE keyed ( -- With a comment, (and so on
    one integer not null references plain, value BLOB NOT NULL, two TEXT /* , */ NOT NULL,
    constraint "pk-keyed" primary key (two, one)
) WITHOUT ROWID;
"""


def fill(database, first, last):
    for number in range(first, last):
        # Some are too long for one page.
        data = bytes(number % 251 for _ in range(number * 7 % 3000))
        row = (number, f"näme {number}", number / 4, data, -number * 10**9)
        database.execute("INSERT INTO plain VALUES (?, ?, ?, ?, ?)", row)
        key = (number, data[:900], f"key {number % 10}")
        database.execute("INSERT INTO keyed VALUES (?, ?, ?)", key)


def make(name, encoding, journal, size):
    """Copies the files before the database is closed, as after a crash."""
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, name)
        database = sqlite3.connect(path, isolation_level=None)
        database.execute(f"PRAGMA page_size = {size}")
        database.execute(f"PRAGMA encoding = '{encoding}'")
        database.execute(f"PRAGMA journal_mode = {journal}")
        database.executescript(TABLES)
        database.execute("BEGIN")
        fill(database, 1, 40)
        database.execute("COMMIT")
        if journal == "wal":
            database.execute("PRAGMA wal_checkpoint(TRUNCATE)")
        database.execute("BEGIN")
        fill(database, 40, 60)
        database.execute("DELETE FROM plain WHERE id = 7")
        database.execute("ALTER TABLE plain ADD COLUMN late TEXT")
        database.execute("COMMIT")
        # This is never finished, and must not be seen. Without a cache it goes to the disk.
        database.execute("PRAGMA cache_size = 1")
        database.execute("BEGIN")
        database.execute("UPDATE plain SET name = 'wrong'")
        database.execute("DELETE FROM keyed")
        for file in os.listdir(folder):
            if not file.endswith("-shm"):
                shutil.copy(os.path.join(folder, file), FILES)
        database.execute("ROLLBACK")


FILES.mkdir(exist_ok=True)
make("wal.sqlite", "UTF-16le", "wal", 1024)
make("journal.sqlite", "UTF-8", "delete", 512)
