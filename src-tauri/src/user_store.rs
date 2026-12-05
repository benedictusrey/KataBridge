use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::DbHandles;
use crate::kamus2_import::{
    decode_kamus2_dat, parse_kamus2_user_file, sanitize_kamus2_pairs,
};
use crate::morphology::normalize_query;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppSettings {
    pub theme: String,
    pub direction: String,
    pub compact_mode: bool,
    pub always_on_top: bool,
    pub opacity: f64,
    pub clipboard_monitor: bool,
    pub auto_strip_non_alnum: bool,
    pub show_phrases: bool,
    pub show_contains: bool,
    pub show_id_monolingual: bool,
    pub words_before: usize,
    pub words_after: usize,
    pub max_contains: usize,
    pub max_history: usize,
    pub global_shortcut: String,
    pub update_manifest_url: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            direction: "auto".to_string(),
            compact_mode: false,
            always_on_top: false,
            opacity: 1.0,
            clipboard_monitor: false,
            auto_strip_non_alnum: true,
            show_phrases: true,
            show_contains: true,
            show_id_monolingual: true,
            words_before: 2,
            words_after: 8,
            max_contains: 10,
            max_history: 30,
            global_shortcut: "Ctrl+Alt+D".to_string(),
            update_manifest_url: String::new(),
        }
    }
}

impl AppSettings {
    fn clamped(mut self) -> Self {
        self.opacity = if self.opacity.is_finite() {
            self.opacity.clamp(0.35, 1.0)
        } else {
            1.0
        };
        self.words_before = self.words_before.min(50);
        self.words_after = self.words_after.min(50);
        self.max_contains = self.max_contains.min(50);
        self.max_history = self.max_history.min(200);
        self
    }
}

fn unix_timestamp_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn write_bytes_atomic(dest_path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("failed to create directory '{}': {e}", parent.display())
            })?;
        }
    }

    let mut tmp_os = dest_path.as_os_str().to_os_string();
    tmp_os.push(".tmp");
    let tmp_path = PathBuf::from(tmp_os);

    let write_res = (|| -> Result<(), String> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)
            .map_err(|e| format!("failed to open temp file '{}': {e}", tmp_path.display()))?;
        file.write_all(bytes)
            .map_err(|e| format!("failed to write temp file '{}': {e}", tmp_path.display()))?;
        file.sync_all()
            .map_err(|e| format!("failed to sync temp file '{}': {e}", tmp_path.display()))?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, dest_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "failed to rename '{}' to '{}': {err}",
            tmp_path.display(),
            dest_path.display()
        ));
    }

    Ok(())
}

fn validate_lang(lang: &str, field: &str) -> Result<String, String> {
    let norm = lang.trim().to_ascii_lowercase();
    match norm.as_str() {
        "en" | "id" => Ok(norm),
        _ => Err(format!("invalid {field} '{lang}': expected 'en' or 'id'")),
    }
}

fn opposite_lang(lang: &str) -> &'static str {
    if lang == "en" {
        "id"
    } else {
        "en"
    }
}

