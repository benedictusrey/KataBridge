# `src-tauri/` — Rust Backend & Desktop Shell

Tauri v2 desktop runtime, SQLite search engine, Win32 integrations, and installer config.

- [`src/`](src) — Rust source modules:
  - [`lib.rs`](src/lib.rs) — `AppState`, tray menu, global hotkey (`Ctrl+Alt+D`), Compact Mode (`480x360`), 19 IPC commands.
  - [`db.rs`](src/db.rs) — Core read-only + WAL user DB initialization, portable `data/` resolution, fast startup verification.
  - [`search.rs`](src/search.rs) — Bilingual search, FTS5 queries, KBBI VI sense prioritization & EN hydration, fuzzy suggestions.
  - [`morphology.rs`](src/morphology.rs) — Unicode normalization and Indonesian/English affix stemming.
  - [`user_store.rs`](src/user_store.rs) — Settings JSON, history, bookmarks, custom words, `.jsonl`/`.tsv` pack importer.
  - [`clipboard.rs`](src/clipboard.rs) — Guarded Win32 clipboard listener.
  - [`updater.rs`](src/updater.rs) — SHA-256 + integrity-verified dataset updater.
- [`tauri.conf.json`](tauri.conf.json) & [`Cargo.toml`](Cargo.toml) — Bundle targets (`KataBridge.exe`, NSIS, MSI) and Rust crate manifest.
- [`resources/`](resources) — Packaged `katabridge-core.db` embedded into Windows installers.
