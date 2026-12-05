<p align="center">
  <img src="docs/assets/katabridge-icon.png" alt="KataBridge open-book bridge icon" width="108" height="108" />
</p>

<h1 align="center">KataBridge</h1>

<p align="center">
  <strong>Offline-first Indonesian &#8596; English desktop dictionary paired with KBBI Edisi VI definitions</strong><br/>
  Built with <a href="https://tauri.app">Tauri v2</a>, Rust, SQLite full-text search (FTS5), and Sastrawi Indonesian stemming
</p>

<p align="center">
  <img alt="Platform Windows 10 and 11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-1D2430?style=flat-square" />
  <img alt="Built with Rust and Tauri v2" src="https://img.shields.io/badge/engine-Rust%20%2B%20Tauri%20v2-1D2430?style=flat-square" />
  <img alt="489K plus Entries and KBBI VI" src="https://img.shields.io/badge/corpus-489K%2B%20Entries%20%C2%B7%20KBBI%20VI-B3266B?style=flat-square" />
  <img alt="Sub-millisecond SQLite FTS5" src="https://img.shields.io/badge/lookup-Sub--ms%20FTS5-1D2430?style=flat-square" />
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-1D2430?style=flat-square" />
  <a href="https://github.com/benedictusrey"><img alt="Author benedictusrey" src="https://img.shields.io/badge/author-%40benedictusrey-141920?style=flat-square&amp;logo=github" /></a>
</p>

<p align="center">
  <img src="docs/assets/katabridge-hero.jpg" alt="KataBridge Hero Banner showing Dark and Light Almanac desktop windows with English and Indonesian dictionary entries" width="100%" />
</p>

---

## Why KataBridge

Most dictionary tools either need an active internet connection, slow down inside multi-tab browsers, or give bare glosses without explaining how a word works in Bahasa Indonesia. **KataBridge** runs natively on Windows 10/11 with the entire bilingual lexicon and **Kamus Besar Bahasa Indonesia (KBBI Edisi VI)** stored locally for sub-millisecond (`0.84 ms` p95 on release benchmark queries) lookups and zero startup network calls. Its read-only core database stays separate from your personal `user.db`, so custom words, bookmarks, history, and imported packs survive core updates untouched.

<p align="center">
  <img src="docs/assets/katabridge-signature.jpg" alt="KataBridge Signature Banner illustrating Indonesian KBBI VI dictionary pages bridging across to English typography and the Compact lookup bar" width="100%" />
</p>

---

## Quick Start

