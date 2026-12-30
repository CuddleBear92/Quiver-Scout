
CREATE TABLE IF NOT EXISTS items (
    source TEXT NOT NULL, key TEXT NOT NULL, url TEXT, title TEXT, game TEXT, page TEXT, method TEXT,
    platform TEXT, author TEXT, added TEXT, released TEXT, version TEXT, pushed TEXT, slug TEXT, extra TEXT
);
CREATE INDEX IF NOT EXISTS items_source ON items(source);
CREATE INDEX IF NOT EXISTS items_key ON items(key);
-- Pages and records already read from a site, with the version they were read at (a sitemap lastmod, a last push).
CREATE TABLE IF NOT EXISTS pages (
    source TEXT NOT NULL, url TEXT NOT NULL, version TEXT, data TEXT, PRIMARY KEY (source, url)
);
-- ETag / Last-Modified of whole files (catalogs, sitemaps), and the body, so an unchanged file isn't downloaded again.
CREATE TABLE IF NOT EXISTS http_cache (
    url TEXT PRIMARY KEY, etag TEXT, last_modified TEXT, body BLOB, fetched_at TEXT
);
CREATE TABLE IF NOT EXISTS seen (key TEXT PRIMARY KEY, first_seen TEXT);
-- What the last check of each link found (see linkcheck.py).
CREATE TABLE IF NOT EXISTS links (key TEXT PRIMARY KEY, data TEXT);
CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v TEXT);
