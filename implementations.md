# KataBridge — Implementation Reference

Comprehensive technical documentation of **KataBridge** (`Repository root`), an offline-first Indonesian ↔ English desktop dictionary built with Tauri v2, Rust, SQLite 3 (FTS5), and a bundled Hallmark Almanac frontend.

---

## 1. Architecture & Design Principles

- **Offline-first & self-contained:** Zero network calls at startup or lookup. All lexical databases, FTS5 indexes, stemmer lexicons, and bundled web fonts (`Hanken Grotesk`, `Newsreader`, `IBM Plex Mono`) are shipped locally inside the application.
- **Portable workspace layout:**
  - `inputs/raw/` — Cached downloaded raw open-source corpora and JSONL datasets.
  - `working/` — Intermediate SQLite staging (`working/staging/build.db`) and test scratch directories.
  - `data/` — Runtime writable user directory (`user.db`, `settings.json`, `core-override.db`) when launched from a writable workspace/app folder; falls back to `%APPDATA%\KataBridge` when installed in read-only directories such as `Program Files`, or honors `KATABRIDGE_DATA_DIR`.
  - `outputs/` & `outputs/release/` — Compiled `katabridge-core.db`, `manifest.json`, Windows binary (`KataBridge.exe`), and installers (`.exe` NSIS, `.msi` WiX).
- **Split storage model:** An immutable, read-only **core database** (`katabridge-core.db` or downloaded `core-override.db`) paired with a read-write WAL **user database** (`user.db`) for personal words, imported `.jsonl`/`.tsv` vocabulary packs, search history, and bookmarks. User customizations survive core database upgrades cleanly.
- **Sub-millisecond steady-state lookups:** Prepared statement caching, readonly memory-mapped SQLite I/O (`mmap_size`, `cache_size`, `temp_store = MEMORY`), bounded Levenshtein fuzzy matching, and prefix-pruned suggestion queries.

---

## 2. Repository Layout

```text
Repository root\
├── .github/workflows/dataset-release.yml   # Automated corpus build & release workflow
├── community-packs/
│   ├── modern-id-en-slang.jsonl            # 161 curated EN/ID modern, slang, tech & everyday entries
│   └── README.md                           # Schema & contribution format for community packs
├── docs/
│   ├── CONTRIBUTING.md                     # Setup, tests, vocabulary pack rules & clean-room policy
│   └── DATA_LICENSES.md                    # Dual licensing & upstream dataset attributions
├── frontend/
│   ├── README.md                           # Folder overview
│   ├── index.html                          # Shell HTML with early FOUC-free theme script
│   ├── src/
│   │   ├── api.js                          # Tauri IPC bridge + offline deterministic createMockApi()
│   │   ├── dialogs.js                      # Custom Word, Settings, and Data/Updates <dialog> modals
│   │   ├── icons.js                        # 16x16 inline SVG icon factory (DOM-created, zero innerHTML)
│   │   ├── main.js                         # Bootstrap, debounced search, hotkeys, copy toast, Tauri events
│   │   ├── render.js                       # Toolbar, Index/Recent/Saved rail, Printed Sheet, KBBI VI plate
│   │   └── state.js                        # Store with monotonic requestSeq race-condition guards
│   ├── styles/
│   │   ├── tokens.css                      # OKLCH light/dark tokens + color-scheme parity
│   │   ├── base.css                        # Reset, focus-visible, accent caret, thin scrollbars
│   │   └── app.css                         # Almanac workbench, Compact Mode, dialog & plate styles
│   └── tests/
│       ├── render.test.js                  # 9 JSDOM + CSS computed-style & XSS regression tests
│       └── state.test.js                   # 6 store, race-guard, history/bookmark & mock API tests
├── outputs/
│   ├── katabridge-core.db                    # Compiled full SQLite core lexicon (288.33 MB)
│   ├── manifest.json                       # SHA-256, build timestamp, counts, and source metadata
│   └── release/                            # Ready-to-ship EXE, NSIS setup, MSI installer & DB copy
├── pipeline/
│   ├── README.md                           # Folder overview
│   ├── build_dataset.py                    # Reproducible stdlib-only Python ETL pipeline
│   ├── schema.sql                          # Compacted SQLite schema + FTS5 definitions
│   ├── sources.json                        # Source registry across fast and full build profiles
│   └── tests/test_pipeline.py              # 13 ETL unit & end-to-end integration tests
├── src-tauri/
│   ├── README.md                           # Folder overview
│   ├── capabilities/default.json           # Tauri v2 capability permissions
│   ├── icons/                              # Windows .ico and PNG icons (32, 128, @2x)
│   ├── resources/katabridge-core.db          # Bundled copy hashed into Windows installers
│   ├── src/
│   │   ├── clipboard.rs                    # Guarded Win32 WM_CLIPBOARDUPDATE watcher
│   │   ├── db.rs                           # Core/user DB opening, fast schema check & reload_core_db
│   │   ├── lib.rs                          # AppState, tray menu, global hotkey, compact window, 19 IPC cmds
│   │   ├── main.rs                         # Desktop binary entry point
│   │   ├── morphology.rs                   # Unicode NFD/ligature normalizer + EN/ID stemmer candidates
│   │   ├── search.rs                       # Bilingual lookup, KBBI VI hydration, FTS5 & fuzzy search
│   │   ├── updater.rs                      # Redirect/size-guarded manifest & atomic gzip DB updater
│   │   └── user_store.rs                   # Settings JSON, history, bookmarks, custom words & packs
│   ├── Cargo.lock / Cargo.toml             # Rust crate dependencies (rusqlite bundled, windows 0.61)
│   └── tauri.conf.json                     # App metadata, Vite build hooks, 880x620 default window
├── package.json                            # Vite v8.4.1, @fontsource/*, jsdom, Tauri CLI v2.13.0
├── vite.config.js                          # Vite frontend bundler configuration
├── implementations.md                      # Technical architecture & verification reference
├── LICENSE / README.md / Workflow_Plan.md
```

