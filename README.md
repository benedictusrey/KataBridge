<p align="center">
  <img src="docs/assets/katabridge-icon.png" alt="KataBridge open-book bridge icon" width="108" height="108" />
</p>

<h1 align="center">KataBridge</h1>

<p align="center">
  <strong>Offline-first Indonesian &#8596; English desktop dictionary paired with KBBI Edisi VI definitions</strong><br/>
  Built with <a href="https://tauri.app">Tauri v2</a>, Rust, SQLite full-text search (FTS5), and Sastrawi Indonesian stemming
</p>

<p align="center">
  <img alt="Platforms Windows macOS and Linux" src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-1D2430?style=flat-square" />
  <img alt="Built with Rust and Tauri v2" src="https://img.shields.io/badge/engine-Rust%20%2B%20Tauri%20v2-1D2430?style=flat-square" />
  <img alt="489K plus Entries and KBBI VI" src="https://img.shields.io/badge/corpus-489K%2B%20Entries%20%C2%B7%20KBBI%20VI-B3266B?style=flat-square" />
  <img alt="Sub-millisecond SQLite FTS5" src="https://img.shields.io/badge/lookup-Sub--ms%20FTS5-1D2430?style=flat-square" />
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-1D2430?style=flat-square" />
  <a href="https://github.com/benedictusrey"><img alt="Author benedictusrey" src="https://img.shields.io/badge/author-%40benedictusrey-141920?style=flat-square&amp;logo=github" /></a>
  <a href="https://buymeacoffee.com/benedictusrey"><img src="https://img.shields.io/badge/Sponsor-Buy%20Me%20a%20Coffee-2b3140?style=flat-square&logo=githubsponsors&logoColor=ea4aaa" alt="Sponsor on Buy Me a Coffee" /></a>
</p>

<p align="center">
  <img src="docs/assets/katabridge-hero.jpg" alt="KataBridge Hero Banner showing Dark and Light Almanac desktop windows with English and Indonesian dictionary entries" width="100%" />
</p>

---

## Why KataBridge

Most dictionary tools either need an active internet connection, slow down inside multi-tab browsers, or give bare glosses without explaining how a word works in Bahasa Indonesia. **KataBridge** runs natively on Windows 10/11 with the entire bilingual lexicon and **Kamus Besar Bahasa Indonesia (KBBI Edisi VI)** stored locally for sub-millisecond (`0.79 ms` p95 on release benchmark queries) lookups and zero startup network calls. Its read-only core database stays separate from your personal `user.db`, so custom words, bookmarks, history, and imported packs survive core updates untouched.

<p align="center">
  <img src="docs/assets/katabridge-signature.jpg" alt="KataBridge Signature Banner illustrating Indonesian KBBI VI dictionary pages bridging across to English typography and the Compact lookup bar" width="100%" />
</p>

---

## Quick Start

1. **Download for Your OS:** Grab the Windows installer/portable archive, macOS Universal `.dmg`, or Linux `.AppImage`/`.deb`/`.rpm` from [GitHub Releases](https://github.com/benedictusrey/KataBridge/releases) (or run a local build from `outputs/release/KataBridge.exe`).
2. **Look Up Anywhere:** Copy a short word or phrase while working (clipboard watch is enabled by default), press `Ctrl+Alt+D` from any app, or type directly into the search bar.
3. **Switch Modes Anytime:** Press `Ctrl+Shift+M` to toggle between the full two-pane reading workbench (`1040×700`) and the pinned always-on-top Compact lookup bar (`500×400`).

---

## Core Capabilities

<p align="center">
  <img src="docs/assets/katabridge-features.jpg" alt="KataBridge Four-Column Features Banner highlighting 489K entries, SQLite FTS5 and Sastrawi morphology, Compact 500x400 mode, and Smart Settings" width="100%" />
</p>

1. **490K+ Bilingual Entries paired with KBBI Edisi VI**
   Includes **490,727** entries (`247,611` English / `243,116` Indonesian), **1,038,969** senses, **238,286** KBBI Edisi VI (`6.2.0`) definitions, **34,022** bilingual phrases, and **433,931** inflected forms. Looking up an English term displays Indonesian translations, authoritative **KBBI VI** explanations (`Penjelasan Bahasa Indonesia`), and separated English definitions on one printed sheet.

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

## Downloads & Supported Platforms

Pre-built installers, portable archives, and `SHA256SUMS.txt` manifests are published on [GitHub Releases](https://github.com/benedictusrey/KataBridge/releases) (Windows packages are also staged locally in `outputs/release/` after `npx tauri build`):

| Platform | Package Type | Artifact | Install & Runtime Notes |
| --- | --- | --- | --- |
| **Windows 10 / 11 (x64)** | Installer (Recommended) | `KataBridge_1.1.0_x64-setup.exe` | NSIS setup; installs per-user with Start Menu icons & uninstaller |
| **Windows 10 / 11 (x64)** | MSI Installer | `KataBridge_1.1.0_x64_en-US.msi` | WiX installer for standard Windows deployment |
| **Windows 10 / 11 (x64)** | Portable ZIP | `KataBridge_1.1.0_x64_portable.zip` | Unzip and run `KataBridge.exe` directly with local `resources/katabridge-core.db` (`202.08 MiB` uncompressed) |
| **macOS 10.15+ (Universal)** | Disk Image | `KataBridge_1.1.0_universal.dmg` | Supports both Apple Silicon (`arm64`) & Intel (`x86_64`); first run on unsigned builds: **right-click → Open** |
| **macOS 10.15+ (Universal)** | App Archive | `KataBridge_1.1.0_universal.app.tar.gz` | Direct `.app` tarball; user data stores under `~/Library/Application Support` |
| **Linux (Universal, x64)** | AppImage | `KataBridge_1.1.0_amd64.AppImage` | Portable distro-agnostic bundle (`chmod +x` then run) |
| **Linux (Debian / Ubuntu)** | `.deb` Package | `KataBridge_1.1.0_amd64.deb` | `sudo apt install ./KataBridge_1.1.0_amd64.deb` |
| **Linux (Fedora / RHEL)** | `.rpm` Package | `KataBridge-1.1.0-1.x86_64.rpm` | `sudo dnf install ./KataBridge-1.1.0-1.x86_64.rpm` |

> Why are Windows/macOS/Linux installers smaller than the `202.08 MiB` core SQLite file? Installer formats compress repetitive FTS5 index pages during packaging and unpack `katabridge-core.db` on install. Note: automatic Win32 clipboard monitoring is currently Windows-only; macOS and Linux builds launch with full search, shortcuts, tray, themes, and custom packs.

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
# 1. Build the compacted core dictionary (490K+ entries) & sync src-tauri/resources/katabridge-core.db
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
- **Software & Corpus Licenses:** Application and pipeline source code is licensed under the [MIT License](LICENSE). The default compiled core corpus combines open-source Wiktionary, Wordnet Bahasa, Princeton WordNet 3.0, Sastrawi, Wikidepia, and Outparse datasets with the **KBBI Edisi VI** reference corpus (Badan Pengembangan dan Pembinaan Bahasa, Kemendikdasmen RI). For strictly OSI/CC-BY-SA-only distribution, rebuild with `--no-kbbi`; see [docs/DATA_LICENSES.md](docs/DATA_LICENSES.md) and [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md).
- **Author:** Created and maintained by **Benedictus Reynaldo Hartanto** ([@benedictusrey](https://github.com/benedictusrey)).
