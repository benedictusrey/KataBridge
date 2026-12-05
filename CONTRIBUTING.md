# Contributing to DictIDEN

Thank you for helping improve DictIDEN! Whether you are fixing a bug in the Rust search engine, refining the Hallmark Almanac frontend, or contributing new Indonesian/English vocabulary packs, please follow the setup, testing, and licensing rules below.

## Development Setup

1. **Install dependencies:**
   - Python 3.10+ (stdlib only; no `pip install` needed for the ETL pipeline).
   - Node.js 20+ (`npm install` in the repository root).
   - Rust (`rustup` stable toolchain) and Windows WebView2 runtime.
2. **Build the core dictionary (if `outputs/dictiden-core.db` is not yet built):**
   ```powershell
   python pipeline/build_dataset.py --profile fast
   ```
3. **Run in development mode:**
   ```powershell
   npx tauri dev
   ```

## Test Commands

Run the full suite before opening a pull request:

```powershell
# Python ETL & clean-room decoder tests
python -m unittest pipeline/tests/test_pipeline.py

# Frontend state & render tests
npm test

# Rust backend unit & integration tests
cargo test --manifest-path src-tauri/Cargo.toml
```

If you have a compiled `outputs/dictiden-core.db` present, also run the ignored real-DB benchmark test:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml -- --ignored
```

## Contributing Vocabulary Packs (`community-packs/`)

You can contribute modern terms, domain glossaries, or bilingual corrections as `.jsonl` or `.tsv` packs under [`community-packs/`](community-packs/README.md):

1. Create a clearly named pack file in `community-packs/` (for example `community-packs/tech-neologisms.jsonl`).
2. Follow the exact schema documented in [`community-packs/README.md`](community-packs/README.md) so `import_vocab_pack` can ingest your file directly without modification.
3. Verify your pack imports cleanly via the **Data → Import vocabulary pack** dialog (or by running the Rust `user_store` tests against it).
4. Include a short note in your PR describing the source and license of your entries.

## Strict Legal & Clean-Room Policy

To keep DictIDEN 100% redistributable under its dual license (`MIT` code + `CC-BY-SA 4.0` data), all contributions **must** adhere to these rules:

- **NO proprietary Kamus 2.04 `.dat` files** or derived exports from proprietary dictionaries.
- **NO scraped Badan Bahasa KBBI repositories** or unauthorized copies of copyrighted Indonesian dictionaries.
- **NO unlicensed or restrictively licensed datasets** (such as non-commercial `CC-BY-NC` or `All Rights Reserved` wordlists).

Only original author-written entries or datasets compatible with **MIT**, **CC0-1.0**, **CC-BY 4.0**, or **CC-BY-SA 4.0** are accepted. Pull requests containing prohibited or unverified sources will be closed without merging.
