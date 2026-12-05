PRAGMA page_size = 8192;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS entries (
    id INTEGER PRIMARY KEY,
    headword TEXT NOT NULL,
    headword_norm TEXT NOT NULL,
    lang TEXT NOT NULL CHECK(lang IN ('en', 'id')),
    ipa TEXT,
    etymology TEXT,
    source TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS senses (
    id INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
    sense_order INTEGER NOT NULL,
    pos TEXT,
    target_lang TEXT NOT NULL CHECK(target_lang IN ('en', 'id')),
    definition TEXT NOT NULL,
    examples_json TEXT,
    synonyms_json TEXT,
    antonyms_json TEXT,
    tags_json TEXT,
    source TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS forms (
    form_norm TEXT NOT NULL,
    entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
    form_label TEXT
);

CREATE TABLE IF NOT EXISTS phrases (
    id INTEGER PRIMARY KEY,
    text_id TEXT NOT NULL,
    text_en TEXT NOT NULL,
    norm_id TEXT NOT NULL,
    norm_en TEXT NOT NULL,
    source TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS spell_lexicon (
    word_norm TEXT NOT NULL,
    lang TEXT NOT NULL CHECK(lang IN ('en', 'id')),
    is_root INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY(word_norm, lang)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_entries_norm_lang ON entries(headword_norm, lang);
CREATE INDEX IF NOT EXISTS idx_senses_entry_target_source ON senses(entry_id, target_lang, source);
CREATE INDEX IF NOT EXISTS idx_forms_norm ON forms(form_norm);
CREATE INDEX IF NOT EXISTS idx_forms_entry ON forms(entry_id);
CREATE INDEX IF NOT EXISTS idx_phrases_norm_id ON phrases(norm_id);
CREATE INDEX IF NOT EXISTS idx_phrases_norm_en ON phrases(norm_en);

CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5(
    headword UNINDEXED,
    headword_norm,
    content='entries',
    content_rowid='id',
    detail=none,
    columnsize=0
);

CREATE VIRTUAL TABLE IF NOT EXISTS phrases_fts USING fts5(
    text_id,
    text_en,
    content='phrases',
    content_rowid='id',
    detail=none,
    columnsize=0
);
