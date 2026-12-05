# `pipeline/` — Dictionary ETL & Schema

Stdlib-only Python pipeline compiling open-source corpora into `outputs/katabridge-core.db`.

- [`build_dataset.py`](build_dataset.py) — Downloads/caches corpora into `inputs/raw/`, merges KBBI VI, Wiktionaries, WordNets, Sastrawi, Wikidepia, Outparse, and `community-packs/`, then writes `outputs/katabridge-core.db` + `outputs/manifest.json` and syncs `src-tauri/resources/katabridge-core.db`.
  - Profiles: `--profile fast` (excludes `enwiktionary`), `--profile full` (all sources), `--no-kbbi` (OSI/CC-BY-SA-only build).
- [`schema.sql`](schema.sql) — Compacted SQLite schema (`PRAGMA page_size = 8192`, `WITHOUT ROWID` spell lexicon, `detail=none` FTS5 tables).
- [`sources.json`](sources.json) — Dataset registry, upstream URLs, and licenses.
- [`tests/`](tests) — ETL unit and integration tests (`python -m unittest -v pipeline/tests/test_pipeline.py`).
