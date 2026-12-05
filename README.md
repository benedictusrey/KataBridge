# DictIDEN

Offline-first Indonesian ↔ English desktop dictionary built with **Tauri v2**, **Rust**, **SQLite FTS5**, and the **Hallmark Almanac** UI—designed as a modern, open-source replacement for Kamus 2.04.

## Key Features

- **Offline-first dual-database engine**: Read-only `dictiden-core.db` (127,320+ entries, 357,071+ senses in the fast profile; FTS5 prefix & full-text search) paired with a local `user.db` for history, bookmarks, custom words, and imported packs.
- **Full & Compact modes**: Expandable two-pane almanac view (`880×620`) or compact always-on-top lookup bar (`440×320`).
- **Light & derived Dark themes**: Paper-ink Hallmark Almanac palette with `system`, `light`, and `dark` mode support.
- **Bilingual morphology & typo recovery**:
  - Sastrawi-validated Indonesian affix/stemming analysis (`me-`, `di-`, `ter-`, `ber-`, `pe-`, `-kan`, `-i`, `-an`, `-nya`, and reduplication).
  - English lemmatization (`-s/-es`, `-ed`, `-ing`, `-er/-est`, irregular stems).
  - Edit-distance typo suggestions backed by the compiled `spell_lexicon`.
- **Guarded opt-in clipboard lookup**: Polls clipboard changes only when enabled; rejects URLs, file paths, emails, code tokens, multi-line blocks, pure numbers, and strings longer than 64 characters or 4 words.
- **Custom dictionary & vocabulary packs**: Add, edit, and export custom entries (`user_entries`), or import community `.jsonl` / `.tsv` vocabulary packs directly into `user.db`.
- **Optional clean-room Kamus 2.04 importer**: End users with a local copy of Kamus 2.04 can optionally import its `.dat` files (UCL NRV2E_8) into their local `user.db`; no proprietary data is ever bundled or redistributed.

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Focus search input and select current query |
| `↑` / `↓` | Move selection through results |
| `Enter` | Run search and record entry in history |
| `Alt+1` / `Alt+2` / `Alt+3` | Switch direction (`Auto`, `EN → ID`, `ID → EN`) |
| `Ctrl+Shift+M` | Toggle Compact mode |
| `Ctrl+Shift+C` | Toggle guarded clipboard monitor |
| `Ctrl+D` | Bookmark / unbookmark active entry |
| `Esc` | Clear active search query, or hide window to system tray |
| `Ctrl+Alt+D` | Global hotkey to show window and focus search |
| Double-click toolbar | Toggle Compact mode (ignoring buttons/inputs) |

## Self-Contained Workspace Layout

All build artifacts, raw source downloads, working files, and runtime user state stay self-contained inside the repository root:

- `inputs/` — Downloaded upstream open datasets (`inputs/raw/`), optional local packs (`inputs/packs/`), and optional user-supplied Kamus2 `.dat` files (`inputs/kamus2/`).
- `working/` — Intermediate ETL staging databases (`working/staging/`) and development notes.
- `outputs/` — Compiled `dictiden-core.db`, `manifest.json`, user exports (`outputs/exports/`), and packaged Windows release artifacts (`outputs/release/`).
- `data/` — Runtime user state (`user.db`, `settings.json`, optional `core-override.db`), overridable via `DICTIDEN_DATA_DIR`.

## Building from Source

### Prerequisites

- **Python 3.10+** (stdlib-only ETL pipeline; zero third-party Python dependencies)
- **Node.js 20+** and `npm`
- **Rust toolchain** (`cargo`, `rustc`) and Windows WebView2 runtime (for Tauri v2)

### 1. Rebuild the Core Dictionary Dataset

```powershell
# Fast profile (~81 MiB SQLite DB; excludes 2.9 GB enwiktionary stream)
python pipeline/build_dataset.py --profile fast

# Full profile (downloads and streams full Kaikki English Wiktionary)
python pipeline/build_dataset.py --profile full
```

Both commands write `outputs/dictiden-core.db`, `outputs/manifest.json`, and sync the resource copy to `src-tauri/resources/dictiden-core.db`.

### 2. Install Frontend Dependencies & Build Desktop App

```powershell
npm install
npm run build
npx tauri build
# If NSIS/WiX bundlers are unavailable on your machine:
npx tauri build --no-bundle
```

The standalone Windows binary is emitted at `src-tauri/target/release/DictIDEN.exe`.

### 3. Run Verification Suites

```powershell
python -m unittest -v pipeline/tests/test_pipeline.py
npm test
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml -- --ignored
```

## Dual Licensing

- **Application & Pipeline Source Code:** [MIT License](LICENSE).
- **Compiled Dataset (`dictiden-core.db`) & Pipeline Outputs:** **Creative Commons Attribution-ShareAlike 4.0 International (CC-BY-SA 4.0)**. See [DATA_LICENSES.md](DATA_LICENSES.md) for full upstream dataset attributions (Wiktionary/Kaikki.org, Wordnet Bahasa, Princeton WordNet 3.0, Sastrawi, Wikidepia `indonesian_datasets`, and `outparse/english-dictionary-dataset`).
