# DictIDEN Implementation Plan (Hardened v2)

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
> **Workspace Root:** `D:\GitHub Projects\DictIDEN` (all inputs, working/staging files, runtime data, and build outputs are contained inside this directory).

**Goal:** Build **DictIDEN**, an offline-first, open-source bidirectional Indonesian ↔ English desktop dictionary that supersedes Kamus 2.04 with up-to-date English & Bahasa Indonesia vocabularies, structured meanings, morphological + fuzzy lookup, a crisp Hallmark Almanac UI (Full + Compact modes, Light + derived Dark), opt-in dictionary updates, and a clean-room local Kamus2 `.dat` importer.

**Architecture:** **Tauri v2** (Rust) + two embedded **SQLite 3 + FTS5** databases: a read-only core lexicon (`dictiden-core.db`, optionally superseded by an atomically verified `core-override.db`) and a read-write `user.db` (custom words, community packs, local Kamus2 imports, history, bookmarks). Runtime data resolves `DICTIDEN_DATA_DIR` → local `data/` next to the workspace/executable when writable, falling back to `%APPDATA%\DictIDEN` only when installed in a read-only system directory (such as `Program Files`). A stdlib-only **Python 3 ETL pipeline** (`pipeline/`) deterministically builds the core lexicon inside `outputs/dictiden-core.db` from verified open-licensed sources. The UI is **Vanilla ES Modules + Vite + Hallmark Almanac CSS + `@fontsource/*` offline fonts**.

**Tech Stack:** Rust (`tauri` 2, `rusqlite` `bundled`, `serde`/`serde_json`, `sha2`, `flate2`, `reqwest` `rustls-tls` strictly for opt-in manual update button, `tauri-plugin-global-shortcut`, `tauri-plugin-single-instance`, `tauri-plugin-dialog`), Vite + Vanilla ESM + `@fontsource/{hanken-grotesk,newsreader,ibm-plex-mono}`, Node `--test` + `jsdom`, Python 3.13 stdlib.

---

## 1. Self-Contained Workspace Layout (`D:\GitHub Projects\DictIDEN`)

