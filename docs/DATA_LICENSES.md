# KataBridge Licensing & Dataset Attributions

## Dual-Licensing Statement

- **Application & Pipeline Source Code:** Licensed under the [MIT License](../LICENSE) (Copyright 2026 KataBridge Contributors).
- **Compiled Lexicon (`katabridge-core.db`) & `pipeline/` Output:** Licensed under **Creative Commons Attribution-ShareAlike 4.0 International (CC-BY-SA 4.0)** due to ShareAlike obligations from upstream lexical datasets.

## Upstream Dataset Attributions

1. **Wiktionary & Kaikki.org**
   - **Authors/Maintainers:** Wiktionary contributors; Kaikki.org / `wiktextract` by Tatu Ylönen (LREC 2022)
   - **License:** CC-BY-SA 4.0 / GFDL
   - **Usage:** Primary English and Indonesian lexical entries, IPA transcriptions, etymologies, inflected forms, and definitions.

2. **Wordnet Bahasa & Princeton WordNet 3.0**
   - **Authors/Maintainers:** `open-language/wordnets` (`msa-wordnet-r24`); Princeton University Cognitive Science Laboratory
   - **License:** MIT License / Princeton WordNet License
   - **Usage:** Synset alignments, bilingual translation pairs, and synonym/antonym relations.

3. **Sastrawi**
   - **Authors/Maintainers:** Andy Librian (`sastrawi/sastrawi`)
   - **License:** MIT License
   - **Usage:** Indonesian root-word lexicon and morphological stemming support.

4. **Indonesian Datasets (`Wikidepia/indonesian_datasets`)**
   - **Authors/Maintainers:** Wikidepia contributors
   - **License:** CC-BY-SA
   - **Usage:** Supplementary Indonesian vocabulary and phrase data.

5. **English Dictionary Dataset (`outparse/english-dictionary-dataset`)**
   - **Authors/Maintainers:** `outparse` contributors
   - **License:** CC0-1.0 (Public Domain Dedication)
   - **Usage:** Supplementary English word coverage and cross-checks.

6. **KBBI Edisi VI (`Definisi/kbbi`)**
   - **Authors/Maintainers:** Badan Pengembangan dan Pembinaan Bahasa, Kemendikdasmen RI; structured dataset (`kbbi_v6_data.json`, KBBI Edisi VI 6.1.0) via `Definisi/kbbi`
   - **License:** KBBI VI Reference Corpus (Badan Pengembangan dan Pembinaan Bahasa, Kemendikdasmen RI, via `Definisi/kbbi`)
   - **Usage:** Integrated Indonesian reference corpus for authoritative monolingual KBBI VI definitions, POS labels, registers, examples, and derived/variant forms.

## Optional OSI / CC-BY-SA-Only Build

- Passing `--no-kbbi` to `pipeline/build_dataset.py` excludes `kbbi_v6` and builds `katabridge-core.db` strictly from OSI / CC-BY-SA / CC0 upstream datasets.