1. **Install or Extract:** Run `KataBridge_1.0.0_x64-setup.exe` (recommended), `KataBridge_1.0.0_x64_en-US.msi` from [GitHub Releases](https://github.com/benedictusrey/KataBridge/releases), or launch a local build directly from `outputs/release/KataBridge.exe`.
2. **Look Up Anywhere:** Copy a short word or phrase while working (clipboard watch is enabled by default), press `Ctrl+Alt+D` from any app, or type directly into the search bar.
3. **Switch Modes Anytime:** Press `Ctrl+Shift+M` to toggle between the full two-pane reading workbench (`1040×700`) and the pinned always-on-top Compact lookup bar (`500×400`).

---

## Core Capabilities

<p align="center">
  <img src="docs/assets/katabridge-features.jpg" alt="KataBridge Four-Column Features Banner highlighting 489K entries, SQLite FTS5 and Sastrawi morphology, Compact 500x400 mode, and Smart Settings" width="100%" />
</p>

1. **489K+ Bilingual Entries paired with KBBI Edisi VI**
   Includes **489,099** entries (`247,611` English / `241,488` Indonesian), **1,162,422** senses, **230,054** KBBI VI definitions, **34,022** bilingual phrases, and **432,118** inflected forms. Looking up an English term displays Indonesian translations, authoritative **KBBI VI** explanations (`Penjelasan Bahasa Indonesia`), and separated English definitions on one printed sheet.

2. **Sub-Millisecond Search, Stemming & Typo Recovery**
   Prepared memory-mapped SQLite FTS5 queries strip Indonesian `me-`, `di-`, `ter-`, `ber-`, and `-kan` affixes using a Sastrawi root guard alongside English stemming, compound space-split detection, and bounded Levenshtein typo suggestions.

3. **Centered Full (`1040×700`) & Compact (`500×400`) Workspace**
   Launches centered on screen in a clean Light or Dark print-inspired interface. Compact mode floats above active windows, surfaces clickable **Recent** and **Saved** chips when idle, and tucks secondary etymology/phrase tables inside expandable `<details>` sections.

4. **Guarded Clipboard Monitor & Personal Vocabulary Packs**
   Win32 clipboard listening triggers only on short lookup candidates (`<= 64` characters, `<= 4` words, excluding URLs, file paths, tokens, and multi-line text) and can be toggled with `Ctrl+Shift+C`. Add personal definitions or import/export `.jsonl` and `.tsv` packs inside `Data & updates`.

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Focus search input and select current query |
| `ArrowUp` / `ArrowDown` | Navigate entries in the Index rail |
| `Enter` | Run search and record entry in history |
| `Alt+1` / `Alt+2` / `Alt+3` | Switch translation direction (`Auto`, `EN → ID`, `ID → EN`) |
| `Ctrl+Shift+M` | Toggle Full (`1040×700`) / Compact (`500×400`) mode |
| `Ctrl+Shift+C` | Toggle guarded clipboard monitor |
| `Ctrl+D` | Bookmark or unbookmark active entry |
| `Esc` | Clear active search query, or hide window to system tray |
| `Ctrl+Alt+D` | Global OS hotkey to show window and focus search |
| Double-click toolbar | Toggle Compact mode (ignoring buttons and inputs) |

---

## Windows Packages & Release Artifacts

Local release artifacts and SHA-256 verification metadata (`manifest.json`) are staged under `outputs/release/` after `npx tauri build`:

| Package | Artifact | Size & Notes |
| --- | --- | --- |
| **NSIS Installer (Recommended)** | `KataBridge_1.0.0_x64-setup.exe` | `62.51 MiB` · Windows x64 per-user setup with KataBridge icon & branding |
| **MSI Installer** | `KataBridge_1.0.0_x64_en-US.msi` | `91.86 MiB` · Windows x64 WiX enterprise installer |
| **Portable Executable + Core DB** | `KataBridge.exe` + `katabridge-core.db` | `15.75 MiB` binary + `275.11 MiB` uncompressed read-only SQLite database |

> Why are installers smaller than the `275.11 MiB` portable database? Both NSIS (LZMA) and MSI (CAB) compress the repetitive SQLite text/FTS5 pages tightly during packaging and unpack `katabridge-core.db` locally on install.

---

## Project Layout & Building from Source

| Folder | Role | Details |
| --- | --- | --- |
| [`frontend/`](frontend/README.md) | Desktop UI | Vanilla ES modules (`src/`, `styles/`, `tests/`), bundled local fonts, Vite build |
| [`src-tauri/`](src-tauri/README.md) | Rust & Tauri v2 backend | Search/morphology engine, dual SQLite store, Win32 clipboard/tray, NSIS & WiX assets |
| [`pipeline/`](pipeline/README.md) | Corpus builder | Stdlib Python dataset pipeline, SQLite schema (`schema.sql`), manifest & tests |
| [`community-packs/`](community-packs/README.md) | Curated vocabulary packs | `.jsonl` modern, slang, and technical additions (`modern-id-en-slang.jsonl`) |
| `docs/` | Project guides | [Contributor guide](docs/CONTRIBUTING.md), [dataset licenses](docs/DATA_LICENSES.md), and README banner assets |

See [implementations.md](implementations.md) for the complete architecture, schema, Tauri command, and UI specification.

### Build & Verify from Source

Requires **Python 3.10+** (standard library only), **Node.js 20+**, **Rust (`cargo`)**, and the Windows WebView2 runtime. Running `build_dataset.py` downloads and caches raw open-source corpora into `inputs/raw/`:

```powershell
# 1. Build the compacted core dictionary (489K entries) & sync src-tauri/resources/katabridge-core.db
python pipeline/build_dataset.py --profile full

# Optional profiles:
#   --no-kbbi       Exclude KBBI VI for strictly OSI/CC-BY-SA-only redistribution
#   --profile fast  Skip the large English Wiktionary stream for fast local test builds
python pipeline/build_dataset.py --profile full --no-kbbi
python pipeline/build_dataset.py --profile fast

# 2. Build frontend assets & native Windows executable + NSIS/MSI installers
npm install
npm run build
npx tauri build

# 3. Run automated verification suites
python -m unittest -v pipeline/tests/test_pipeline.py
npm test
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --release --manifest-path src-tauri/Cargo.toml search::tests::test_real_core_db_latency_and_morphology -- --ignored --nocapture
```

---

## Privacy, Licensing & Author

- **Local & Private:** Zero telemetry, zero cloud accounts, and zero background network requests during startup or dictionary lookup. Network access occurs only when running **Check for updates** with a user-configured manifest URL in Settings.
- **Software & Corpus Licenses:** Application and pipeline source code is licensed under the [MIT License](LICENSE). The default compiled core corpus combines open-source Wiktionary, Wordnet Bahasa, Princeton WordNet 3.0, Sastrawi, Wikidepia, and Outparse datasets with **KBBI Edisi VI** reference data (Badan Pengembangan dan Pembinaan Bahasa, Kemendikdasmen RI, via `Definisi/kbbi`). For strictly OSI/CC-BY-SA-only distribution, rebuild with `--no-kbbi`; see [docs/DATA_LICENSES.md](docs/DATA_LICENSES.md) and [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md).
- **Author:** Created and maintained by **Benedictus Reynaldo Hartanto** ([@benedictusrey](https://github.com/benedictusrey)).
