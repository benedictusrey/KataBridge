<p align="center">
  <img src="docs/assets/katabridge-icon.png" alt="KataBridge icon" width="96" height="96" />
</p>

# KataBridge

Offline-first Indonesian ↔ English desktop dictionary built with **Tauri v2**, **Rust**, **SQLite FTS5**, and the **Hallmark Almanac** UI—fast, compact, and open-source.

Created by [@benedictusrey](https://github.com/benedictusrey).

## Folder Map

Every directory states its role up front (with internal `README.md` guides in each source folder):

| Folder | Tracked | Purpose |
| :--- | :--- | :--- |
| [`frontend/`](frontend/README.md) | Yes | Hallmark Almanac UI (`src/`, `styles/`, `tests/`, Vite entrypoint) |
| [`src-tauri/`](src-tauri/README.md) | Yes | Rust search/morphology backend, SQLite dual-DB layer, Win32 tray & installers |
| [`pipeline/`](pipeline/README.md) | Yes | Stdlib-only Python ETL builder, schema (`schema.sql`), sources registry & tests |
| [`community-packs/`](community-packs/README.md) | Yes | Curated `.jsonl` slang, modern, and technical vocab packs (`modern-id-en-slang.jsonl`) |
| [`docs/`](docs/DATA_LICENSES.md) | Yes | Contributor guide ([CONTRIBUTING.md](docs/CONTRIBUTING.md)) & attributions ([DATA_LICENSES.md](docs/DATA_LICENSES.md)) |
| `inputs/` | Cached local | Raw downloaded datasets (`inputs/raw/`) |
| [`outputs/`](outputs/) | Release artifacts | Compiled `katabridge-core.db` (`275.11 MiB`), `manifest.json`, and `outputs/release/` EXE/MSI/NSIS |
| `data/` | Runtime local | Active user database (`user.db`), settings, and optional `core-override.db` |
| `working/` | Temporary local | Staging directory for ETL builds and progress ledger (`working/sdd/progress.md`) |

See [implementations.md](implementations.md) for the complete architecture, schema, API, and UI reference.

## Key Features

- **Offline-first dual-database engine**: Read-only `katabridge-core.db` (**489,099** entries, **1,162,422** senses, **230,054** KBBI VI senses in the compacted `full` profile; `275.11 MiB`) paired with WAL `user.db` for history, bookmarks, custom words, and imported packs.
- **KBBI VI explanations on English & Indonesian lookups**: English searches show Indonesian translations, authoritative **KBBI Edisi VI** explanations, and separated English definitions cleanly in one sheet.
- **Full & Compact modes**: Centered expandable two-pane Almanac workbench (`1040×700`) or compact always-on-top lookup bar (`500×400`) with idle Recent/Saved quick chips, copy toast footer, theme toggle, About dialog, and expandable details (`<details>`).
- **Light & Dark themes**: OKLCH Almanac paper-ink palette with `system`, `light`, and `dark` mode support.
- **Bilingual morphology & typo recovery**: Sastrawi root guard + Indonesian/English stemmers, compound space-split resolution, and bounded Levenshtein typo suggestions.
- **Guarded clipboard monitor & custom packs**: Enabled by default (`Settings → Clipboard monitor` toggleable anytime); Win32 listener filters URLs/paths/tokens/multi-line blocks (`<= 64` chars, `<= 4` words); import `.jsonl` / `.tsv` packs via Data settings.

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

## Building from Source

### Prerequisites

- **Python 3.10+** (stdlib-only ETL pipeline; zero third-party Python dependencies)
- **Node.js 20+** and `npm`
- **Rust toolchain** (`cargo`, `rustc`) and Windows WebView2 runtime (for Tauri v2)

### 1. Rebuild the Core Dictionary Dataset

```powershell
# Fast profile (excludes 2.9 GB enwiktionary stream)
python pipeline/build_dataset.py --profile fast

# Full compacted profile (streams Kaikki EN Wiktionary + KBBI VI + WordNets + packs -> 275.11 MiB)
python pipeline/build_dataset.py --profile full

# Strictly OSI/CC-BY-SA-only build (excludes KBBI VI)
python pipeline/build_dataset.py --profile full --no-kbbi
```

All builds write `outputs/katabridge-core.db`, `outputs/manifest.json`, and sync the resource copy to `src-tauri/resources/katabridge-core.db`.

### 2. Install Frontend Dependencies & Build Desktop App

```powershell
npm install
npm run build
npx tauri build
# Standalone binary only (skips NSIS/WiX bundlers):
npx tauri build --no-bundle
```

The standalone Windows binary is emitted at `src-tauri/target/release/KataBridge.exe` and copied into `outputs/release/` along with the `.msi` (`91.86 MiB`) and NSIS setup (`62.51 MiB`).

### 3. Run Verification Suites

```powershell
python -m unittest -v pipeline/tests/test_pipeline.py
npm test
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --release --manifest-path src-tauri/Cargo.toml search::tests::test_real_core_db_latency_and_morphology -- --ignored --nocapture
```

## Licensing

- **Application & Pipeline Source Code:** [MIT License](LICENSE).
- **Compiled Dataset (`katabridge-core.db`) & Pipeline Outputs:** Open-source CC-BY-SA 4.0 / MIT / CC0 datasets paired with KBBI Edisi VI reference corpus (Badan Pengembangan dan Pembinaan Bahasa, Kemendikdasmen RI, via `Definisi/kbbi`). See [docs/DATA_LICENSES.md](docs/DATA_LICENSES.md) and [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md).
