"""Makes the SQLite files here, for the tests of the history: `chromium` is like the profile of
Chrome or Brave, and `earlier` like the data folder of the first preview of Sanderling.

python3 src/history/files/make.py
"""

import sqlite3
from pathlib import Path

HERE = Path(__file__).parent
# 2026-12-25 12:00 UTC, in milliseconds since 1970.
NOON = 1798200000000


def make(path, tables):
    path = HERE / path
    path.parent.mkdir(exist_ok=True)
    path.unlink(missing_ok=True)
    file = sqlite3.connect(path)
    file.execute("PRAGMA page_size = 1024")
    file.executescript(tables)
    return file


def rows(file, table, rows):
    marks = ", ".join("?" * len(rows[0]))
    file.executemany(f"INSERT INTO {table} VALUES ({marks})", rows)


history = make(
    "chromium/History",
    """CREATE TABLE urls(id INTEGER PRIMARY KEY AUTOINCREMENT,url LONGVARCHAR,title LONGVARCHAR,
         visit_count INTEGER DEFAULT 0 NOT NULL,typed_count INTEGER DEFAULT 0 NOT NULL,
         last_visit_time INTEGER NOT NULL,hidden INTEGER DEFAULT 0 NOT NULL);
       CREATE TABLE visits(id INTEGER PRIMARY KEY AUTOINCREMENT,url INTEGER NOT NULL,
         visit_time INTEGER NOT NULL,from_visit INTEGER,
         transition INTEGER DEFAULT 0 NOT NULL);""",
)
rows(
    history,
    "urls",
    [
        (1, "https://typed.example/", "Typed", 2, 1, 0, 0),
        (2, "https://link.example/x", "Link", 1, 0, 0, 0),
        (3, "https://hidden.example/", "Hidden", 1, 0, 0, 1),
        (4, "chrome://settings/", "Settings", 1, 1, 0, 0),
        (5, "https://redirect.example/", "Redirect", 1, 0, 0, 0),
    ],
)
time = (NOON + 11_644_473_600_000) * 1000
rows(
    history,
    "visits",
    [
        (1, 1, time, 0, 0x3000_0001),
        (2, 1, time - 5_000_000, 0, 0x3000_0000),
        (3, 2, time, 0, 0x3000_0000),
        (4, 3, time, 0, 0x3000_0000),
        (5, 4, time, 0, 0x3000_0001),
        (6, 5, time, 0, 0x1000_0000),
    ],
)
history.commit()

favicons = make(
    "chromium/Favicons",
    """CREATE TABLE icon_mapping(id INTEGER PRIMARY KEY,page_url LONGVARCHAR NOT NULL,
         icon_id INTEGER);
       CREATE TABLE favicon_bitmaps(id INTEGER PRIMARY KEY,icon_id INTEGER NOT NULL,
         last_updated INTEGER DEFAULT 0,image_data BLOB,width INTEGER DEFAULT 0,
         height INTEGER DEFAULT 0,last_requested INTEGER DEFAULT 0);""",
)
rows(
    favicons,
    "icon_mapping",
    [
        (1, "https://typed.example/", 1),
        (2, "https://typed.example/", 2),
        (3, "https://link.example/x", 3),
    ],
)
png = b"\x89PNG"
rows(
    favicons,
    "favicon_bitmaps",
    [
        (1, 1, 0, png + b"16", 16, 16, 0),
        (2, 2, 0, png + b"32" + bytes(3000), 32, 32, 0),
        (3, 2, 0, png + b"64", 64, 64, 0),
        (4, 2, 0, png + bytes(40000), 31, 31, 0),
        (5, 3, 0, b"GIF", 32, 32, 0),
    ],
)
favicons.commit()

earlier = make(
    "earlier/history.sqlite3",
    """CREATE TABLE IF NOT EXISTS pages (
         id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE,
         title TEXT NOT NULL, about TEXT NOT NULL
       );
       CREATE TABLE IF NOT EXISTS visits (
         page INTEGER NOT NULL, time INTEGER NOT NULL, weight REAL NOT NULL,
         PRIMARY KEY (page, time)
       ) WITHOUT ROWID;
       CREATE TABLE IF NOT EXISTS choices (
         typed TEXT NOT NULL, page INTEGER NOT NULL, time INTEGER NOT NULL,
         PRIMARY KEY (typed, page, time)
       ) WITHOUT ROWID;
       CREATE TABLE IF NOT EXISTS icons (host TEXT PRIMARY KEY, icon TEXT NOT NULL)
         WITHOUT ROWID;""",
)
rows(
    earlier,
    "pages",
    [
        (3, "https://news.example/one", "News one", "of today"),
        (5, "https://news.example/two", "News two", ""),
    ],
)
rows(earlier, "visits", [(3, NOON, 4.0), (3, NOON - 1000, 4.0), (5, NOON, 1.0)])
rows(earlier, "choices", [("new", 5, NOON), ("new", 5, NOON - 1000)])
rows(earlier, "icons", [("news.example", "aWNvbg==")])
earlier.commit()