---

## 3. Data Pipeline & Corpus Architecture

### 3.1 Registered Sources (`pipeline/sources.json`)

| Source ID | Dataset | Role | License | Profiles |
| :--- | :--- | :--- | :--- | :--- |
| `kbbi_v6` | KBBI Edisi VI (`kbbi_v6_data.json`, 6.2.0, 196,195 raw records) | Primary authoritative Indonesian monolingual definitions, POS/domain/register tags, variants & derivatives | KBBI VI (Badan Pengembangan dan Pembinaan Bahasa, Kemendikdasmen RI) | `fast`, `full` |
| `idwiktionary` | Kaikki Indonesian Wiktionary (`id-extract.jsonl.gz`) | Indonesian definitions, IPA, etymology, English glosses & reverse translations | CC-BY-SA-4.0 / GFDL | `fast`, `full` |
| `wordnet_bahasa` | Wordnet Bahasa (`wn-msa-all.tab`, `I`/`B` + `Y`/`O` quality filter) | Aligned Indonesian ↔ English synset translations & bilingual phrases | MIT | `fast`, `full` |
| `wordnet_id_def` | Wordnet Bahasa Indonesian Definitions (`wn-ind-def.tab`) | Indonesian synset definitions for aligned words | MIT | `fast`, `full` |
| `wordnet_en_30` | Princeton WordNet 3.0 (`data.{noun,verb,adj,adv}`) | English synset definitions, examples, synonyms & alignment to ID synsets | MIT / Princeton WordNet | `fast`, `full` |
| `sastrawi_roots` | Sastrawi Root Words (`kata-dasar.txt`) | Marks Indonesian root words `is_root = 1` in `spell_lexicon` (root guard) | MIT | `fast`, `full` |
| `wikidepia_id` | Wikidepia Indonesian Wordlist (`wordlist.txt`) | Supplemental Indonesian spell/suggestion lexicon (`is_root = 0`) | CC-BY-SA | `fast`, `full` |
| `outparse_en` | Outparse English Dictionary Wordlist (`words.txt`) | Core English spell lexicon (`is_root = 1`) and `enwiktionary` keep-set | CC0-1.0 | `fast`, `full` |
| `enwiktionary` | Kaikki English Wiktionary (`raw-wiktextract-data.jsonl.gz`, 2.94 GB) | Streamed English + Indonesian entries, irregular forms, slang/neologisms, EN→ID translations & examples | CC-BY-SA-4.0 / GFDL | `full` |
| `katabridge_modern` | [modern-id-en-slang.jsonl](file:///./community-packs/modern-id-en-slang.jsonl) | Curated modern slang, Indonesian colloquialisms, AI/tech vocabulary, and common everyday words (incl. `crowdfund`, `doomscroll`, `daring`, `gabut`) | Project pack | `fast`, `full` |

Builds also support `--no-kbbi` to produce strictly OSI/CC-BY-SA-redistributable core databases without Kemendikdasmen RI KBBI VI data.

### 3.2 Ingestion Order & Data Quality Guards (`pipeline/build_dataset.py`)

1. **Wordlists & Sastrawi Roots (`ingest_wordlists_and_roots`)**: Populates `spell_lexicon` (`is_root = 1` for Sastrawi roots and Outparse EN words; `is_root = 0` for Wikidepia ID).
2. **KBBI Edisi VI First (`ingest_kbbi_v6`)**: Runs before other Indonesian definition sources so KBBI VI senses receive lower `sense_order` values. `parse_kbbi_v6_makna` strips HTML tags, extracts `[n]`/`[v]`/`[a]`/`[adv]`/`[p]`/`[pron]`/`[num]` POS tags, `<Origin>` tags, `{Domain}` tags, register markers `(kl)`/`(cak)`/`(ark)`/`(ki)`/`(kas)`/`(hor)`, leading markers (`sing`/`kp`/`ukp`/`akr`), expands `--`/`~` example placeholders, and drops corrupted tag-only stubs. Registers `turunan` and `varian` in `forms` and `gabungan_kata` in `spell_lexicon`.
3. **Indonesian Wiktionary & WordNet Alignment**: Ingests `idwiktionary` and joins `wn-msa-all.tab` (`lang in {I, B}`, `goodness in {Y, O}`) with `wn-ind-def.tab` and Princeton WordNet 3.0. All self-referential definitions (`normalize_key(definition) == headword_norm` within the same language) are discarded across all ingesters.
4. **Streamed English Wiktionary + High-Signal Monolingual Curation (`ingest_enwiktionary_stream`)**:
   - Ingests all `lang_code in {'en', 'id'}` records with resumable HTTP Range support on download, deferring `form-of`/`alt-of` inflections (like `went -> go`) into `forms`.
   - For **EN-monolingual-only** records (`not id_translations`, not in `core_en_set`, and not already present in `entries`), retains records carrying modern/internet/slang/computing/idiom tags (`wc <= 3`), non-archaic entries with IPA (`wc <= 2`), non-archaic closed-class POS (`adv`, `conj`, `prep`, `pron`, `det`, `intj`, `num`, `particle`, `article`), or multi-sense / inflected / example-bearing lowercase single words — pruning ~386k obscure singletons (chemical compounds, mineral names, archaic stubs, multi-word proverbs).
   - Caps `enwiktionary` etymology at 140 chars, bilingual examples at 2 per sense, monolingual EN examples at 1 per sense, and senses at 8 per `(entry, pos, target_lang)`.
5. **Community Packs (`ingest_community_packs`)**: Merges JSONL records from `community-packs/` under `source = 'katabridge_modern'`.
6. **Finalization (`finalize_db`)**:
   - Deletes zero-sense shell entries and orphan forms.
   - Rebuilds and optimizes `entries_fts` and `phrases_fts`.
   - Stores build metadata (`schema_version`, `build_date`, `profile`, `counts_json`, `licenses_summary`) in `meta`.
   - Executes `ANALYZE`, `VACUUM`, and `PRAGMA integrity_check`.

### 3.3 Compacted SQLite Schema (`pipeline/schema.sql`)

Key size & speed optimizations reducing `katabridge-core.db` from **448.07 MiB -> 275.11 MiB -> 202.08 MiB** (**-54.9%** cumulative) without losing any Indonesian/KBBI VI coverage or bilingual pairs:

- `PRAGMA page_size = 16384;` (larger B-tree fan-out and higher LZMA/deflate compression density).
- `spell_lexicon` (`PRIMARY KEY(word_norm, lang)`) and `forms` (`PRIMARY KEY(form_norm, entry_id)`, dropping redundant `idx_forms_norm`) both use `WITHOUT ROWID`.
- Dropped redundant `idx_senses_entry`; `idx_senses_entry_target_source ON senses(entry_id, target_lang, source)` covers both `entry_id`-only scans and `(entry_id, target_lang, source)` KBBI VI priority sorts.
- Bounded per-sense metadata arrays (`synonyms_json <= 5`, `antonyms_json <= 4`, `tags_json <= 3` after stripping noisy Wiktionary grammar flags, `examples_json <= 1` for WordNet / EN->EN Wiktionary), shortened verbose `form_label` strings, cleared redundant EN-monolingual-only `etymology` / trailing EN->EN senses past rank 2–3, and left bulky non-KBBI `senses.source` strings blank.
- `entries_fts` uses `(headword UNINDEXED, headword_norm, content='entries', content_rowid='id', detail=none, columnsize=0)` and `phrases_fts` uses `(text_id, text_en, content='phrases', content_rowid='id', detail=none, columnsize=0)` followed by FTS5 `'optimize'`.

### 3.4 Current Production Build Metrics (`outputs/manifest.json`)

- **Build Profile:** `full` (`2026-12-06T10:08:15Z`)
- **File Size:** `211,894,272` bytes (`202.08 MiB`, gzipped `68.84 MiB`)
- **SHA-256:** `c9c750099bd2b92361f02788755d83f6abe9ccc5eac1d752265eac5c416da8e1` (identical across `outputs/katabridge-core.db`, `src-tauri/resources/katabridge-core.db`, and `outputs/release/katabridge-core.db`)
- **Counts:**
  - Total entries: **490,727** (`247,611` EN, `243,116` ID)
  - Total senses: **1,038,969** (`617,415` target EN, `421,554` target ID)
  - Indonesian monolingual senses: **313,992** (**238,286** KBBI VI senses)
  - Inflected/variant forms: **433,931**
  - Bilingual phrases: **34,022**
  - Spell lexicon: **234,389** (**29,932** Sastrawi ID roots)
  - Integrity & hygiene: `PRAGMA integrity_check = ok`, `page_size = 16384`, `0` orphan/zero-sense rows, `0` self-referential senses.

---

## 4. Rust Backend & Desktop Shell (`src-tauri/src/`)

### 4.1 Database Layer (`db.rs`)
- **Fast startup:** `open_databases` validates required tables via `verify_core_schema_fast` in `< 1 ms` (instead of running a full multi-hundred-MB `PRAGMA integrity_check` on every launch) and applies `PRAGMA cache_size = -16384; PRAGMA mmap_size = 536870912; PRAGMA temp_store = MEMORY;`.
- **Update validation:** Full `PRAGMA integrity_check` runs during `validate_core_db` inside `reload_core_db` and `updater.rs`, with automatic fallback to `bundled_core` if `core-override.db` fails.
- **Writable `user.db`:** Initialized with `PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;`, tables `user_entries`, `user_phrases`, `history`, `bookmarks`, `imported_entries`, `imported_phrases`, and triggers/FTS5 tables `imported_fts`, `imported_phrases_fts`.

### 4.2 Search, Morphology & KBBI VI Hydration (`search.rs`, `morphology.rs`)
- **Normalization (`normalize_query`):** Folds Unicode NFD combining diacritics, ligatures (`æ -> ae`, `œ -> oe`, `ß -> ss`), lowercases, collapses whitespace, and optionally strips outer non-alphanumeric punctuation.
- **Lookup cascade (`search::search`):**
  1. Exact match in `user_entries` -> `imported_entries` -> core `entries` (`find_exact_entry`), ranking `Auto` ambiguity by non-`form-of` sense count.
  2. Inflectional `forms` lookup (`went -> go`) with optional `idx_forms_entry` detection + cached fallback.
  3. Sastrawi `is_root = 1` root guard (`spell_lexicon`) to prevent over-stemming roots like `mengapa`, followed by `indonesian_stem_candidates` (`me-`/`di-`/`ter-`/`ber-`/`pe-` + suffixes `-kannya`, `-kan`, `-i`, `-an`, `-nya`, `-lah`, `-kah`, `-tah`, `-ku`, `-mu`, reduplication stripping) or `english_lemma_candidates`.
  4. Compound space-split fallback (`resolve_compound_space_split`, e.g., `terimakasih` or missing concatenated pairs -> exact phrase/entry suggestions).
  5. Alphabetical neighborhood (`fetch_neighbors`), matched phrases (`fetch_phrases` across `user_phrases`, `imported_phrases_fts`, core `phrases_fts`), FTS5 related entries (`fetch_contains`), locked-direction `alternate_lang_match`, and prefix-windowed `bounded_levenshtein` fuzzy suggestions (`p4` -> `p3` -> `p2` -> transposition/drop-first).
- **KBBI VI Integration:**
  - `fetch_core_senses` prioritizes `target_lang = 'id' AND source = 'kbbi_v6'` first, with backwards-compatible schema detection (`has_senses_source_col`) cached per core DB file signature.
  - `hydrate_kbbi_explanations_for_en` extracts up to 14 candidate Indonesian terms from an English entry's `target_lang = 'id'` translations, resolves exact ID entries -> inflected `forms` -> Sastrawi stem fallbacks, and attaches up to **4** `KbbiExplanation` groups (up to **3** KBBI VI / ID senses each).
  - In `Direction::Auto`, `find_exact_entry` compares candidate `"en"` and `"id"` entries with `hydrate_kbbi = false` and runs `attach_kbbi_explanations` only if an English entry wins.

### 4.3 User Store, Clipboard Watcher, Updater & Tauri IPC (`user_store.rs`, `clipboard.rs`, `updater.rs`, `lib.rs`)
- **Guarded Clipboard Monitor (`clipboard.rs`):** Message-only Win32 `WM_CLIPBOARDUPDATE` listener with URL/path/UUID/code/multi-line/max-len filters (`<= 64` chars, `<= 4` words, excludes URLs/tokens/paragraphs) emitting `clipboard-lookup`.
- **Safe Dataset Updater (`updater.rs`):** Enforces HTTPS/HTTP validation, safe redirect limits, manifest size caps, gzip decompression, SHA-256 verification before swap, SQLite `validate_core_db`, Windows-safe file replacement via `reload_core_db`, and atomic swap to `core-override.db`.
- **Window & Tray (`lib.rs`):** Centered launch (`1040×700`, min `720×500`), single-instance focus restoration, configurable global shortcut (`Ctrl+Alt+D`), layered Win32 window opacity (`0.35..=1.0`), clipboard monitor enabled by default (`clipboard_monitor: true`), tray menu (`Show / Hide KataBridge`, `Compact Mode`, `Toggle Clipboard Monitor`, `About KataBridge`, `Quit`), `KataBridge.jpg` EXE/NSIS/MSI icons & banners, and Compact Mode geometry (`500×400`, min `400×280`, always-on-top while saving/restoring `full_bounds`).
- **20 Exposed Tauri Commands:**
  `search_dictionary`, `get_entry`, `get_settings`, `update_settings`, `set_compact_mode`, `set_clipboard_monitor`, `hide_to_tray`, `list_history`, `clear_history`, `toggle_bookmark`, `list_bookmarks`, `list_custom_words`, `save_custom_word`, `delete_custom_word`, `export_custom_words`, `import_vocab_pack`, `get_dictionary_stats`, `check_dataset_update`, `apply_dataset_update`, `open_external_url`.

---

## 5. Frontend Architecture & Hallmark Almanac Design (`frontend/`)

### 5.1 Design Tokens & Visual Craft
- **Typography:** Self-hosted via `@fontsource/*` (zero CDN dependencies): `Hanken Grotesk` (`--font-display`, headings/UI controls), `Newsreader` (`--font-body`, dictionary prose), and `IBM Plex Mono` (`--font-outlier`, IPA, numerals, `KBBI VI` pill badge, paths).
- **Color System (`tokens.css`):** OKLCH Almanac light palette (`--color-paper`, `--color-paper-2`, `--color-sheet`) paired with high-contrast dark mode (`[data-mode="dark"]` & `prefers-color-scheme: dark`), explicit `color-scheme: light` / `dark`, single magenta accent (`--color-accent`), semantic `--color-error` / `--color-ok`, thin custom scrollbars, and accent input carets (`base.css`).
- **XSS & Focus Integrity:** Every DOM element uses `textContent` and `createElement` (`render.js`, `dialogs.js`, `icons.js`) — zero `innerHTML`. `renderToolbar` skips overwriting `#search-input` while focused, `base.css` forces `[hidden] { display: none !important; }`, and native `<dialog>` frames guard against duplicate `showModal()`.

### 5.2 Full Mode Layout & KBBI VI Plate
- **Toolbar:** `.brand-mark` (`KataBridge` icon + wordmark), search input (native WebKit cancel glyph suppressed so only KataBridge's crisp clear button shows), `Auto | En-Id | Id-En` direction group, and icon actions (`Add custom word`, `Clipboard monitor`, `Compact mode`, `Data & updates`, `Theme toggle`, `Settings`, `About KataBridge`).
- **Left Index Rail:** 3 tabs (`Index` alphabetical neighbors synced with `ArrowUp`/`ArrowDown`, `Recent` sortable A-Z / Recent + Clear, `Saved` bookmarks).
- **Printed Lexicon Sheet (`renderSheet`):**
  - Header with headword, IPA, direction pill, and humanized `.sheet-source` (`WordNet, Wiktionary, KBBI VI` instead of raw identifiers), plus `Edit` (for `user` entries), `Save`/`Saved`, and `Copy` (copies target-language primary sense).
  - **English lookups (`lang === 'en'`):** Indonesian translations appear first, followed directly by the `.kbbi-plate` Almanac well (`Penjelasan Bahasa Indonesia (KBBI VI)`) listing clickable `.kbbi-term-btn` headwords, IPA, `KBBI VI` badge, numbered definitions with expanded POS/tags and examples, and separated `English definitions` (`.en-defs-section`) below.
  - **Indonesian lookups (`lang === 'id'`):** English translations appear first (or KBBI/ID definitions when EN senses are absent), followed by `Arti (Bahasa Indonesia)` prioritizing `KBBI VI`-badged senses.
  - Followed by `Forms`, `Etymology`, `Phrases` table, `Related entries`, and a 4-state empty/error/loading flow (including `alternate_lang_match` one-click direction-switch CTA, "Did you mean?" chips, and `+ Add "<word>" to custom dictionary`).

### 5.3 Compact Mode UX (`[data-compact="true"]`, `500x400`) & About Dialog
- **Streamlined Toolbar:** Displays search input, `.dir-cycle-btn` (`Auto`/`En-Id`/`Id-En`), Clipboard toggle, Compact/Expand button, and Theme toggle (all sized cleanly at `30–32px` down to `400px` width).
- **Compact Entry Sheet:** Single-row `.sheet-header` with icon-only `Save`/`Copy`/`Edit` buttons (retaining `title` + `aria-label`), hides `.sheet-subline .tag` / `.sheet-source` clutter while keeping IPA, displays top 2–3 primary senses + 1 KBBI VI term (up to 2 senses) + top 2 phrases above the fold.
- **Lazy Progressive Disclosure (`details.compact-more`):** Any remaining primary senses, extra KBBI VI terms/senses, separated English definitions, extra Indonesian senses, inflected forms, etymology, or extra phrases render on demand when the user opens **"More definitions and details"**.
- **Quick-Jump Idle Screen & Micro Footer:** Idle Compact Mode surfaces up to 6 **Recent** and 6 **Saved** clickable chips immediately; the compact `.statusbar` displays copy/clipboard toast notifications on the left and a **`Full mode`** exit link on the right.
- **About KataBridge & Enhanced Settings (`dialogs.js`):** Toolbar `About KataBridge` button + tray entry open `<dialog id="dialog-about">` with the brand icon, version, author GitHub link (`https://github.com/benedictusrey` via `open_external_url`), MIT license, engine stack, window modes, lexicon stats, keyboard shortcuts, and corpus attributions; Settings organizes options into 3 Almanac sections with toggle switches, live opacity readout, and `Reset defaults`.

### 5.4 Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` | Focus search input and select text |
| `Enter` | Commit lookup to history |
| `ArrowUp` / `ArrowDown` | Navigate alphabetical Index rail |
| `Alt+1` / `Alt+2` / `Alt+3` | Switch direction (`Auto` / `En-Id` / `Id-En`) |
| `Ctrl+D` | Toggle bookmark on active entry |
| `Ctrl+Shift+M` | Toggle Compact Mode |
| `Ctrl+Shift+C` | Toggle Clipboard Monitor |
| `Ctrl+Alt+D` | Global OS hotkey to summon & focus KataBridge |
| `Esc` | Clear search query, or hide window to system tray when empty |
| Toolbar double-click | Toggle Compact / Full Mode |

---

## 6. Build, Test & Packaging Commands

```powershell
# 1. Python ETL tests (13 tests)
python -m unittest -v pipeline/tests/test_pipeline.py

# 2. Rebuild core SQLite database (cached downloads in inputs/raw/)
python pipeline/build_dataset.py --profile full          # or --profile fast / --no-kbbi

# 3. Frontend unit + DOM/CSS/XSS tests (15 tests) & production Vite build
node --test frontend/tests/state.test.js frontend/tests/render.test.js
npm run build

# 4. Hallmark Almanac static gate (0 FAIL, 0 REFLEX, 0 WARN) & Impeccable detector
node "C:\Users\Benedictus\.gemini\config\plugins\hallmark\skills\hallmark\scripts\sloplint.mjs" frontend/index.html frontend/styles/tokens.css frontend/styles/base.css frontend/styles/app.css --scope app --genre editorial
& "C:\Users\Benedictus\.gemini\config\plugins\impeccable\skills\impeccable\scripts\impeccable.cmd" detect --json frontend/index.html frontend/styles/tokens.css frontend/styles/base.css frontend/styles/app.css

# 5. Rust unit tests (30 tests) + Release real-DB latency & morphology benchmark
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --release --manifest-path src-tauri/Cargo.toml search::tests::test_real_core_db_latency_and_morphology -- --ignored --nocapture

# 6. Build Windows release binary, MSI installer, and NSIS setup
npx tauri build
```

---

## 7. Latest Verification Baseline & Release Artifacts

| Check / Artifact | Measured Result |
| :--- | :--- |
| `pipeline/tests/test_pipeline.py` | **14/14 passed** (`test_compaction_optimizations_*`, `test_kbbi_v6_*`, pruning noise vs living vocab, FTS5, Sastrawi, WordNet, community pack, resume download) |
| `frontend/tests/{state,render}.test.js` | **16/16 passed** (states, race guards, Compact Mode lazy `<details>`, idle chips, humanized sources, KBBI VI plate, XSS safety) |
| Hallmark `sloplint.mjs` (static editorial app) | **0 FAIL, 0 REFLEX, 0 WARN** |
| Impeccable `detect --json` | **`[]` (0 findings)** |
| `src-tauri` unit tests | **32 passed, 0 failed** (1 ignored release-DB test run separately) |
| Release real-DB benchmark (21 queries) | **`p95 = 0.79 ms`** (`0.29–0.85 ms`), KBBI VI explanations hydrated on `anytime`, `computer`, `freedom`, `algorithm`, `podcast`, `beautiful` |
| [katabridge-core.db](file:///./outputs/release/katabridge-core.db) | **211,894,272 bytes** (`202.08 MiB`), SHA-256 `c9c750099bd2b92361f02788755d83f6abe9ccc5eac1d752265eac5c416da8e1` |
| [KataBridge.exe](file:///./outputs/release/KataBridge.exe) | **16,472,576 bytes** |
| [KataBridge_1.1.0_x64-setup.exe](file:///./outputs/release/KataBridge_1.1.0_x64-setup.exe) | **54,938,017 bytes** (`52.39 MiB`) |
| [KataBridge_1.1.0_x64_en-US.msi](file:///./outputs/release/KataBridge_1.1.0_x64_en-US.msi) | **79,736,832 bytes** (`76.04 MiB`) |
| [KataBridge_1.1.0_x64_portable.zip](file:///./outputs/release/KataBridge_1.1.0_x64_portable.zip) | **78,711,001 bytes** (`75.06 MiB`) |
