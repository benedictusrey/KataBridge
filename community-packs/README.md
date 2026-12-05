# Community Vocabulary Packs

KataBridge supports importing custom bilingual vocabulary packs in **JSON Lines (`.jsonl`)** or **Tab-Separated Values (`.tsv`)** format via **Data → Import vocabulary pack** (`import_vocab_pack`).

All contributed packs must follow the [clean-room licensing rules](../docs/CONTRIBUTING.md#strict-legal--clean-room-policy) (original work or compatible `MIT` / `CC0-1.0` / `CC-BY-4.0` / `CC-BY-SA-4.0` sources only).

## JSONL Format (`.jsonl`)

Each non-empty line must be a single valid JSON object with these fields:

| Field | Required | Type | Notes |
| --- | --- | --- | --- |
| `headword` | Yes | `string` | Word or short phrase |
| `lang` | Yes | `"en" \| "id"` | Source language |
| `target_lang` | No | `"en" \| "id"` | Defaults to the opposite of `lang` |
| `pos` | No | `string` | Part of speech (`noun`, `verb`, `adjective`, etc.) |
| `ipa` | No | `string` | IPA transcription (accepted cleanly by the importer) |
| `definition` | Yes | `string` | Primary translation or gloss |
| `examples` | No | `string[]` | Example sentences |
| `tags` | No | `string[]` | Topic or register tags (`slang`, `technology`, etc.) |

### Copy-Pasteable JSONL Example (`modern-terms.jsonl`)

```jsonl
{"headword":"daring","lang":"id","target_lang":"en","pos":"adjective","ipa":"/da.rɪŋ/","definition":"online; connected to the internet (dalam jaringan)","examples":["Kelas hari ini dilaksanakan secara daring."],"tags":["technology","neologism"]}
{"headword":"gawai","lang":"id","target_lang":"en","pos":"noun","ipa":"/ɡa.wai/","definition":"gadget; electronic device","examples":["Kurangi penggunaan gawai sebelum tidur."],"tags":["technology"]}
{"headword":"doomscroll","lang":"en","target_lang":"id","pos":"verb","ipa":"/ˈduːm.skrəʊl/","definition":"menggulir linimasa berita buruk terus-menerus","examples":["Ia sering doomscroll sebelum tidur."],"tags":["internet","slang"]}
```

## TSV Format (`.tsv`)

Each non-empty line must contain **2 to 4 tab-separated columns** (`\t`):

1. `headword` (required)
2. `definition` (required)
3. `lang` (optional — `"en"` or `"id"`; defaults to `"en"`)
4. `pos` (optional — e.g., `noun`, `verb`, `adjective`)

`target_lang` is automatically set to the opposite of `lang`.

### Copy-Pasteable TSV Example (`modern-terms.tsv`)

```tsv
daring	online; connected to the internet (dalam jaringan)	id	adjective
gawai	gadget; electronic device	id	noun
doomscroll	menggulir linimasa berita buruk terus-menerus	en	verb
```