fn parse_json_str_vec(raw: Option<String>) -> Vec<String> {
    match raw {
        Some(s) if !s.trim().is_empty() => {
            serde_json::from_str::<Vec<String>>(&s).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

/// Load application settings from `path`, falling back to `AppSettings::default()`
/// if the file is missing or contains invalid JSON, and clamping numeric ranges.
pub fn load_settings(path: &Path) -> AppSettings {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<AppSettings>(&raw)
            .unwrap_or_default()
            .clamped(),
        Err(_) => AppSettings::default(),
    }
}

/// Persist clamped application settings atomically via `<path>.tmp` + sync + rename.
pub fn save_settings(path: &Path, settings: &AppSettings) -> Result<(), String> {
    let normalized = settings.clone().clamped();
    let json = serde_json::to_string_pretty(&normalized)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;
    write_bytes_atomic(path, json.as_bytes())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomWordInput {
    pub id: Option<i64>,
    pub headword: String,
    pub lang: String,
    pub ipa: Option<String>,
    pub pos: Option<String>,
    pub target_lang: String,
    pub definition: String,
    pub examples: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomWord {
    pub id: i64,
    pub headword: String,
    pub headword_norm: String,
    pub lang: String,
    pub ipa: Option<String>,
    pub pos: Option<String>,
    pub target_lang: String,
    pub definition: String,
    pub examples: Vec<String>,
    pub tags: Vec<String>,
    pub updated_at: i64,
}

/// Insert or update a user custom dictionary entry in `user_entries`.
pub fn upsert_custom_word(db: &DbHandles, req: CustomWordInput) -> Result<i64, String> {
    let headword = req.headword.trim();
    if headword.is_empty() {
        return Err("headword cannot be empty".to_string());
    }
    let definition = req.definition.trim();
    if definition.is_empty() {
        return Err("definition cannot be empty".to_string());
    }
    let lang = validate_lang(&req.lang, "lang")?;
    let target_lang = validate_lang(&req.target_lang, "target_lang")?;
    let headword_norm = normalize_query(headword, true);
    let ipa = req
        .ipa
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let pos = req
        .pos
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let examples_json = serde_json::to_string(&req.examples)
        .map_err(|e| format!("failed to serialize examples: {e}"))?;
    let tags_json =
        serde_json::to_string(&req.tags).map_err(|e| format!("failed to serialize tags: {e}"))?;
    let updated_at = unix_timestamp_ms();

    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;

    if let Some(id) = req.id {
        let affected = user
            .execute(
                "UPDATE user_entries
                 SET headword = ?1, headword_norm = ?2, lang = ?3, ipa = ?4, pos = ?5,
                     target_lang = ?6, definition = ?7, examples_json = ?8, tags_json = ?9, updated_at = ?10
                 WHERE id = ?11",
                params![
                    headword,
                    headword_norm,
                    lang,
                    ipa,
                    pos,
                    target_lang,
                    definition,
                    examples_json,
                    tags_json,
                    updated_at,
                    id
                ],
            )
            .map_err(|e| format!("failed to update user_entries id {id}: {e}"))?;
        if affected == 0 {
            return Err(format!("custom word id {id} not found"));
        }
        Ok(id)
    } else {
        user.execute(
            "INSERT INTO user_entries
             (headword, headword_norm, lang, ipa, pos, target_lang, definition, examples_json, tags_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                headword,
                headword_norm,
                lang,
                ipa,
                pos,
                target_lang,
                definition,
                examples_json,
                tags_json,
                updated_at
            ],
        )
        .map_err(|e| format!("failed to insert user_entries row: {e}"))?;
        Ok(user.last_insert_rowid())
    }
}

/// Delete a user custom dictionary entry by `id`.
pub fn delete_custom_word(db: &DbHandles, id: i64) -> Result<(), String> {
    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    user.execute("DELETE FROM user_entries WHERE id = ?1", params![id])
        .map_err(|e| format!("failed to delete custom word id {id}: {e}"))?;
    Ok(())
}

/// List all user custom dictionary entries ordered by most recently updated.
pub fn list_custom_words(db: &DbHandles) -> Result<Vec<CustomWord>, String> {
    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let mut stmt = user
        .prepare(
            "SELECT id, headword, headword_norm, lang, ipa, pos, target_lang, definition, examples_json, tags_json, updated_at
             FROM user_entries
             ORDER BY updated_at DESC, id DESC",
        )
        .map_err(|e| format!("failed to prepare list_custom_words query: {e}"))?;

    let rows = stmt
        .query_map([], |r| {
            let examples_raw: Option<String> = r.get(8)?;
            let tags_raw: Option<String> = r.get(9)?;
            Ok(CustomWord {
                id: r.get(0)?,
                headword: r.get(1)?,
                headword_norm: r.get(2)?,
                lang: r.get(3)?,
                ipa: r.get(4)?,
                pos: r.get(5)?,
                target_lang: r.get(6)?,
                definition: r.get(7)?,
                examples: parse_json_str_vec(examples_raw),
                tags: parse_json_str_vec(tags_raw),
                updated_at: r.get(10)?,
            })
        })
        .map_err(|e| format!("failed to query user_entries: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("failed to read user_entries row: {e}"))?;
    Ok(rows)
}

/// Export all `user_entries` rows as JSON Lines atomically to `dest_path`.
pub fn export_custom_words_jsonl(db: &DbHandles, dest_path: &Path) -> Result<usize, String> {
    let words = list_custom_words(db)?;
    let mut out = String::new();
    for word in &words {
        let line = serde_json::to_string(word)
            .map_err(|e| format!("failed to serialize custom word {}: {e}", word.id))?;
        out.push_str(&line);
        out.push('\n');
    }
    write_bytes_atomic(dest_path, out.as_bytes())?;
    Ok(words.len())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackImportReport {
    pub inserted: usize,
    pub skipped_empty: usize,
    pub source_label: String,
}

#[derive(Debug, Deserialize)]
struct PackJsonlLine {
    headword: String,
    lang: String,
    #[serde(default)]
    pos: Option<String>,
    definition: String,
    #[serde(default)]
    target_lang: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    examples: Option<Vec<String>>,
    #[serde(default)]
    #[allow(dead_code)]
    tags: Option<Vec<String>>,
}

/// Import a `.jsonl` or `.tsv` vocabulary pack into `imported_entries` inside a
/// single SQLite transaction, rebuilding `imported_fts` atomically on commit.
pub fn import_vocab_pack(db: &DbHandles, path: &Path) -> Result<PackImportReport, String> {
    if !path.is_file() {
        return Err(format!("vocabulary pack does not exist: {}", path.display()));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| format!("vocabulary pack missing extension: {}", path.display()))?;
    if ext != "jsonl" && ext != "tsv" {
        return Err(format!(
            "unsupported vocabulary pack extension '.{ext}' (expected .jsonl or .tsv)"
        ));
    }

    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown");
    let source_label = format!("pack:{filename}");
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("failed to read vocabulary pack '{}': {e}", path.display()))?;

    let mut user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let tx = user
        .transaction()
        .map_err(|e| format!("failed to begin vocab pack transaction: {e}"))?;

    let mut inserted = 0usize;
    let mut skipped_empty = 0usize;

    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO imported_entries (headword, headword_norm, lang, pos, target_lang, definition, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .map_err(|e| format!("failed to prepare imported_entries insert: {e}"))?;

        if ext == "jsonl" {
            for (idx, raw_line) in raw.lines().enumerate() {
                let trimmed = raw_line.trim();
                if trimmed.is_empty() {
                    skipped_empty += 1;
                    continue;
                }
                let parsed: PackJsonlLine = serde_json::from_str(trimmed).map_err(|e| {
                    format!("malformed JSONL on line {}: {e}", idx + 1)
                })?;
                let headword = parsed.headword.trim();
                let definition = parsed.definition.trim();
                if headword.is_empty() || definition.is_empty() {
                    skipped_empty += 1;
                    continue;
                }
                let lang = validate_lang(&parsed.lang, "lang")?;
                let target_lang = match parsed.target_lang.as_deref().map(str::trim) {
                    Some(tl) if !tl.is_empty() => validate_lang(tl, "target_lang")?,
                    _ => opposite_lang(&lang).to_string(),
                };
                let pos = parsed
                    .pos
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let headword_norm = normalize_query(headword, true);
                stmt.execute(params![
                    headword,
                    headword_norm,
                    lang,
                    pos,
                    target_lang,
                    definition,
                    source_label
                ])
                .map_err(|e| format!("failed to insert JSONL line {}: {e}", idx + 1))?;
                inserted += 1;
            }
        } else {
            for (idx, raw_line) in raw.lines().enumerate() {
                if raw_line.trim().is_empty() {
                    skipped_empty += 1;
                    continue;
                }
                let cols: Vec<&str> = raw_line.split('\t').collect();
                if cols.len() < 2 || cols.len() > 4 {
                    return Err(format!(
                        "malformed TSV on line {}: expected 2-4 tab-separated columns, found {}",
                        idx + 1,
                        cols.len()
                    ));
                }
                let headword = cols[0].trim();
                let definition = cols[1].trim();
                if headword.is_empty() || definition.is_empty() {
                    skipped_empty += 1;
                    continue;
                }
                let lang = match cols.get(2).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    Some(l) => validate_lang(l, "lang")?,
                    None => "en".to_string(),
                };
                let target_lang = opposite_lang(&lang);
                let pos = cols
                    .get(3)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());
                let headword_norm = normalize_query(headword, true);
                stmt.execute(params![
                    headword,
                    headword_norm,
                    lang,
                    pos,
                    target_lang,
                    definition,
                    source_label
                ])
                .map_err(|e| format!("failed to insert TSV line {}: {e}", idx + 1))?;
                inserted += 1;
            }
        }
    }

    tx.execute("INSERT INTO imported_fts(imported_fts) VALUES('rebuild')", [])
        .map_err(|e| format!("failed to rebuild imported_fts: {e}"))?;
    tx.commit()
        .map_err(|e| format!("failed to commit vocab pack transaction: {e}"))?;

    Ok(PackImportReport {
        inserted,
        skipped_empty,
        source_label,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Kamus2ImportReport {
    pub entries_imported: usize,
    pub phrases_imported: usize,
    pub user_entries_imported: usize,
    pub dropped_self_ref: usize,
    pub merged_dups: usize,
}

fn read_kamus2_user_text(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
    Ok(String::from_utf8(bytes).unwrap_or_else(|e| {
        e.into_bytes()
            .into_iter()
            .map(|b| b as char)
            .collect::<String>()
    }))
}

fn import_kamus2_dat_entries(
    path: &Path,
    lang: &str,
    target_lang: &str,
    stmt: &mut rusqlite::Statement<'_>,
    report: &mut Kamus2ImportReport,
) -> Result<(), String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
    let pairs = decode_kamus2_dat(&bytes)
        .map_err(|e| format!("failed to decode '{}': {e}", path.display()))?;
    let (entries, stats) = sanitize_kamus2_pairs(pairs, lang);
    report.dropped_self_ref += stats.dropped_self_ref;
    report.merged_dups += stats.merged_dups;

    for entry in entries {
        for sense in entry.senses {
            stmt.execute(params![
                entry.headword,
                entry.headword_norm,
                lang,
                sense.pos,
                target_lang,
                sense.definition,
                "kamus2"
            ])
            .map_err(|e| format!("failed to insert Kamus2 entry '{}': {e}", entry.headword))?;
            report.entries_imported += 1;
        }
    }
    Ok(())
}

/// Import recognized Kamus2 `.dat` files from `dir` inside a single SQLite
/// transaction, preserving any `"pack:*"` rows and rolling back completely on error.
pub fn import_kamus2_directory(db: &DbHandles, dir: &Path) -> Result<Kamus2ImportReport, String> {
    if !dir.is_dir() {
        return Err(format!(
            "Kamus2 directory does not exist: {}",
            dir.display()
        ));
    }

    let mut files: HashMap<String, PathBuf> = HashMap::new();
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read Kamus2 directory '{}': {e}", dir.display()))?;
    for entry in entries {
        let entry = entry
            .map_err(|e| format!("failed to read directory entry in '{}': {e}", dir.display()))?;
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                files.insert(name.to_ascii_lowercase(), path);
            }
        }
    }

    const RECOGNIZED: &[&str] = &[
        "dataen.dat",
        "dataid.dat",
        "datapr.dat",
        "kamus2en.dat",
        "kamus2id.dat",
        "kamus2phrase.dat",
    ];
    if !RECOGNIZED.iter().any(|name| files.contains_key(*name)) {
        return Err(format!(
            "no recognized Kamus2 .dat files found in '{}'",
            dir.display()
        ));
    }

    let mut user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let tx = user
        .transaction()
        .map_err(|e| format!("failed to begin Kamus2 import transaction: {e}"))?;

    tx.execute(
        "DELETE FROM imported_entries WHERE source IN ('kamus2', 'kamus2-user')",
        [],
    )
    .map_err(|e| format!("failed to clear prior kamus2 entries: {e}"))?;
    tx.execute(
        "DELETE FROM imported_phrases WHERE source IN ('kamus2', 'kamus2-user')",
        [],
    )
    .map_err(|e| format!("failed to clear prior kamus2 phrases: {e}"))?;

    let mut report = Kamus2ImportReport::default();

    {
        let mut entry_stmt = tx
            .prepare(
                "INSERT INTO imported_entries (headword, headword_norm, lang, pos, target_lang, definition, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .map_err(|e| format!("failed to prepare imported_entries insert: {e}"))?;
        let mut phrase_stmt = tx
            .prepare(
                "INSERT INTO imported_phrases (text_id, text_en, norm_id, norm_en, source)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .map_err(|e| format!("failed to prepare imported_phrases insert: {e}"))?;

        for (file_key, lang, target_lang) in [
            ("kamus2en.dat", "en", "id"),
            ("kamus2id.dat", "id", "en"),
        ] {
            if let Some(path) = files.get(file_key) {
                let text = read_kamus2_user_text(path)?;
                for (word, translation) in parse_kamus2_user_file(&text) {
                    let headword_norm = normalize_query(&word, true);
                    entry_stmt
                        .execute(params![
                            word,
                            headword_norm,
                            lang,
                            Option::<String>::None,
                            target_lang,
                            translation,
                            "kamus2-user"
                        ])
                        .map_err(|e| {
                            format!("failed to insert user entry from '{}': {e}", path.display())
                        })?;
                    report.user_entries_imported += 1;
                }
            }
        }

        if let Some(path) = files.get("kamus2phrase.dat") {
            let text = read_kamus2_user_text(path)?;
            for (text_id, text_en) in parse_kamus2_user_file(&text) {
                let norm_id = normalize_query(&text_id, true);
                let norm_en = normalize_query(&text_en, true);
                phrase_stmt
                    .execute(params![text_id, text_en, norm_id, norm_en, "kamus2-user"])
                    .map_err(|e| {
                        format!(
                            "failed to insert user phrase from '{}': {e}",
                            path.display()
                        )
                    })?;
                report.user_entries_imported += 1;
            }
        }

        if let Some(path) = files.get("dataen.dat") {
            import_kamus2_dat_entries(path, "en", "id", &mut entry_stmt, &mut report)?;
        }
        if let Some(path) = files.get("dataid.dat") {
            import_kamus2_dat_entries(path, "id", "en", &mut entry_stmt, &mut report)?;
        }

        if let Some(path) = files.get("datapr.dat") {
            let bytes = fs::read(path)
                .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
            let pairs = decode_kamus2_dat(&bytes)
                .map_err(|e| format!("failed to decode '{}': {e}", path.display()))?;
            // In Kamus2 DataPr.dat, part1 is Indonesian and part2 is English.
            for (raw_id, raw_en) in pairs {
                let text_id = raw_id.trim();
                let text_en = raw_en.trim();
                if text_id.is_empty() || text_en.is_empty() {
                    continue;
                }
                if text_id.eq_ignore_ascii_case(text_en) {
                    report.dropped_self_ref += 1;
                    continue;
                }
                let norm_id = normalize_query(text_id, true);
                let norm_en = normalize_query(text_en, true);
                phrase_stmt
                    .execute(params![text_id, text_en, norm_id, norm_en, "kamus2"])
                    .map_err(|e| format!("failed to insert phrase '{}': {e}", text_id))?;
                report.phrases_imported += 1;
            }
        }
    }

    tx.execute("INSERT INTO imported_fts(imported_fts) VALUES('rebuild')", [])
        .map_err(|e| format!("failed to rebuild imported_fts: {e}"))?;
    tx.execute(
        "INSERT INTO imported_phrases_fts(imported_phrases_fts) VALUES('rebuild')",
        [],
    )
    .map_err(|e| format!("failed to rebuild imported_phrases_fts: {e}"))?;
    tx.commit()
        .map_err(|e| format!("failed to commit Kamus2 import transaction: {e}"))?;

    Ok(report)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryItem {
    pub query: String,
    pub query_norm: String,
    pub lang: String,
    pub searched_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BookmarkItem {
    pub headword: String,
    pub headword_norm: String,
    pub lang: String,
    pub created_at: i64,
}

/// Record a search query in `history`, deduplicating by `query_norm` and trimming
/// oldest entries beyond `max_items`.
pub fn record_history(
    db: &DbHandles,
    query: &str,
    lang: &str,
    max_items: usize,
) -> Result<(), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let mut query_norm = normalize_query(trimmed, true);
    if query_norm.is_empty() {
        query_norm = normalize_query(trimmed, false);
    }
    if query_norm.is_empty() {
        return Ok(());
    }
    let lang_norm = {
        let l = lang.trim().to_ascii_lowercase();
        if l.is_empty() {
            "auto".to_string()
        } else {
            l
        }
    };

    let mut user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let tx = user
        .transaction()
        .map_err(|e| format!("failed to begin history transaction: {e}"))?;

    if max_items == 0 {
        tx.execute("DELETE FROM history", [])
            .map_err(|e| format!("failed to clear history when max_items=0: {e}"))?;
        tx.commit()
            .map_err(|e| format!("failed to commit history clear: {e}"))?;
        return Ok(());
    }

    let max_ts: Option<i64> = tx
        .query_row("SELECT MAX(searched_at) FROM history", [], |r| r.get(0))
        .map_err(|e| format!("failed to query max history timestamp: {e}"))?;
    let now_ms = unix_timestamp_ms();
    let searched_at = match max_ts {
        Some(prev) if prev >= now_ms => prev + 1,
        _ => now_ms,
    };

    tx.execute(
        "INSERT INTO history (query, query_norm, lang, searched_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(query_norm) DO UPDATE SET
             query = excluded.query,
             lang = excluded.lang,
             searched_at = excluded.searched_at",
        params![trimmed, query_norm, lang_norm, searched_at],
    )
    .map_err(|e| format!("failed to upsert history: {e}"))?;

    tx.execute(
        "DELETE FROM history
         WHERE id NOT IN (
             SELECT id FROM history
             ORDER BY searched_at DESC, id DESC
             LIMIT ?1
         )",
        params![max_items as i64],
    )
    .map_err(|e| format!("failed to trim history: {e}"))?;

    tx.commit()
        .map_err(|e| format!("failed to commit history transaction: {e}"))?;
    Ok(())
}

/// Retrieve search history ordered either alphabetically or by most recent search.
pub fn get_history(db: &DbHandles, sort_alpha: bool) -> Result<Vec<HistoryItem>, String> {
    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let sql = if sort_alpha {
        "SELECT query, query_norm, lang, searched_at
         FROM history
         ORDER BY query_norm ASC, searched_at DESC"
    } else {
        "SELECT query, query_norm, lang, searched_at
         FROM history
         ORDER BY searched_at DESC, id DESC"
    };
    let mut stmt = user
        .prepare(sql)
        .map_err(|e| format!("failed to prepare history query: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(HistoryItem {
                query: r.get(0)?,
                query_norm: r.get(1)?,
                lang: r.get(2)?,
                searched_at: r.get(3)?,
            })
        })
        .map_err(|e| format!("failed to query history: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("failed to read history row: {e}"))?;
    Ok(rows)
}

/// Clear all search history rows.
pub fn clear_history(db: &DbHandles) -> Result<(), String> {
    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    user.execute("DELETE FROM history", [])
        .map_err(|e| format!("failed to clear history: {e}"))?;
    Ok(())
}

/// Toggle a bookmark for `(headword_norm, lang)`, returning `true` if added or
/// `false` if removed.
pub fn toggle_bookmark(db: &DbHandles, headword: &str, lang: &str) -> Result<bool, String> {
    let trimmed = headword.trim();
    if trimmed.is_empty() {
        return Err("headword cannot be empty".to_string());
    }
    let headword_norm = normalize_query(trimmed, true);
    if headword_norm.is_empty() {
        return Err("headword normalizes to empty".to_string());
    }
    let lang_norm = lang.trim().to_ascii_lowercase();
    if lang_norm.is_empty() {
        return Err("lang cannot be empty".to_string());
    }

    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let deleted = user
        .execute(
            "DELETE FROM bookmarks WHERE headword_norm = ?1 AND lang = ?2",
            params![headword_norm, lang_norm],
        )
        .map_err(|e| format!("failed to remove bookmark: {e}"))?;
    if deleted > 0 {
        return Ok(false);
    }

    let created_at = unix_timestamp_ms();
    user.execute(
        "INSERT INTO bookmarks (headword, headword_norm, lang, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![trimmed, headword_norm, lang_norm, created_at],
    )
    .map_err(|e| format!("failed to insert bookmark: {e}"))?;
    Ok(true)
}

/// List all bookmarks ordered by most recently created.
pub fn list_bookmarks(db: &DbHandles) -> Result<Vec<BookmarkItem>, String> {
    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let mut stmt = user
        .prepare(
            "SELECT headword, headword_norm, lang, created_at
             FROM bookmarks
             ORDER BY created_at DESC, id DESC",
        )
        .map_err(|e| format!("failed to prepare bookmarks query: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(BookmarkItem {
                headword: r.get(0)?,
                headword_norm: r.get(1)?,
                lang: r.get(2)?,
                created_at: r.get(3)?,
            })
        })
        .map_err(|e| format!("failed to query bookmarks: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("failed to read bookmark row: {e}"))?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    use rusqlite::Connection;

    use crate::db::open_databases;

    struct Nrv2eLiteralWriter {
        buf: Vec<u8>,
        bb_pos: usize,
        bc: u8,
    }

    impl Nrv2eLiteralWriter {
        fn new() -> Self {
            Self {
                buf: Vec::new(),
                bb_pos: 0,
                bc: 0,
            }
        }

        fn put_bit(&mut self, bit: u8) {
            if self.bc == 0 {
                self.bb_pos = self.buf.len();
                self.buf.push(0);
                self.bc = 8;
            }
            self.bc -= 1;
            if (bit & 1) != 0 {
                self.buf[self.bb_pos] |= 1 << self.bc;
            }
        }

        fn encode(raw: &[u8]) -> Vec<u8> {
            let mut w = Self::new();
            for &b in raw {
                w.put_bit(1);
                w.buf.push(b);
            }
            // NRV2E EOF marker (0xFFFFFFFF offset)
            for _ in 0..4 {
                w.put_bit(0);
            }
            for _ in 0..10 {
                w.put_bit(1);
                w.put_bit(0);
                w.put_bit(0);
            }
            w.put_bit(1);
            w.put_bit(0);
            w.put_bit(1);
            w.put_bit(0);
            w.put_bit(1);
            w.buf.push(0xFF);
            w.buf
        }
    }

    fn build_kamus2_section(lines: &[&str]) -> Vec<u8> {
        let joined = lines.join("\r\n");
        let raw = joined.as_bytes();
        let compressed = Nrv2eLiteralWriter::encode(raw);
        let mut sec = Vec::new();
        sec.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        sec.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        sec.extend_from_slice(&compressed);
        sec
    }

    fn build_kamus2_dat(part1_lines: &[&str], part2_lines: &[&str], magic: u32) -> Vec<u8> {
        let p1 = build_kamus2_section(part1_lines);
        let p2 = build_kamus2_section(part2_lines);
        let mut out = Vec::new();
        out.extend_from_slice(&p1);
        out.extend_from_slice(&p2);
        out.extend_from_slice(&(p1.len() as u32).to_le_bytes());
        out.extend_from_slice(&(p2.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&magic.to_le_bytes());
        out
    }

    fn test_tmp_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("working")
            .join("test-tmp")
            .join(name);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).expect("create test tmp dir");
        dir
    }

    fn setup_test_db(name: &str) -> (PathBuf, DbHandles) {
        let dir = test_tmp_dir(name);
        let core_path = dir.join("core.db");
        let override_path = dir.join("core-override.db");
        let user_path = dir.join("user.db");

        let schema_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("pipeline")
            .join("schema.sql");
        let schema = fs::read_to_string(&schema_path).expect("read pipeline/schema.sql");
        let conn = Connection::open(&core_path).expect("create core db");
        conn.execute_batch(&schema).expect("apply schema.sql");
        drop(conn);

        let handles = open_databases(&core_path, &override_path, &user_path)
            .expect("open_databases should succeed");
        (dir, handles)
    }

    #[test]
    fn test_settings_atomic_roundtrip_and_clamping() {
        let dir = test_tmp_dir("task5_settings");
        let settings_path = dir.join("nested").join("settings.json");

        // Missing file falls back to defaults
        let initial = load_settings(&settings_path);
        assert_eq!(initial, AppSettings::default());

        let mut custom = AppSettings::default();
        custom.theme = "dark".to_string();
        custom.opacity = 5.0;
        custom.words_before = 999;
        custom.max_history = 500;

        save_settings(&settings_path, &custom).expect("save_settings should succeed");

        let tmp_leftover = PathBuf::from(format!("{}.tmp", settings_path.display()));
        assert!(
            !tmp_leftover.exists(),
            "leftover .tmp file must not exist: {}",
            tmp_leftover.display()
        );

        let reloaded = load_settings(&settings_path);
        assert_eq!(reloaded.theme, "dark");
        assert!((reloaded.opacity - 1.0).abs() < f64::EPSILON);
        assert_eq!(reloaded.words_before, 50);
        assert_eq!(reloaded.max_history, 200);

        // Corrupt JSON falls back to defaults
        fs::write(&settings_path, b"{not valid json").expect("write corrupt settings");
        assert_eq!(load_settings(&settings_path), AppSettings::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_custom_words_export_and_pack_import_roundtrip() {
        let (dir, db) = setup_test_db("task5_custom_pack");

        let id1 = upsert_custom_word(
            &db,
            CustomWordInput {
                id: None,
                headword: "  Sandiwarà  ".to_string(),
                lang: "id".to_string(),
                ipa: Some("san.di.wa.ra".to_string()),
                pos: Some("noun".to_string()),
                target_lang: "en".to_string(),
                definition: "stage play; drama".to_string(),
                examples: vec!["Dia menonton sandiwara.".to_string()],
                tags: vec!["culture".to_string()],
            },
        )
        .expect("insert custom word 1");

        let _id2 = upsert_custom_word(
            &db,
            CustomWordInput {
                id: None,
                headword: "serendipity".to_string(),
                lang: "en".to_string(),
                ipa: None,
                pos: Some("noun".to_string()),
                target_lang: "id".to_string(),
                definition: "kebetulan yang menyenangkan".to_string(),
                examples: vec![],
                tags: vec!["vocab".to_string()],
            },
        )
        .expect("insert custom word 2");

        let words = list_custom_words(&db).expect("list_custom_words");
        assert_eq!(words.len(), 2);
        let w1 = words.iter().find(|w| w.id == id1).expect("word 1 present");
        assert_eq!(w1.headword_norm, "sandiwara");

        let export_path = dir.join("exported.jsonl");
        let exported_count =
            export_custom_words_jsonl(&db, &export_path).expect("export_custom_words_jsonl");
        assert_eq!(exported_count, 2);
        assert!(export_path.is_file());

        // Delete one custom word to verify delete_custom_word works while exported file stays intact
        delete_custom_word(&db, id1).expect("delete_custom_word");
        assert_eq!(list_custom_words(&db).expect("list after delete").len(), 1);

        // Import exported JSONL back as a vocab pack
        let jsonl_report =
            import_vocab_pack(&db, &export_path).expect("import jsonl vocab pack");
        assert_eq!(jsonl_report.inserted, 2);
        assert_eq!(jsonl_report.source_label, "pack:exported.jsonl");

        // Also import a .tsv pack
        let tsv_path = dir.join("extra_terms.tsv");
        fs::write(
            &tsv_path,
            "katalis\tcatalyst\tid\tnoun\ngrit\tketabahan\n\tempty headword\n",
        )
        .expect("write tsv pack");
        let tsv_report = import_vocab_pack(&db, &tsv_path).expect("import tsv vocab pack");
        assert_eq!(tsv_report.inserted, 2);
        assert_eq!(tsv_report.skipped_empty, 1);
        assert_eq!(tsv_report.source_label, "pack:extra_terms.tsv");

        // Malformed pack rolls back completely without adding partial rows
        let bad_pack = dir.join("broken.jsonl");
        fs::write(
            &bad_pack,
            "{\"headword\":\"valid\",\"lang\":\"en\",\"definition\":\"sah\"}\n{not json}\n",
        )
        .expect("write bad pack");
        assert!(import_vocab_pack(&db, &bad_pack).is_err());

        // Verify imported_entries and imported_fts work and partial bad_pack was rolled back
        {
            let user = db.user.lock().expect("lock user");
            let total: i64 = user
                .query_row("SELECT COUNT(*) FROM imported_entries", [], |r| r.get(0))
                .expect("count imported_entries");
            assert_eq!(total, 4);

            let fts_hits: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_fts WHERE imported_fts MATCH 'sandiwara*'",
                    [],
                    |r| r.get(0),
                )
                .expect("query imported_fts");
            assert_eq!(fts_hits, 1);

            let tsv_fts_hits: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_fts WHERE imported_fts MATCH 'katalis*'",
                    [],
                    |r| r.get(0),
                )
                .expect("query imported_fts for tsv");
            assert_eq!(tsv_fts_hits, 1);
        }

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_kamus2_import_rolls_back_on_corrupt_dat() {
        let (dir, db) = setup_test_db("task5_corrupt_db");
        let kamus_dir = test_tmp_dir("task5_corrupt");

        // Pre-seed an existing "pack:test.jsonl" row in imported_entries
        {
            let user = db.user.lock().expect("lock user");
            user.execute(
                "INSERT INTO imported_entries (headword, headword_norm, lang, pos, target_lang, definition, source)
                 VALUES ('keepme', 'keepme', 'en', 'noun', 'id', 'tetap ada', 'pack:test.jsonl')",
                [],
            )
            .expect("seed pack row");
        }

        // Valid Kamus2en.dat + corrupt DataEn.dat
        fs::write(
            kamus_dir.join("Kamus2en.dat"),
            "alpha=alfa\r\nbeta=beta def\r\n",
        )
        .expect("write Kamus2en.dat");
        fs::write(kamus_dir.join("DataEn.dat"), b"not a valid kamus2 dat file")
            .expect("write corrupt DataEn.dat");

        let res = import_kamus2_directory(&db, &kamus_dir);
        assert!(res.is_err(), "corrupt DataEn.dat must fail import");

        {
            let user = db.user.lock().expect("lock user");
            let kamus_rows: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_entries WHERE source IN ('kamus2', 'kamus2-user')",
                    [],
                    |r| r.get(0),
                )
                .expect("count kamus2 rows");
            assert_eq!(
                kamus_rows, 0,
                "Kamus2en.dat inserts must be rolled back completely"
            );

            let pack_rows: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_entries WHERE source = 'pack:test.jsonl'",
                    [],
                    |r| r.get(0),
                )
                .expect("count pack rows");
            assert_eq!(pack_rows, 1, "existing pack row must remain untouched");
        }

        drop(db);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&kamus_dir);
    }

    #[test]
    fn test_kamus2_import_success_and_preserves_packs() {
        let (dir, db) = setup_test_db("task5_kamus2_ok_db");
        let kamus_dir = test_tmp_dir("task5_kamus2_ok");

        // Pre-seed a pack entry and an old kamus2 entry to verify pack preservation + kamus2 replacement
        {
            let user = db.user.lock().expect("lock user");
            user.execute(
                "INSERT INTO imported_entries (headword, headword_norm, lang, pos, target_lang, definition, source)
                 VALUES ('keeppack', 'keeppack', 'en', 'noun', 'id', 'paket', 'pack:keep.jsonl')",
                [],
            )
            .expect("seed pack");
            user.execute(
                "INSERT INTO imported_entries (headword, headword_norm, lang, pos, target_lang, definition, source)
                 VALUES ('stale', 'stale', 'en', NULL, 'id', 'lama', 'kamus2')",
                [],
            )
            .expect("seed old kamus2");
        }

        // Case-insensitive filename Dataen.dat
        let data_en = build_kamus2_dat(
            &["apple", "selfref"],
            &["kb. apel", "selfref"],
            0x4126_61fc,
        );
        fs::write(kamus_dir.join("Dataen.dat"), data_en).expect("write Dataen.dat");

        // DataPr.dat (part1 = Indonesian, part2 = English)
        let data_pr = build_kamus2_dat(
            &["selamat pagi", "sama"],
            &["good morning", "sama"],
            0x4126_5cee,
        );
        fs::write(kamus_dir.join("DataPr.dat"), data_pr).expect("write DataPr.dat");

        fs::write(kamus_dir.join("Kamus2en.dat"), "customk2=definisi\r\n")
            .expect("write Kamus2en.dat");
        fs::write(kamus_dir.join("Kamus2phrase.dat"), "terima kasih=thank you\r\n")
            .expect("write Kamus2phrase.dat");

        let report =
            import_kamus2_directory(&db, &kamus_dir).expect("import_kamus2_directory");
        assert_eq!(report.entries_imported, 1);
        assert_eq!(report.phrases_imported, 1);
        assert_eq!(report.user_entries_imported, 2);
        assert_eq!(report.dropped_self_ref, 2);

        {
            let user = db.user.lock().expect("lock user");
            let stale_count: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_entries WHERE headword = 'stale'",
                    [],
                    |r| r.get(0),
                )
                .expect("count stale");
            assert_eq!(stale_count, 0);

            let pack_count: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_entries WHERE source = 'pack:keep.jsonl'",
                    [],
                    |r| r.get(0),
                )
                .expect("count pack");
            assert_eq!(pack_count, 1);

            let fts_apple: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_fts WHERE imported_fts MATCH 'apple'",
                    [],
                    |r| r.get(0),
                )
                .expect("fts apple");
            assert_eq!(fts_apple, 1);

            let fts_phrase: i64 = user
                .query_row(
                    "SELECT COUNT(*) FROM imported_phrases_fts WHERE imported_phrases_fts MATCH 'morning'",
                    [],
                    |r| r.get(0),
                )
                .expect("fts phrase");
            assert_eq!(fts_phrase, 1);
        }

        drop(db);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&kamus_dir);
    }

    #[test]
    fn test_history_dedup_cap_and_bookmarks_toggle() {
        let (dir, db) = setup_test_db("task5_history_bookmarks");

        for q in ["zebra", "apple", "mango", "banana", "cherry"] {
            record_history(&db, q, "en", 3).expect("record_history");
        }
        // Repeat an older query still within cap 3 so its recency moves to top without duplicating
        record_history(&db, "mango", "en", 3).expect("repeat mango");

        let hist_recent = get_history(&db, false).expect("get_history recent");
        assert_eq!(hist_recent.len(), 3);
        let recent_norms: Vec<&str> = hist_recent.iter().map(|h| h.query_norm.as_str()).collect();
        assert_eq!(recent_norms, vec!["mango", "cherry", "banana"]);

        let hist_alpha = get_history(&db, true).expect("get_history alpha");
        let alpha_norms: Vec<&str> = hist_alpha.iter().map(|h| h.query_norm.as_str()).collect();
        assert_eq!(alpha_norms, vec!["banana", "cherry", "mango"]);

        clear_history(&db).expect("clear_history");
        assert!(get_history(&db, false).expect("after clear").is_empty());

        // Bookmarks toggle add -> list -> remove
        let added = toggle_bookmark(&db, "  À la ", "en").expect("add bookmark");
        assert!(added);
        let list1 = list_bookmarks(&db).expect("list_bookmarks 1");
        assert_eq!(list1.len(), 1);
        assert_eq!(list1[0].headword_norm, "a la");
        assert_eq!(list1[0].lang, "en");

        let removed = toggle_bookmark(&db, "a la", "en").expect("remove bookmark");
        assert!(!removed);
        let list2 = list_bookmarks(&db).expect("list_bookmarks 2");
        assert!(list2.is_empty());

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }
}