Every **Input**, **Working**, **Runtime Data**, and **Output** artifact lives inside `D:\GitHub Projects\DictIDEN\`:

| Directory | Purpose | Tracked in Git? |
|---|---|---|
| `inputs/raw/` | Downloaded open-source datasets (`.jsonl.gz`, `.tab`, `.txt`) | Ignored |
| `inputs/kamus2/` | Optional user-supplied local Kamus2 `.dat` copies for local import | Ignored |
| `inputs/packs/` | Optional user/community `.jsonl` / `.tsv` vocabulary packs | Ignored (except `community-packs/README.md` template) |
| `working/staging/` | Python ETL temporary staging/intermediate SQLite files | Ignored |
| `working/test-tmp/` | Temporary directories created by Rust/Python/Node test suites | Ignored |
| `working/logs/` | Vite / Hallmark `sloplint` / build verification logs | Ignored |
| `outputs/` | Compiled `outputs/dictiden-core.db`, `outputs/manifest.json` | `manifest.json` tracked; `.db` ignored or LFS |
| `outputs/exports/` | User-exported custom dictionaries (`*.jsonl`) | Ignored |
| `outputs/release/` | Packaged Windows binaries & installers copied from `src-tauri/target/release/` | Ignored |
| `data/` | Portable/dev runtime `user.db`, `settings.json`, `core-override.db` | Ignored |

---

## 2. Reverse-Engineering Findings (`C:\Program Files (x86)\Kamus2`)

### Observed Static Facts
- `Kamus2.exe` (76,288 B): Win32 PE32 binary written in Borland Delphi + KOL/MCK 2.80 by Ebta Setiawan (`Kamus 2.04`, 2006–2009, Freeware, `ebsoft.web.id`). Packed with UPX 3.03 (`NRV2B_LE32`, unpacked size 175,981 B); embeds Markus Oberhumer's **UCL 1.03** (`NRV2E_8`) decompressor.
- **Binary `.dat` container** (decoded byte-for-byte in memory):
  - Trailing 16-byte footer: `<u32 part1_len><u32 part2_len><u32 0><u32 magic>` (`0x412661fc` for En/Id, `0x41265cee` for Pr).
  - `part1` (`0..part1_len`): headwords; `part2` (`part1_len..part1_len+part2_len`): 1:1 line-aligned definitions (`\r\n`-delimited, Latin-1).
  - Each part begins with `<u32 uncompressed_len>`, followed by 1..N chunks of `<u32 compressed_len><UCL NRV2E_8 stream>`.
  - `DataEn.dat`: **41,894** EN→ID entries (`428,298` B keys / `1,882,611` B defs).
  - `DataId.dat`: **35,524** ID→EN entries (`338,945` B keys / `1,200,036` B defs).
  - `DataPr.dat`: **64,989** ID↔EN phrases (`1,256,298` B ID / `1,142,905` B EN).
- **Config & user files**: `Kamus2.ini` (15 keys: `ShowPhrase`, `ShowContain`, `WordsBefore`, `WordsAfter`, `MaxContainTexts`, `AlwaysOnTop`, `AutoRemAlpha`, `AlphaBlend`, `Skin`, `CompactMode`, `UseClipboard`, `Language`, `WordHistory`, `AutoCloseTime`, `HistoryFromRight`), `Kamus2en.dat`, `Kamus2id.dat`, `Kamus2phrase.dat` (`word=translation` lines), `History.txt`.
- **Unknowns**: Runtime behavior of `Kamus2.exe` was not executed; `Kamus2.chm` internal HTML pages were inventoried but not extracted (proprietary Freeware status inferred from `Kamus2.exe` strings `"Freeware"`, `"2006-2009 by Ebta Setiawan"`).

### Bugs & Limitations Identified → Fixed in DictIDEN
| # | Observed Kamus 2.04 Bug / Limit | DictIDEN Fix |
|---|---|---|
| 1 | **1,540 self-referential no-op entries** (`1,108` DataEn e.g. `abdication=abdication`, `147` DataId e.g. `berakal=berakal`, `285` DataPr) | Filter out `k.lower() == v.lower()` during import; backfill real definitions & translations from Wiktionary/WordNet |
| 2 | **Latin-1 / ANSI encoding corruption** (`suntáou(`, `Ü migrasi`, `a la, a la` mangled from `à la`) | Pure UTF-8 + Unicode NFC + diacritic-folding search key (`a la` matches `à la`) |
| 3 | **158 case-insensitive duplicate keys** (`12` En, `1` Id, `145` Pr) & spacing glitches (`berbinar - binar`) | Canonical key normalization + sense merging on ingest |
| 4 | **Crude morphology** (only 8 hardcoded EN plural rules `-ries..-men`; zero ID affix stripping) | Wiktionary `forms` lookup table + Sastrawi-validated Indonesian affix stemmer (`me-/ber-/ter-/di-/pe-/ke-/se-` + `-kan/-i/-an/-nya`) + English lemmatizer |
| 5 | **Wall-of-text definitions** with unexpanded abbreviations (`kb.`, `kkt.`, `kki.`, `ks.`, `kk.`) & no Bahasa Indonesia explanation or IPA | Structured senses, expanded bilingual POS labels, IPA, Bahasa Indonesia definitions (`idwiktionary` + `wn-ind-def.tab`), examples, synonyms/antonyms, register tags |
| 6 | **Unguarded clipboard polling** (`OpenClipboard` triggers on passwords/paragraphs/URLs) | Opt-in toggle (off by default), `GetClipboardSequenceNumber` check, max 64 chars / 4 words, skips URLs/paths/tokens/numbers, tray Pause button |
| 7 | **UAC-hostile storage & legacy UI** (writes `Kamus2.ini`/`History.txt` to `Program Files (x86)`, fixed bitmap skins, typos `"Short by name"`, `"Kamus -Options"`, no HiDPI) | Workspace `data/` (or `%APPDATA%\DictIDEN\` fallback when system-installed), vector HiDPI Almanac UI (light + derived dark), full keyboard workflow |
| 8 | **No typo tolerance** (`not found` on 1-char typos) | Trigram + Levenshtein "Did you mean?" fallback across dictionary + 105k ID / 37k EN wordlists |

---

## 3. Verified Open-Source Dataset Registry (`pipeline/sources.json`)

Every URL below was directly observed and verified via browser inspection:

| ID | Exact Verified Raw URL | Size | Contents | License | ETL Profile |
|---|---|---:|---|---|---|
| `idwiktionary` | `https://kaikki.org/dictionary/downloads/id/id-extract.jsonl.gz` | 2.8 MB | **47,410** ID words / **79,820** Bahasa Indonesia definitions, POS, examples, synonyms (updated ≥1×/wk) | CC-BY-SA / GFDL | `fast`, `full` |
| `wordnet_bahasa` | `https://raw.githubusercontent.com/open-language/wordnets/master/data/msa-wordnet-r24/wn-msa-all.tab` | 16.2 MB | EN↔ID synset lemmas (filtered strictly to `lang IN ('I','B')`, `goodness IN ('Y','O')`) | MIT | `fast`, `full` |
| `wordnet_id_def` | `https://raw.githubusercontent.com/open-language/wordnets/master/data/msa-wordnet-r24/wn-ind-def.tab` | 937 KB | **13,099** Bahasa Indonesia synset definitions (`ind:def`) | MIT | `fast`, `full` |
| `wordnet_en_30` | `https://raw.githubusercontent.com/open-language/wordnets/master/data/en-wordnet-3_0/{data,index}.{noun,verb,adj,adv}` | ~21 MB | Princeton WordNet **3.0** English glosses, examples, & synsets (matches `wn-msa` offsets!) | MIT / WordNet | `fast`, `full` |
| `sastrawi_roots` | `https://raw.githubusercontent.com/sastrawi/sastrawi/master/data/kata-dasar.txt` | 231 KB | **29,932** verified Indonesian *kata dasar* roots (powers stemmer accuracy) | MIT | `fast`, `full` |
| `wikidepia_id` | `https://raw.githubusercontent.com/Wikidepia/indonesian_datasets/master/dictionary/wordlist/data/wordlist.txt` | 1.15 MB | **105,225** Indonesian headwords (spellcheck / fuzzy suggestions) | CC-BY-SA | `fast`, `full` |
| `outparse_en` | `https://raw.githubusercontent.com/outparse/english-dictionary-dataset/main/txt/words.txt` | 369 KB | **37,277** English headwords (spellcheck + EN core filter) | CC0-1.0 | `fast`, `full` |
| `enwiktionary` | `https://kaikki.org/dictionary/raw-wiktextract-data.jsonl.gz` | 2.9 GB | **35,407** ID words w/ EN glosses, IPA, inflections, modern slang (`daring`, `gawai`, `gabut`, `baper`) + EN words w/ `id` translations & modern terms (`doomscroll`, `deepfake`) (updated ≥1×/wk) | CC-BY-SA / GFDL | `full` |

### Modern Vocabulary Spot-Check Proof (`kaikki.org`)
- Verified on `enwiktionary`: `daring` (ID adj, `/ˈdariŋ/`), `gawai` (ID noun, `/ˈɡawai̯/`, plural `gawai-gawai`), `gabut` (ID adj, `[ˈɡabʊt̪̚]`, synonym `gaji buta`), `baper` (ID adj, `[ˈba.pər]`), `doomscroll` (EN verb, `/ˈdumˌskɹoʊl/`), `deepfake` (EN noun & verb, RP/GA IPA + translations).
- Verified `idwiktionary` missed all four modern Indonesian spot-check words, making `enwiktionary` (`--profile full`) essential alongside `idwiktionary` + `wn-ind-def.tab` for complete modern + classic coverage.

### Explicitly Excluded from OSS Repo (with reasons)
- **Kamus 2.04 `DataEn/Id/Pr.dat`**: Proprietary Freeware (Ebta Setiawan, 2006–2009) — supported via **optional local importer** into `user.db` only.
- **Scraped KBBI repos** (`dyazincahya/KBBI-SQL-database`, `aryakdaniswara/kbbi-dataset-kbbi-v`): Badan Bahasa non-commercial copyright restriction (Indonesian Law No. 28 of 2014).
- **`nasalsabila/kamus-alay`**: Missing `LICENSE` file in repo — excluded from bundled core; users may import locally as a pack.
- **FreeDict**: No `eng-ind` / `ind-eng` dictionary exists.

> **Open-Source Dual Licensing:** DictIDEN source code = **MIT**; compiled `dictiden-core.db` & `pipeline/` output = **CC-BY-SA 4.0** with full attribution in `DATA_LICENSES.md`.

---

## 4. Hallmark Almanac Design Contract (App Screen Scope)

- **Stamp**: `/* Hallmark · shape: app screen · genre: editorial · theme: Almanac · posture: restrained · modes: light+dark · v2.0.0 */`
- **Light tokens (`tokens.css` `:root`)**: `--color-paper: oklch(84% 0.012 245)`, `--color-paper-2: oklch(81% 0.012 245)`, `--color-sheet: oklch(93.5% 0.008 245)`, `--color-ink: oklch(16% 0.020 245)`, `--color-ink-2: oklch(24% 0.018 245)`, `--color-muted: oklch(38% 0.016 245)`, `--color-rule: oklch(73% 0.013 240)`, `--color-rule-2: oklch(32% 0.018 240)`, `--color-accent: oklch(45% 0.180 350)`, `--color-accent-2: oklch(37% 0.160 350)`, `--color-accent-ink: oklch(97% 0.006 245)`, `--color-focus: oklch(46% 0.190 350)`, `--color-error: oklch(44% 0.180 25)`.
- **Derived Dark tokens (`[data-mode="dark"]` & `@media (prefers-color-scheme: dark)` — anchor hues `245` / `350` never move, shadows off, elevation steps lighter +3% L)**:
  - `--color-paper: oklch(15% 0.012 245)`, `--color-paper-2: oklch(18% 0.012 245)`, `--color-sheet: oklch(21% 0.011 245)`, `--color-ink: oklch(93% 0.008 245)`, `--color-ink-2: oklch(84% 0.010 245)`, `--color-muted: oklch(67% 0.012 245)`, `--color-rule: oklch(29% 0.013 240)`, `--color-rule-2: oklch(52% 0.015 240)`, `--color-accent: oklch(64% 0.155 350)`, `--color-accent-2: oklch(70% 0.150 350)`, `--color-accent-ink: oklch(15% 0.012 245)`, `--color-focus: oklch(66% 0.165 350)`, `--color-error: oklch(66% 0.155 25)`.
  - Pre-paint 4-line inline script reads persisted mode (`light` / `dark` / `system`) to prevent flash; `color-scheme: light dark` on `:root`.
- **Typography (bundled via `@fontsource/*`, 100% offline)**: `Hanken Grotesk` 500/600 (UI chrome, headwords), `Newsreader` 400/500/italic (definitions, examples, labels — never mono), `IBM Plex Mono` 400/500 (`tabular-nums` for IPA, entry counts, keyboard hints only).
- **8-State Control Contract & 4-State Data Regions**: Every interactive control implements all 8 states (`default`, `hover`, `:focus-visible` instant 2px ring, `active`, `disabled` 3-channel, `loading`, `error`, `success`) with constant `1px` input borders; every data region renders `loading` skeleton, `empty` (actionable: typo suggestions + 1-click *Add `<word>`*), `error` (cause + recovery button), and `full`.

### Layout Wireframes
```text
FULL MODE (default 880×620, min 640×460)
+-----------------------------------------------------------------------+
| [Auto | EN→ID | ID→EN]  [ Search word or phrase...      Ctrl+K ] [≡][⚙]|
+-----------------------+-----------------------------------------------+
| Neighbor Index (220px)|  makan   /ˈma.kan/               [ID→EN] [★][⧉]|
| --color-paper         |  =============================================| (2px rule-bar)
|  maka                 |  Verb (Kata kerja)                            |
|  makalah              |  1. to eat; to consume food                   |
| >makan           ●    |     "Saya makan nasi goreng."                 |
|  makanan              |  2. to wear away; to corrode                  |
|  makanya              |  ---------------------------------------------| (1px rule-hair)
|  makar                |  Arti (Bahasa Indonesia · Wiktionary)         |
|                       |  1. memasukkan makanan pokok ke dalam mulut   |
|  Recent (collapsible) |  ---------------------------------------------|
|  abacus               |  Forms: memakan · dimakan · termakan · makanan|
|  abadi                |  Phrases (3): makan siang = lunch ...         |
|                       |  Related (contains): rumah makan, meja makan  |
+-----------------------+-----------------------------------------------+
| Status bar: 82,410 entries · Clipboard: Off · Esc hides to tray       |
+-----------------------------------------------------------------------+

COMPACT MODE (440×240, always-on-top floating strip, double-click header to expand)
+---------------------------------------------------+
| [Auto] [ makan______________________ ] [⧉] [⤢] [×]|
+---------------------------------------------------+
| makan  /ˈma.kan/ · Verb                           |
| 1. to eat; to consume food                        |
| 2. to wear away; to corrode                       |
| ID: memasukkan makanan pokok ke dalam mulut...    |
| Phrases: makan siang = lunch · makan malam = dinner|
+---------------------------------------------------+
```

---

## Global Constraints
- **Self-contained workspace**: All inputs (`inputs/`), working/staging/temp (`working/`), portable/dev runtime data (`data/`), and outputs (`outputs/`) MUST stay inside `D:\GitHub Projects\DictIDEN\`. Fall back to `%APPDATA%\DictIDEN` only if the compiled executable is launched from a read-only system directory.
- **Offline-first**: Zero network calls at startup or during lookup; network is touched ONLY when the user explicitly clicks *Check for Updates* in Settings.
- **Data safety**: `dictiden-core.db` is strictly read-only; `user.db` uses WAL mode and atomic transactions; `core-override.db` swaps only after SHA-256 + `PRAGMA integrity_check`.
- **Hallmark Floor**: No literal hex/font outside `tokens.css`; no `transition: all`; `overflow-x: clip`; instant `:focus-visible`; `prefers-reduced-motion: reduce`; no eyebrows, tracked-caps labels, emoji icons, or nested cards.
- **Performance**: Lookup p95 `< 15 ms` on 100k+ entries; ETL streams `enwiktionary` line-by-line with `< 300 MB` RAM.

---

## Review Focus

Five concrete input classes / failure modes most likely to bite users (each pinned to an automated test):

1. **Modern & affixed Indonesian + inflected English queries** (`memakannya`, `diperbaiki`, `buku-buku`, `daring`, `gabut`, `running`, `went`): must resolve directly or via stemmer/forms with a `"Showing root: makan"` banner and never over-stem valid roots (`mengapa` must NOT strip `meng-` into `apa`). *(Pinned in Task 4)*
2. **Diacritics, messy punctuation, & sensitive clipboard contents** (`"  à la, "`, URLs, file paths, JWTs, multi-line text, 500-char paragraphs): search folds diacritics; clipboard monitor silently drops non-lexical/sensitive strings. *(Pinned in Tasks 4 & 6)*
3. **Corrupt Kamus2 `.dat` or truncated update download**: malformed UCL stream, decompression bomb claim, or SHA-256 mismatch must fail cleanly and leave `user.db` / active `core.db` untouched. *(Pinned in Tasks 2, 5, & 6)*
4. **Upgrade & schema-coexistence safety**: custom words, bookmarks, history, imported Kamus2 entries, and vocabulary packs live strictly in `user.db` and merge cleanly with `core.db` / `core-override.db` without duplicating senses. *(Pinned in Task 5)*
5. **Fast-typing race conditions, XSS-hostile definitions, & empty/error states**: out-of-order IPC responses never overwrite newer queries; dictionary strings containing `<script>`/`&` render as escaped text; missing `core.db` or unknown word renders actionable recovery + 1-click *Add Word*. *(Pinned in Task 7)*

---

## 5. Planned File Structure (`D:\GitHub Projects\DictIDEN\`)

```text
DictIDEN/
├── Workflow_Plan.md                # This implementation plan
├── LICENSE                         # MIT (code)
├── DATA_LICENSES.md                # CC-BY-SA 4.0 / GFDL / MIT / CC0 dataset attributions
├── README.md
├── CONTRIBUTING.md
├── .gitignore
├── package.json                    # Vite + @fontsource/* + jsdom + Tauri CLI
├── vite.config.js
├── inputs/
│   ├── raw/                        # Downloaded open-source dumps (gitignored)
│   ├── kamus2/                     # Optional local Kamus2 .dat copies (gitignored)
│   └── packs/                      # Optional local vocab packs (gitignored)
├── working/
│   ├── staging/                    # Python ETL staging temp dir (gitignored)
│   ├── test-tmp/                   # Automated test temp dirs (gitignored)
│   └── logs/                       # Build / sloplint logs (gitignored)
├── outputs/
│   ├── dictiden-core.db            # Compiled core DB (copied to src-tauri/resources/)
│   ├── manifest.json               # Build counts, SHA-256, dataset provenance
│   ├── exports/                    # Exported user lexicons (gitignored)
│   └── release/                    # Built Windows binaries/installers (gitignored)
├── data/                           # Portable/dev runtime user.db, settings.json, core-override.db (gitignored)
├── community-packs/
│   └── README.md                   # JSONL vocabulary pack format for OSS contributors
├── pipeline/
│   ├── schema.sql                  # Canonical core.db SQLite + FTS5 schema
│   ├── sources.json                # Pinned dataset URLs, licenses, filters
│   ├── build_dataset.py            # Reproducible stdlib Python ETL pipeline
│   ├── import_kamus2.py            # Standalone Python UCL NRV2E_8 decoder (cross-checks Rust)
│   └── tests/
│       └── test_pipeline.py        # Unit + fixture ETL tests
├── frontend/
│   ├── index.html
│   ├── styles/
│   │   ├── tokens.css              # Hallmark Almanac stamp + light/dark OKLCH tokens + @fontsource
│   │   ├── base.css                # Reset, focus-visible, reduced-motion, scrollbars
│   │   └── app.css                 # Full mode, compact mode, dialogs, 8-state controls
│   ├── src/
│   │   ├── api.js                  # Tauri IPC bridge + deterministic mockApi for standalone Vite/tests
│   │   ├── main.js                 # App bootstrap, keyboard shortcuts, double-click compact toggle
│   │   ├── state.js                # Pure state store + monotonic requestSeq guard
│   │   ├── render.js               # Lexicon sheet, neighbor list, phrases, 4 data states
│   │   ├── dialogs.js              # Add/Edit word, Settings, Vocabulary Data & Kamus2 importer
│   │   └── icons.js                # Crisp inline 16px SVG icons (no emoji)
│   └── tests/
│       ├── state.test.js           # Sequence guard, direction switching, history
│       └── render.test.js          # 4 states, XSS escaping, Add Word CTA (jsdom)
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── build.rs
    ├── icons/                      # DictIDEN vector-rendered app & tray icons
    ├── resources/
    │   └── dictiden-core.db        # Synced copy of outputs/dictiden-core.db for bundling
    └── src/
        ├── main.rs                 # Entry point
        ├── lib.rs                  # Tauri setup, data dir resolution, tray, commands, state
        ├── db.rs                   # core.db (RO) + user.db (RW) initialization & migrations
        ├── search.rs               # Lookup, Auto-detect, morphology, FTS5, fuzzy suggestions
        ├── morphology.rs           # Sastrawi-validated ID stemmer + EN lemmatizer
        ├── kamus2_import.rs        # Clean-room UCL NRV2E_8 decoder + Kamus2 sanitizer
        ├── user_store.rs           # Custom words, vocab packs, history, bookmarks, settings
        ├── clipboard.rs            # Guarded clipboard monitor + privacy filter
        └── updater.rs              # Opt-in SHA-256 + integrity_check core-override updater
```

---

## 6. Implementation Tasks

### Task 1: Repository Scaffold, Legal Files, and Dual-SQLite Schema
**Files:**
- Create: `LICENSE` (MIT), `DATA_LICENSES.md`, `.gitignore`, `package.json`, `vite.config.js`, `pipeline/schema.sql`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/build.rs`, `src-tauri/src/db.rs`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`
- Directories: `inputs/raw/`, `inputs/kamus2/`, `inputs/packs/`, `working/staging/`, `working/test-tmp/`, `working/logs/`, `outputs/exports/`, `outputs/release/`, `data/`
- Test: `src-tauri/src/db.rs` (`#[cfg(test)]`)

**Interfaces:**
- `pipeline/schema.sql`: `entries(id, headword, headword_norm, lang, ipa, etymology, source)`, `senses(id, entry_id, sense_order, pos, target_lang, definition, examples_json, synonyms_json, antonyms_json, tags_json)`, `forms(form_norm, entry_id, form_label)`, `phrases(id, text_id, text_en, norm_id, norm_en, source)`, `spell_lexicon(word_norm, lang, is_root INTEGER NOT NULL DEFAULT 0)`, `entries_fts`, `phrases_fts`, `meta(key, value)`.
- `src-tauri/src/db.rs`:
  - `pub struct DbHandles { pub core: Mutex<Connection>, pub user: Mutex<Connection>, pub core_path: Mutex<PathBuf> }`
  - `pub fn resolve_data_dir(app_data_fallback: &Path) -> PathBuf` (checks `DICTIDEN_DATA_DIR`, then `<workspace_or_exe_dir>/data` if writable, else `app_data_fallback`)
  - `pub fn init_user_db(conn: &Connection) -> rusqlite::Result<()>` (`user_entries`, `user_phrases`, `history`, `bookmarks`, `imported_entries`, `imported_phrases`, `imported_fts`)
  - `pub fn open_databases(bundled_core: &Path, override_core: &Path, user_path: &Path) -> Result<DbHandles, String>`
  - `pub fn reload_core_db(handles: &DbHandles, new_core: &Path) -> Result<(), String>`

- [ ] **Step 1: Initialize git repo, `.gitignore` (ignoring `inputs/raw/`, `inputs/kamus2/`, `inputs/packs/`, `working/`, `outputs/release/`, `outputs/exports/`, `outputs/*.db`, `data/`, `node_modules/`, `src-tauri/target/`, `src-tauri/resources/*.db`), `LICENSE`, `DATA_LICENSES.md`, `package.json`, `vite.config.js`, `Cargo.toml`, `tauri.conf.json`**
- [ ] **Step 2: Write `pipeline/schema.sql` and failing tests in `src-tauri/src/db.rs`**
  - `test_open_databases_readonly_core_and_wal_user` (uses temp dir inside `working/test-tmp/`)
  - `test_open_databases_falls_back_when_override_corrupt`
  - `test_resolve_data_dir_prefers_local_data_when_writable`
- [ ] **Step 3: Run `cargo test --manifest-path src-tauri/Cargo.toml db::tests` (expect FAIL)**
- [ ] **Step 4: Implement `src-tauri/src/db.rs` and minimal `lib.rs`/`main.rs`**
- [ ] **Step 5: Verify tests PASS and commit** (`chore: scaffold DictIDEN Tauri v2 project and dual SQLite schema`)

---

### Task 2: Clean-Room Kamus2 UCL `NRV2E_8` Decoder & Sanitizer
**Files:**
- Create: `src-tauri/src/kamus2_import.rs`, `pipeline/import_kamus2.py`
- Test: `src-tauri/src/kamus2_import.rs` (`#[cfg(test)]`)

**Interfaces:**
- `pub fn ucl_nrv2e_8_decompress(src: &[u8], max_out: usize) -> Result<Vec<u8>, String>` (hard cap `max_out <= 16 MiB` prevents decompression bombs)
- `pub fn decode_kamus2_dat(bytes: &[u8]) -> Result<Vec<(String, String)>, String>`
- `pub fn sanitize_kamus2_pairs(pairs: Vec<(String, String)>, lang: &str) -> (Vec<SanitizedEntry>, ImportStats)`
- `pub fn parse_kamus2_user_file(text: &str) -> Vec<(String, String)>`

- [ ] **Step 1: Write failing tests in `src-tauri/src/kamus2_import.rs`**
  - `test_nrv2e_decompress_valid_stream`
  - `test_decode_rejects_truncated_footer_and_bomb_header` *(Review Focus #3)*
  - `test_sanitizer_filters_self_ref_repairs_latin1_and_expands_pos` (`kb.`→`noun`, `kkt.`/`kki.`→`verb`, `ks.`→`adjective`, `kk.`→`adverb`)
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml kamus2_import` (expect FAIL)**
- [ ] **Step 3: Implement `src-tauri/src/kamus2_import.rs` and mirror in `pipeline/import_kamus2.py`**
- [ ] **Step 4: Run Rust tests + local verification `python pipeline/import_kamus2.py --verify "C:\Program Files (x86)\Kamus2"`**
  Expected: Rust tests PASS; `DataEn.dat` decodes 41,894 raw pairs, drops 1,108 self-refs, merges 12 dups.
- [ ] **Step 5: Commit** (`feat: add clean-room Kamus2 UCL NRV2E decoder and sanitizer`)

---

### Task 3: Reproducible Open-Source ETL Pipeline (`pipeline/build_dataset.py`)
**Files:**
- Create: `pipeline/sources.json`, `pipeline/build_dataset.py`, `pipeline/tests/test_pipeline.py`, `.github/workflows/dataset-release.yml`
- Outputs inside workspace: `inputs/raw/*`, `working/staging/*`, `outputs/dictiden-core.db`, `outputs/manifest.json`, `src-tauri/resources/dictiden-core.db`

**Interfaces:**
- Consumes: `pipeline/schema.sql`, verified URLs in `pipeline/sources.json`
- Produces CLI: `python pipeline/build_dataset.py --profile [fast|full] [--raw-dir inputs/raw] [--work-dir working/staging] [--out outputs/dictiden-core.db] [--sync-resource src-tauri/resources/dictiden-core.db] [--fixtures-dir ...]`
- Produces JSON manifest (`outputs/manifest.json`): `{ schema_version, build_date, profile, sha256, counts: { entries_en, entries_id, senses_id_mono, phrases, forms, spell_lexicon }, sources: [...] }`
- Key functions: `normalize_key`, `ingest_idwiktionary`, `ingest_wordnet_30_and_bahasa`, `ingest_enwiktionary_stream`, `ingest_wordlists_and_roots`, `finalize_db`.

- [ ] **Step 1: Write failing `pipeline/tests/test_pipeline.py` using inline synthetic fixtures (temp files in `working/test-tmp/`)**
  - `test_normalize_key_folds_diacritics_and_spaces`
  - `test_merges_idwiktionary_enwiktionary_and_wn_ind_def`: verifies `"makan"` holds EN translations, Bahasa Indonesia meanings, IPA, inflections (`memakan`), and modern slang `"gabut"` keeps `tags=["colloquial"]`.
  - `test_wordnet_30_alignment_and_quality_filter`: verifies `en-wordnet-3_0` offsets join `wn-msa-all.tab` (`I`/`B` + `Y`/`O` only) and `wn-ind-def.tab`, excluding `M`/`L`/`X`.
  - `test_sastrawi_roots_marked_is_root_1`: verifies `kata-dasar.txt` populates `spell_lexicon.is_root = 1`.
- [ ] **Step 2: Run `python -m unittest pipeline/tests/test_pipeline.py` (expect FAIL)**
- [ ] **Step 3: Implement `pipeline/sources.json`, `pipeline/build_dataset.py`, and `.github/workflows/dataset-release.yml`**
  - Stream `raw-wiktextract-data.jsonl.gz` via `gzip.open` line-by-line (never load whole file in RAM); write staging work strictly inside `working/staging/`; copy final validated DB to `outputs/dictiden-core.db` and `src-tauri/resources/dictiden-core.db`.
- [ ] **Step 4: Run `python -m unittest pipeline/tests/test_pipeline.py` (PASS), then run ETL (`--profile fast` or `--profile full` per user choice) and inspect `outputs/manifest.json`**
- [ ] **Step 5: Commit pipeline, tests, workflow, and manifest** (`feat: add two-profile open-source dictionary ETL pipeline`)

---

### Task 4: Bilingual Search, Sastrawi-Validated Morphology, Auto-Detect, & Fuzzy Engine
**Files:**
- Create: `src-tauri/src/morphology.rs`, `src-tauri/src/search.rs`
- Test: `src-tauri/src/morphology.rs` (`#[cfg(test)]`), `src-tauri/src/search.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `DbHandles` (Task 1)
- Produces `morphology.rs`:
  - `pub fn normalize_query(raw: &str, strip_edge_punct: bool) -> String`
  - `pub fn indonesian_stem_candidates(word: &str) -> Vec<String>`
  - `pub fn english_lemma_candidates(word: &str) -> Vec<String>`
- Produces `search.rs`:
  - `pub enum Direction { Auto, EnToId, IdToEn }`
  - `pub fn search(db: &DbHandles, query: &str, dir: Direction, opts: &SearchOptions) -> Result<SearchResponse, String>`
  - `pub fn get_entry_by_id(db: &DbHandles, id: i64, origin: &str) -> Result<Option<EntryDetail>, String>`

- [ ] **Step 1: Write failing Rust tests in `morphology.rs` and `search.rs`**
  - `test_indonesian_stemmer_affixes_and_no_overstem`: `memakannya`→`makan`, `penulisan`→`tulis`, `diperbaiki`→`baik`, `buku-buku`→`buku`, and root `mengapa` stays `mengapa` when `is_root=1` *(Review Focus #1)*
  - `test_english_lemmatizer_and_irregular_forms`: `running`→`run`, `cities`→`city`, `went`→`go` via `forms` table *(Review Focus #1)*
  - `test_diacritic_folding_and_edge_punct`: `"  à la, "` → `"a la"` *(Review Focus #2)*
  - `test_auto_direction_neighbors_phrases_contains_and_fuzzy`: verifies `WordsBefore`/`WordsAfter`, `ShowPhrase`, `ShowContain`, user override priority, and Levenshtein suggestions on typos.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml morphology search` (expect FAIL)**
- [ ] **Step 3: Implement `src-tauri/src/morphology.rs` and `src-tauri/src/search.rs`**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml` (expect PASS)**
- [ ] **Step 5: Commit** (`feat: implement bilingual search, morphology stemmers, and fuzzy suggestions`)

---

### Task 5: User Store, Custom Lexicon Export/Import, Vocabulary Packs, & Transactional Kamus2 Importer
**Files:**
- Create: `src-tauri/src/user_store.rs`
- Test: `src-tauri/src/user_store.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `DbHandles` (Task 1), `kamus2_import` (Task 2)
- Produces:
  - `AppSettings` (atomic JSON save/load in `<data_dir>/settings.json`; defaults: `theme: "system"`, `direction: "auto"`, `clipboard_monitor: false`, `words_before: 2`, `words_after: 8`, `max_contains: 10`, `max_history: 30`, `show_id_monolingual: true`, `update_manifest_url: ""`)
  - Custom word CRUD (`upsert_custom_word`, `delete_custom_word`, `list_custom_words`) + `export_custom_words_jsonl` (defaults to `outputs/exports/`)
  - **Vocabulary Pack Importer**: `import_vocab_pack(db, path)` supporting `.jsonl` and `.tsv` inside one SQLite transaction
  - `import_kamus2_directory(db, dir)` (transactional — full rollback on any corrupt file)
  - History (`record_history`, `get_history(sort_alpha)`, `clear_history`) & Bookmarks (`toggle_bookmark`, `list_bookmarks`)

- [ ] **Step 1: Write failing tests in `src-tauri/src/user_store.rs`**
  - `test_settings_atomic_roundtrip`
  - `test_custom_words_export_and_pack_import_roundtrip` *(Review Focus #4)*
  - `test_kamus2_import_rolls_back_on_corrupt_dat` *(Review Focus #3 & #4)*
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml user_store` (expect FAIL)**
- [ ] **Step 3: Implement `src-tauri/src/user_store.rs`**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml user_store` (expect PASS)**
- [ ] **Step 5: Commit** (`feat: add user store, vocab pack import/export, and transactional Kamus2 importer`)

---

### Task 6: Tauri Shell, System Tray, Compact Mode, Guarded Clipboard Monitor, & Opt-In Dataset Updater
**Files:**
- Create: `src-tauri/src/clipboard.rs`, `src-tauri/src/updater.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`
- Test: `src-tauri/src/clipboard.rs` (`#[cfg(test)]`), `src-tauri/src/updater.rs` (`#[cfg(test)]`)

**Interfaces:**
- `clipboard.rs`: `pub fn filter_clipboard_candidate(raw: &str, strip_non_alnum: bool) -> Option<String>` + Win32 `GetClipboardSequenceNumber` background watcher (active only when `clipboard_monitor == true`)
- `updater.rs`:
  - `pub fn verify_and_stage_core_db(gz_bytes: &[u8], expected_sha256: &str, dest_override: &Path) -> Result<String, String>` (gunzips to `.tmp` inside `<data_dir>`, verifies SHA-256, runs `PRAGMA integrity_check` + checks required tables, then atomically renames to `core-override.db`)
  - `check_dataset_update(manifest_url, current_build_date)` & `apply_dataset_update(...)` (strictly user-initiated IPC commands)
- `lib.rs`: registers all IPC commands, system tray menu, single-instance lock, and `Ctrl+Alt+D` global shortcut.

- [ ] **Step 1: Write failing tests in `clipboard.rs` and `updater.rs`**
  - `test_clipboard_filter_accepts_words_rejects_urls_tokens_paragraphs` *(Review Focus #2)*
  - `test_updater_rejects_bad_sha256_and_corrupt_sqlite_without_touching_existing` *(Review Focus #3)*
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml clipboard updater` (expect FAIL)**
- [ ] **Step 3: Implement `clipboard.rs`, `updater.rs`, and wire `lib.rs`**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml` and `cargo check --manifest-path src-tauri/Cargo.toml` (expect PASS)**
- [ ] **Step 5: Commit** (`feat: add Tauri tray, compact mode, guarded clipboard monitor, and verified dataset updater`)

---

### Task 7: Hallmark Almanac Frontend (Full Mode, Compact Mode, Light/Dark, Dialogs, & Sloplint)
**Files:**
- Create: `frontend/index.html`, `frontend/styles/tokens.css`, `frontend/styles/base.css`, `frontend/styles/app.css`, `frontend/src/icons.js`, `frontend/src/api.js`, `frontend/src/state.js`, `frontend/src/render.js`, `frontend/src/dialogs.js`, `frontend/src/main.js`
- Test: `frontend/tests/state.test.js`, `frontend/tests/render.test.js`

**Interfaces:**
- Consumes: Tauri IPC commands via `frontend/src/api.js` (auto-falls back to deterministic `mockApi` in plain Vite browser mode)
- Produces:
  - `tokens.css` with Hallmark stamp, `@fontsource` imports (offline `.woff2`), OKLCH Almanac light + derived `[data-mode="dark"]` + `@media (prefers-color-scheme: dark)`
  - `state.js`: monotonic `requestSeq` race guard *(Review Focus #5)*
  - `render.js`: safe DOM construction (`textContent` only — zero `innerHTML` on dictionary data), all 4 data states (`loading`, `empty` with typo suggestions + 1-click *Add `<word>`*, `error`, `full`), `"Showing root: <word>"` banner, register badges (`colloquial`, `slang`, `formal`), Compact Mode view
  - `dialogs.js`: native `<dialog>` sheets for Add/Edit Word, Settings (Theme `Light/Dark/System`, Opacity, Always-on-top, Clipboard, WordsBefore/After, MaxContains, MaxHistory, Global Shortcut), and **Vocabulary Data** (source counts, *Check for Updates*, *Import Pack*, *Import Kamus2*, *Export My Dictionary* to `outputs/exports/`).

- [ ] **Step 1: Write failing tests in `frontend/tests/state.test.js` and `frontend/tests/render.test.js`**
  - `test_stale_search_response_ignored` *(Review Focus #5)*
  - `test_renders_four_states_add_word_cta_and_escapes_html` *(Review Focus #5)*
- [ ] **Step 2: Run `node --test frontend/tests/state.test.js frontend/tests/render.test.js` (expect FAIL)**
- [ ] **Step 3: Install Vite + `@fontsource/{hanken-grotesk,newsreader,ibm-plex-mono}` + `jsdom` and build `frontend/`**
- [ ] **Step 4: Run `node --test frontend/tests/*.test.js` (PASS) and Hallmark `sloplint` sweep**
  ```powershell
  node "C:\Users\Benedictus\.gemini\config\plugins\hallmark\skills\hallmark\scripts\sloplint.mjs" frontend/index.html frontend/styles/tokens.css frontend/styles/base.css frontend/styles/app.css --scope app --genre editorial
  ```
- [ ] **Step 5: Commit** (`feat: build Hallmark Almanac desktop UI with Full/Compact and Light/Dark modes`)

---

### Task 8: Brand Icons, Open-Source Docs, Full Verification, & Workspace Release Output
**Files:**
- Create: `README.md`, `CONTRIBUTING.md`, `community-packs/README.md`, `src-tauri/icons/*`
- Output: `outputs/release/DictIDEN.exe` (+ installer artifacts copied from `src-tauri/target/release/`)

- [ ] **Step 1: Generate crisp geometric DictIDEN icon set (`icon.ico`, `icon.png`, tray icon)**
- [ ] **Step 2: Write `README.md`, `CONTRIBUTING.md`, and `community-packs/README.md`**
- [ ] **Step 3: Run complete end-to-end verification & copy release artifacts to `outputs/release/`**
  1. `python -m unittest pipeline/tests/test_pipeline.py` → PASS
  2. `node --test frontend/tests/*.test.js` → PASS
  3. `cargo test --manifest-path src-tauri/Cargo.toml` → PASS
  4. `npm run tauri build` → copy built binary & installer into `D:\GitHub Projects\DictIDEN\outputs\release\`
  5. Verify modern-word lookup (`daring`, `gawai`, `gabut`, `baper`, `doomscroll`, `deepfake`), stemmed lookup (`memakannya`), Compact Mode toggle, tray hide/show, and local Kamus2 import into `data/user.db`.
- [ ] **Step 4: Commit** (`docs: add README, CONTRIBUTING, community pack template, and brand icons`)

---

## Ponytail Notes (What We Skipped & Key Risks)
- **Skipped intentionally (YAGNI):** Cloud LLM/translation APIs (breaks offline speed & privacy), 20.4 GB audio archives (IPA shown offline), 19 legacy WinXP bitmap skins, and React/Tailwind/Electron.
- **Risks to note before execution:**
  1. `--profile full` downloads the **2.9 GB** `raw-wiktextract-data.jsonl.gz` into `D:\GitHub Projects\DictIDEN\inputs\raw\` once. We can build and verify the entire app rapidly using `--profile fast` (~42 MB), then run `--profile full` for the final modern-vocabulary `outputs/dictiden-core.db`.
  2. `puppeteer-core` is not globally installed, so Hallmark `sloplint` runs its static tier out of the box unless `puppeteer-core` is added to devDependencies.
