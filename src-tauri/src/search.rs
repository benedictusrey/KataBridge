use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex, OnceLock};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::DbHandles;
use crate::morphology::{english_lemma_candidates, indonesian_stem_candidates, normalize_query};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Direction {
    #[serde(alias = "auto", alias = "AUTO")]
    Auto,
    #[serde(alias = "en-id", alias = "EN-ID", alias = "en_id")]
    EnToId,
    #[serde(alias = "id-en", alias = "ID-EN", alias = "id_en")]
    IdToEn,
}

impl FromStr for Direction {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "en-id" | "en_id" | "entoid" => Ok(Self::EnToId),
            "id-en" | "id_en" | "idtoen" => Ok(Self::IdToEn),
            other => Err(format!("invalid search direction: '{other}'")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchOptions {
    pub words_before: usize,
    pub words_after: usize,
    pub show_phrases: bool,
    pub show_contains: bool,
    pub max_contains: usize,
    pub strip_edge_punct: bool,
    pub show_id_monolingual: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            words_before: 2,
            words_after: 8,
            show_phrases: true,
            show_contains: true,
            max_contains: 10,
            strip_edge_punct: true,
            show_id_monolingual: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SenseItem {
    pub pos: Option<String>,
    pub target_lang: String,
    pub definition: String,
    pub examples: Vec<String>,
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
    pub tags: Vec<String>,
    pub origin: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FormItem {
    pub form: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KbbiSensePreview {
    pub pos: Option<String>,
    pub definition: String,
    pub examples: Vec<String>,
    pub tags: Vec<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KbbiExplanation {
    pub term: String,
    pub headword: String,
    pub ipa: Option<String>,
    pub source: String,
    pub senses: Vec<KbbiSensePreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EntryDetail {
    pub id: i64,
    pub headword: String,
    pub headword_norm: String,
    pub lang: String,
    pub ipa: Option<String>,
    pub etymology: Option<String>,
    pub source: String,
    pub origin: String,
    pub is_bookmarked: bool,
    pub senses: Vec<SenseItem>,
    pub forms: Vec<FormItem>,
    #[serde(default)]
    pub kbbi_explanations: Vec<KbbiExplanation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NeighborItem {
    pub id: i64,
    pub headword: String,
    pub headword_norm: String,
    pub lang: String,
    pub origin: String,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PhraseItem {
    pub text_id: String,
    pub text_en: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchResponse {
    pub query: String,
    pub query_norm: String,
    pub resolved_direction: String,
    pub resolved_root: Option<String>,
    pub exact_entry: Option<EntryDetail>,
    pub neighbors: Vec<NeighborItem>,
    pub phrases: Vec<PhraseItem>,
    pub contains: Vec<NeighborItem>,
    pub suggestions: Vec<String>,
    pub alternate_lang_match: Option<String>,
}

/// Compute Levenshtein edit distance between `a` and `b`, returning `None` early
/// if the distance exceeds `max_dist`.
pub fn bounded_levenshtein(a: &str, b: &str, max_dist: usize) -> Option<usize> {
    if a.is_ascii() && b.is_ascii() {
        let ab = a.as_bytes();
        let bb = b.as_bytes();
        let m = ab.len();
        let n = bb.len();
        if m.abs_diff(n) > max_dist {
            return None;
        }
        if max_dist == 0 {
            return if ab == bb { Some(0) } else { None };
        }
        if m == 0 {
            return Some(n);
        }
        if n == 0 {
            return Some(m);
        }
        if n < 64 {
            let mut prev = [0usize; 64];
            let mut curr = [0usize; 64];
            for (j, slot) in prev[..=n].iter_mut().enumerate() {
                *slot = j;
            }
            for i in 1..=m {
                curr[0] = i;
                let mut row_min = i;
                let a_ch = ab[i - 1];
                for j in 1..=n {
                    let cost = usize::from(a_ch != bb[j - 1]);
                    let val = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
                    curr[j] = val;
                    if val < row_min {
                        row_min = val;
                    }
                }
                if row_min > max_dist {
                    return None;
                }
                prev[..=n].copy_from_slice(&curr[..=n]);
            }
            let dist = prev[n];
            return if dist <= max_dist { Some(dist) } else { None };
        }
    }

    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();

    if m.abs_diff(n) > max_dist {
        return None;
    }
    if max_dist == 0 {
        return if a_chars == b_chars { Some(0) } else { None };
    }
    if m == 0 {
        return Some(n);
    }
    if n == 0 {
        return Some(m);
    }

    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];

    for i in 1..=m {
        curr[0] = i;
        let mut row_min = curr[0];
        let a_ch = a_chars[i - 1];
        for j in 1..=n {
            let cost = usize::from(a_ch != b_chars[j - 1]);
            let val = (prev[j] + 1)
                .min(curr[j - 1] + 1)
                .min(prev[j - 1] + cost);
            curr[j] = val;
            if val < row_min {
                row_min = val;
            }
        }
        if row_min > max_dist {
            return None;
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let dist = prev[n];
    if dist <= max_dist {
        Some(dist)
    } else {
        None
    }
}

fn parse_json_str_vec(raw: Option<String>) -> Vec<String> {
    match raw {
        Some(s) if !s.trim().is_empty() => serde_json::from_str::<Vec<String>>(&s).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn allowed_langs(dir: Direction) -> &'static [&'static str] {
    match dir {
        Direction::Auto => &["en", "id"],
        Direction::EnToId => &["en"],
        Direction::IdToEn => &["id"],
    }
}

fn direction_label_for_lang(lang: &str) -> String {
    match lang {
        "en" => "en-id".to_string(),
        "id" => "id-en".to_string(),
        _ => "auto".to_string(),
    }
}

fn is_bookmarked(user: &Connection, headword_norm: &str, lang: &str) -> Result<bool, String> {
    user.query_row(
        "SELECT 1 FROM bookmarks WHERE headword_norm = ?1 AND lang = ?2 LIMIT 1",
        params![headword_norm, lang],
        |_| Ok(()),
    )
    .optional()
    .map(|opt| opt.is_some())
    .map_err(|e| format!("failed to check bookmark: {e}"))
}

struct CoreEntryRow {
    id: i64,
    headword: String,
    headword_norm: String,
    lang: String,
    ipa: Option<String>,
    etymology: Option<String>,
    source: String,
}

fn fetch_core_entry_row_by_id(core: &Connection, id: i64) -> Result<Option<CoreEntryRow>, String> {
    core.query_row(
        "SELECT id, headword, headword_norm, lang, ipa, etymology, source
         FROM entries WHERE id = ?1",
        params![id],
        |r| {
            Ok(CoreEntryRow {
                id: r.get(0)?,
                headword: r.get(1)?,
                headword_norm: r.get(2)?,
                lang: r.get(3)?,
                ipa: r.get(4)?,
                etymology: r.get(5)?,
                source: r.get(6)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("failed to query core entry by id {id}: {e}"))
}

fn fetch_core_entry_row_by_norm_lang(
    core: &Connection,
    norm: &str,
    lang: &str,
) -> Result<Option<CoreEntryRow>, String> {
    core.query_row(
        "SELECT id, headword, headword_norm, lang, ipa, etymology, source
         FROM entries
         WHERE headword_norm = ?1 AND lang = ?2
         ORDER BY EXISTS(SELECT 1 FROM senses s WHERE s.entry_id = entries.id) DESC, id ASC
         LIMIT 1",
        params![norm, lang],
        |r| {
            Ok(CoreEntryRow {
                id: r.get(0)?,
                headword: r.get(1)?,
                headword_norm: r.get(2)?,
                lang: r.get(3)?,
                ipa: r.get(4)?,
                etymology: r.get(5)?,
                source: r.get(6)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("failed to query core entry '{norm}' ({lang}): {e}"))
}

static FORMS_CACHE: OnceLock<
    Mutex<Option<(PathBuf, u64, Option<std::time::SystemTime>, Arc<HashMap<i64, Vec<FormItem>>>)>>,
> = OnceLock::new();

static FORMS_ENTRY_INDEX_CACHE: OnceLock<
    Mutex<HashMap<(PathBuf, u64, Option<std::time::SystemTime>), bool>>,
> = OnceLock::new();

static SENSES_SOURCE_COL_CACHE: OnceLock<
    Mutex<HashMap<(PathBuf, u64, Option<std::time::SystemTime>), bool>>,
> = OnceLock::new();

fn core_db_cache_key(
    db: &DbHandles,
) -> Result<(PathBuf, u64, Option<std::time::SystemTime>), String> {
    let core_path = db
        .core_path
        .lock()
        .map_err(|_| "core_path mutex poisoned".to_string())?
        .clone();
    let meta = std::fs::metadata(&core_path).ok();
    let file_len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = meta.and_then(|m| m.modified().ok());
    Ok((core_path, file_len, modified))
}

fn has_senses_source_col(db: &DbHandles) -> Result<bool, String> {
    let key = core_db_cache_key(db)?;
    let cache = SENSES_SOURCE_COL_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache
            .lock()
            .map_err(|_| "senses source cache mutex poisoned".to_string())?;
        if let Some(&has_col) = guard.get(&key) {
            return Ok(has_col);
        }
    }

    let has_col = {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        core.query_row(
            "SELECT 1 FROM pragma_table_info('senses') WHERE name = 'source' LIMIT 1",
            [],
            |_| Ok(()),
        )
        .optional()
        .map_err(|e| format!("failed to check senses.source column: {e}"))?
        .is_some()
    };

    let mut guard = cache
        .lock()
        .map_err(|_| "senses source cache mutex poisoned".to_string())?;
    guard.insert(key, has_col);
    Ok(has_col)
}

fn fetch_core_senses(
    core: &Connection,
    entry_id: i64,
    has_sense_source: bool,
) -> Result<Vec<SenseItem>, String> {
    let sql = if has_sense_source {
        "SELECT pos, target_lang, definition, examples_json, synonyms_json, antonyms_json, tags_json, source
         FROM senses
         WHERE entry_id = ?1
         ORDER BY CASE WHEN target_lang = 'id' AND source = 'kbbi_v6' THEN 0 ELSE 1 END, sense_order ASC, id ASC"
    } else {
        "SELECT pos, target_lang, definition, examples_json, synonyms_json, antonyms_json, tags_json
         FROM senses
         WHERE entry_id = ?1
         ORDER BY sense_order ASC, id ASC"
    };

    let mut sense_stmt = core
        .prepare_cached(sql)
        .map_err(|e| format!("failed to prepare core senses query: {e}"))?;

    let senses = sense_stmt
        .query_map(params![entry_id], |r| {
            let examples_raw: Option<String> = r.get(3)?;
            let synonyms_raw: Option<String> = r.get(4)?;
            let antonyms_raw: Option<String> = r.get(5)?;
            let tags_raw: Option<String> = r.get(6)?;
            let source: String = if has_sense_source {
                r.get(7)?
            } else {
                String::new()
            };
            Ok(SenseItem {
                pos: r.get(0)?,
                target_lang: r.get(1)?,
                definition: r.get(2)?,
                examples: parse_json_str_vec(examples_raw),
                synonyms: parse_json_str_vec(synonyms_raw),
                antonyms: parse_json_str_vec(antonyms_raw),
                tags: parse_json_str_vec(tags_raw),
                origin: "core".to_string(),
                source,
            })
        })
        .map_err(|e| format!("failed to query core senses: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("failed to read core sense row: {e}"))?;

    Ok(senses)
}

fn strip_parentheticals(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn hydrate_kbbi_explanations_for_en(
    core: &Connection,
    entry: &EntryDetail,
    has_sense_source: bool,
) -> Vec<KbbiExplanation> {
    if entry.lang != "en" || !entry.senses.iter().any(|s| s.target_lang == "id") {
        return Vec::new();
    }

    let mut seen_norms: HashSet<String> = HashSet::new();
    let mut candidates: Vec<(String, String, usize)> = Vec::new();
    for sense in &entry.senses {
        if sense.target_lang != "id" {
            continue;
        }
        let cleaned = strip_parentheticals(&sense.definition);
        for part in cleaned.split(|c| c == ';' || c == ',') {
            let raw_piece = part.trim();
            if raw_piece.is_empty() {
                continue;
            }
            let term_norm = normalize_query(raw_piece, true);
            if term_norm.is_empty()
                || term_norm.chars().count() < 2
                || term_norm == entry.headword_norm
            {
                continue;
            }
            let word_count = term_norm.split_whitespace().count();
            if word_count > 4 {
                continue;
            }
            if seen_norms.insert(term_norm.clone()) {
                candidates.push((raw_piece.to_string(), term_norm, word_count));
                if candidates.len() >= 32 {
                    break;
                }
            }
        }
        if candidates.len() >= 32 {
            break;
        }
    }

    if candidates.is_empty() {
        return Vec::new();
    }

    // Prioritize concise 1-2 word candidates over 3-4 word phrases while keeping sense order.
    candidates.sort_by_key(|(_, _, wc)| usize::from(*wc > 2));
    candidates.truncate(14);

    let Ok(mut entry_stmt) = core.prepare_cached(
        "SELECT id, headword, ipa, source
         FROM entries
         WHERE headword_norm = ?1 AND lang = 'id'
         ORDER BY EXISTS(SELECT 1 FROM senses s WHERE s.entry_id = entries.id AND s.target_lang = 'id') DESC, id ASC
         LIMIT 1",
    ) else {
        return Vec::new();
    };
    let Ok(mut form_stmt) = core.prepare_cached(
        "SELECT e.id, e.headword, e.ipa, e.source
         FROM forms f
         JOIN entries e ON e.id = f.entry_id
         WHERE f.form_norm = ?1 AND e.lang = 'id'
         LIMIT 1",
    ) else {
        return Vec::new();
    };
    let sense_sql = if has_sense_source {
        "SELECT pos, definition, examples_json, tags_json, source
         FROM senses
         WHERE entry_id = ?1 AND target_lang = 'id'
         ORDER BY CASE WHEN source = 'kbbi_v6' THEN 0 ELSE 1 END, sense_order ASC, id ASC
         LIMIT 6"
    } else {
        "SELECT pos, definition, examples_json, tags_json
         FROM senses
         WHERE entry_id = ?1 AND target_lang = 'id'
         ORDER BY sense_order ASC, id ASC
         LIMIT 6"
    };
    let Ok(mut sense_stmt) = core.prepare_cached(sense_sql) else {
        return Vec::new();
    };

    let map_entry_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(i64, String, Option<String>, String)> {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    };

    let mut explanations: Vec<KbbiExplanation> = Vec::new();
    let mut seen_entry_ids: HashSet<i64> = HashSet::new();

    for (raw_piece, term_norm, _) in candidates {
        if explanations.len() >= 4 {
            break;
        }
        let mut matched = entry_stmt
            .query_row(params![&term_norm], map_entry_row)
            .optional()
            .ok()
            .flatten();

        if matched.is_none() && !term_norm.contains(' ') {
            matched = form_stmt
                .query_row(params![&term_norm], map_entry_row)
                .optional()
                .ok()
                .flatten();

            if matched.is_none() && explanations.len() < 2 {
                for stem in indonesian_stem_candidates(&term_norm).into_iter().take(4) {
                    if let Some(hit) = entry_stmt
                        .query_row(params![&stem], map_entry_row)
                        .optional()
                        .ok()
                        .flatten()
                    {
                        matched = Some(hit);
                        break;
                    }
                }
            }
        }

        let Some((entry_id, headword, ipa, entry_source)) = matched else {
            continue;
        };
        if !seen_entry_ids.insert(entry_id) {
            continue;
        }

        let mut previews: Vec<KbbiSensePreview> = Vec::new();
        if let Ok(rows) = sense_stmt.query_map(params![entry_id], |r| {
            let examples_raw: Option<String> = r.get(2)?;
            let tags_raw: Option<String> = r.get(3)?;
            let source: String = if has_sense_source {
                r.get(4)?
            } else {
                String::new()
            };
            Ok(KbbiSensePreview {
                pos: r.get(0)?,
                definition: r.get(1)?,
                examples: parse_json_str_vec(examples_raw),
                tags: parse_json_str_vec(tags_raw),
                source,
            })
        }) {
            for preview in rows.flatten() {
                if normalize_query(&preview.definition, true) == term_norm {
                    continue;
                }
                previews.push(preview);
                if previews.len() >= 3 {
                    break;
                }
            }
        }

        if previews.is_empty() {
            continue;
        }

        let top_source = if !previews[0].source.is_empty() {
            previews[0].source.clone()
        } else {
            entry_source
        };
        explanations.push(KbbiExplanation {
            term: raw_piece,
            headword,
            ipa,
            source: top_source,
            senses: previews,
        });
    }

    explanations
}

fn has_forms_entry_index(
    db: &DbHandles,
    core_path: &PathBuf,
    file_len: u64,
    modified: Option<std::time::SystemTime>,
) -> Result<bool, String> {
    let idx_cache = FORMS_ENTRY_INDEX_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (core_path.clone(), file_len, modified);
    {
        let guard = idx_cache
            .lock()
            .map_err(|_| "forms index cache mutex poisoned".to_string())?;
        if let Some(&has_idx) = guard.get(&key) {
            return Ok(has_idx);
        }
    }

    let has_idx = {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        core.query_row(
            "SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_forms_entry' LIMIT 1",
            [],
            |_| Ok(()),
        )
        .optional()
        .map_err(|e| format!("failed to check idx_forms_entry: {e}"))?
        .is_some()
    };

    let mut guard = idx_cache
        .lock()
        .map_err(|_| "forms index cache mutex poisoned".to_string())?;
    guard.insert(key, has_idx);
    Ok(has_idx)
}

fn fetch_core_forms_cached(db: &DbHandles, entry_id: i64) -> Result<Vec<FormItem>, String> {
    let (core_path, file_len, modified) = core_db_cache_key(db)?;

    if has_forms_entry_index(db, &core_path, file_len, modified)? {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let mut stmt = core
            .prepare_cached(
                "SELECT form_norm, form_label FROM forms WHERE entry_id = ?1 ORDER BY form_norm ASC LIMIT 32",
            )
            .map_err(|e| format!("failed to prepare indexed forms query: {e}"))?;
        let rows = stmt
            .query_map(params![entry_id], |r| {
                Ok(FormItem {
                    form: r.get(0)?,
                    label: r.get(1)?,
                })
            })
            .map_err(|e| format!("failed to query indexed forms: {e}"))?;
        return rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read indexed form row: {e}"));
    }

    let cache = FORMS_CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cache
            .lock()
            .map_err(|_| "forms cache mutex poisoned".to_string())?;
        if let Some((ref cached_path, cached_len, cached_mod, ref map)) = *guard {
            if cached_path == &core_path && cached_len == file_len && cached_mod == modified {
                return Ok(map.get(&entry_id).cloned().unwrap_or_default());
            }
        }
    }

    let map: HashMap<i64, Vec<FormItem>> = {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let mut stmt = core
            .prepare("SELECT entry_id, form_norm, form_label FROM forms ORDER BY form_norm ASC")
            .map_err(|e| format!("failed to prepare forms cache query: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    FormItem {
                        form: r.get(1)?,
                        label: r.get(2)?,
                    },
                ))
            })
            .map_err(|e| format!("failed to query forms cache: {e}"))?;
        let mut built: HashMap<i64, Vec<FormItem>> = HashMap::new();
        for row_res in rows {
            let (eid, item) = row_res.map_err(|e| format!("failed to read forms cache row: {e}"))?;
            built.entry(eid).or_default().push(item);
        }
        built
    };

    let arc_map = Arc::new(map);
    let result = arc_map.get(&entry_id).cloned().unwrap_or_default();
    let mut guard = cache
        .lock()
        .map_err(|_| "forms cache mutex poisoned".to_string())?;
    *guard = Some((core_path, file_len, modified, arc_map));
    Ok(result)
}

struct UserEntryRow {
    id: i64,
    headword: String,
    headword_norm: String,
    lang: String,
    ipa: Option<String>,
    sense: SenseItem,
}

fn fetch_user_entries_by_norm_lang(
    user: &Connection,
    norm: &str,
    lang: &str,
) -> Result<Vec<UserEntryRow>, String> {
    let mut stmt = user
        .prepare(
            "SELECT id, headword, headword_norm, lang, ipa, pos, target_lang, definition, examples_json, tags_json
             FROM user_entries
             WHERE headword_norm = ?1 AND lang = ?2
             ORDER BY updated_at DESC, id ASC",
        )
        .map_err(|e| format!("failed to prepare user_entries query: {e}"))?;

    let rows = stmt
        .query_map(params![norm, lang], |r| {
            let examples_raw: Option<String> = r.get(8)?;
            let tags_raw: Option<String> = r.get(9)?;
            Ok(UserEntryRow {
                id: r.get(0)?,
                headword: r.get(1)?,
                headword_norm: r.get(2)?,
                lang: r.get(3)?,
                ipa: r.get(4)?,
                sense: SenseItem {
                    pos: r.get(5)?,
                    target_lang: r.get(6)?,
                    definition: r.get(7)?,
                    examples: parse_json_str_vec(examples_raw),
                    synonyms: Vec::new(),
                    antonyms: Vec::new(),
                    tags: parse_json_str_vec(tags_raw),
                    origin: "user".to_string(),
                    source: "user".to_string(),
                },
            })
        })
        .map_err(|e| format!("failed to query user_entries: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("failed to read user_entries row: {e}"))?;
    Ok(rows)
}

struct ImportedEntryRow {
    id: i64,
    headword: String,
    headword_norm: String,
    lang: String,
    source: String,
    sense: SenseItem,
}

fn fetch_imported_entries_by_norm_lang(
    user: &Connection,
    norm: &str,
    lang: &str,
) -> Result<Vec<ImportedEntryRow>, String> {
    let mut stmt = user
        .prepare(
            "SELECT id, headword, headword_norm, lang, pos, target_lang, definition, source
             FROM imported_entries
             WHERE headword_norm = ?1 AND lang = ?2
             ORDER BY id ASC",
        )
        .map_err(|e| format!("failed to prepare imported_entries query: {e}"))?;

    let rows = stmt
        .query_map(params![norm, lang], |r| {
            let source: String = r.get(7)?;
            Ok(ImportedEntryRow {
                id: r.get(0)?,
                headword: r.get(1)?,
                headword_norm: r.get(2)?,
                lang: r.get(3)?,
                source: source.clone(),
                sense: SenseItem {
                    pos: r.get(4)?,
                    target_lang: r.get(5)?,
                    definition: r.get(6)?,
                    examples: Vec::new(),
                    synonyms: Vec::new(),
                    antonyms: Vec::new(),
                    tags: Vec::new(),
                    origin: "imported".to_string(),
                    source,
                },
            })
        })
        .map_err(|e| format!("failed to query imported_entries: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("failed to read imported_entries row: {e}"))?;
    Ok(rows)
}

fn attach_kbbi_explanations(
    db: &DbHandles,
    detail: &mut EntryDetail,
    has_sense_source: bool,
) -> Result<(), String> {
    if detail.lang == "en" && detail.senses.iter().any(|s| s.target_lang == "id") {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        detail.kbbi_explanations =
            hydrate_kbbi_explanations_for_en(&core, detail, has_sense_source);
    }
    Ok(())
}

fn build_merged_entry_for_norm_lang(
    db: &DbHandles,
    norm: &str,
    lang: &str,
) -> Result<Option<EntryDetail>, String> {
    build_merged_entry_for_norm_lang_opts(db, norm, lang, true)
}

fn build_merged_entry_for_norm_lang_opts(
    db: &DbHandles,
    norm: &str,
    lang: &str,
    hydrate_kbbi: bool,
) -> Result<Option<EntryDetail>, String> {
    let (user_rows, imported_rows, bookmarked) = {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        let u = fetch_user_entries_by_norm_lang(&user, norm, lang)?;
        let imp = fetch_imported_entries_by_norm_lang(&user, norm, lang)?;
        let bm = is_bookmarked(&user, norm, lang)?;
        (u, imp, bm)
    };

    let has_sense_source = has_senses_source_col(db)?;
    let (core_row, core_senses) = {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        match fetch_core_entry_row_by_norm_lang(&core, norm, lang)? {
            Some(row) => {
                let senses = fetch_core_senses(&core, row.id, has_sense_source)?;
                (Some(row), senses)
            }
            None => (None, Vec::new()),
        }
    };
    let core_forms = match core_row.as_ref() {
        Some(row) => fetch_core_forms_cached(db, row.id)?,
        None => Vec::new(),
    };

    if user_rows.is_empty() && imported_rows.is_empty() && core_row.is_none() {
        return Ok(None);
    }

    let mut senses = Vec::new();
    for u in &user_rows {
        senses.push(u.sense.clone());
    }
    for imp in &imported_rows {
        senses.push(imp.sense.clone());
    }
    senses.extend(core_senses);

    let mut detail = if let Some(first_user) = user_rows.first() {
        let ipa = first_user
            .ipa
            .clone()
            .or_else(|| core_row.as_ref().and_then(|c| c.ipa.clone()));
        let etymology = core_row.as_ref().and_then(|c| c.etymology.clone());
        EntryDetail {
            id: first_user.id,
            headword: first_user.headword.clone(),
            headword_norm: first_user.headword_norm.clone(),
            lang: first_user.lang.clone(),
            ipa,
            etymology,
            source: "user".to_string(),
            origin: "user".to_string(),
            is_bookmarked: bookmarked,
            senses,
            forms: core_forms,
            kbbi_explanations: Vec::new(),
        }
    } else if let Some(first_imp) = imported_rows.first() {
        let ipa = core_row.as_ref().and_then(|c| c.ipa.clone());
        let etymology = core_row.as_ref().and_then(|c| c.etymology.clone());
        EntryDetail {
            id: first_imp.id,
            headword: first_imp.headword.clone(),
            headword_norm: first_imp.headword_norm.clone(),
            lang: first_imp.lang.clone(),
            ipa,
            etymology,
            source: first_imp.source.clone(),
            origin: "imported".to_string(),
            is_bookmarked: bookmarked,
            senses,
            forms: core_forms,
            kbbi_explanations: Vec::new(),
        }
    } else {
        let c = core_row.expect("core_row must exist when user and imported are empty");
        EntryDetail {
            id: c.id,
            headword: c.headword,
            headword_norm: c.headword_norm,
            lang: c.lang,
            ipa: c.ipa,
            etymology: c.etymology,
            source: c.source,
            origin: "core".to_string(),
            is_bookmarked: bookmarked,
            senses,
            forms: core_forms,
            kbbi_explanations: Vec::new(),
        }
    };

    if hydrate_kbbi {
        attach_kbbi_explanations(db, &mut detail, has_sense_source)?;
    }

    Ok(Some(detail))
}

fn find_exact_entry(
    db: &DbHandles,
    norm: &str,
    dir: Direction,
) -> Result<Option<EntryDetail>, String> {
    let langs = allowed_langs(dir);
    if langs.len() == 1 {
        return build_merged_entry_for_norm_lang(db, norm, langs[0]);
    }

    // Auto mode: check user_entries priority, then imported_entries, then core.entries.
    let (user_lang, imp_lang) = {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        let u_lang: Option<String> = user
            .query_row(
                "SELECT lang FROM user_entries WHERE headword_norm = ?1 ORDER BY updated_at DESC, id ASC LIMIT 1",
                params![norm],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to probe user_entries lang: {e}"))?;
        let i_lang: Option<String> = user
            .query_row(
                "SELECT lang FROM imported_entries WHERE headword_norm = ?1 ORDER BY id ASC LIMIT 1",
                params![norm],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to probe imported_entries lang: {e}"))?;
        (u_lang, i_lang)
    };

    if let Some(lang) = user_lang {
        return build_merged_entry_for_norm_lang(db, norm, &lang);
    }
    if let Some(lang) = imp_lang {
        return build_merged_entry_for_norm_lang(db, norm, &lang);
    }

    let core_langs: Vec<String> = {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let mut stmt = core
            .prepare_cached("SELECT DISTINCT lang FROM entries WHERE headword_norm = ?1")
            .map_err(|e| format!("failed to probe core entries lang: {e}"))?;
        let rows = stmt
            .query_map(params![norm], |r| r.get::<_, String>(0))
            .map_err(|e| format!("failed to query core entries lang: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read core entries lang: {e}"))?
    };

    if core_langs.is_empty() {
        return Ok(None);
    }
    if core_langs.len() == 1 {
        return build_merged_entry_for_norm_lang(db, norm, &core_langs[0]);
    }

    let en_entry = build_merged_entry_for_norm_lang_opts(db, norm, "en", false)?;
    let id_entry = build_merged_entry_for_norm_lang_opts(db, norm, "id", false)?;

    match (en_entry, id_entry) {
        (Some(mut en), None) => {
            let has_sense_source = has_senses_source_col(db)?;
            attach_kbbi_explanations(db, &mut en, has_sense_source)?;
            Ok(Some(en))
        }
        (None, Some(id)) => Ok(Some(id)),
        (None, None) => Ok(None),
        (Some(mut en), Some(id)) => {
            let en_score = en
                .senses
                .iter()
                .filter(|s| !s.tags.iter().any(|t| t == "form-of"))
                .count();
            let id_score = id
                .senses
                .iter()
                .filter(|s| !s.tags.iter().any(|t| t == "form-of"))
                .count();
            if id_score > en_score || (id_score == en_score && id.senses.len() > en.senses.len()) {
                Ok(Some(id))
            } else {
                let has_sense_source = has_senses_source_col(db)?;
                attach_kbbi_explanations(db, &mut en, has_sense_source)?;
                Ok(Some(en))
            }
        }
    }
}

/// Fetch a single dictionary entry by its primary key and origin (`"core"`, `"user"`, or `"imported"`).
pub fn get_entry_by_id(
    db: &DbHandles,
    id: i64,
    origin: &str,
) -> Result<Option<EntryDetail>, String> {
    match origin {
        "core" => {
            let has_sense_source = has_senses_source_col(db)?;
            let (row, senses) = {
                let core = db
                    .core
                    .lock()
                    .map_err(|_| "core db mutex poisoned".to_string())?;
                match fetch_core_entry_row_by_id(&core, id)? {
                    Some(row) => {
                        let s = fetch_core_senses(&core, row.id, has_sense_source)?;
                        (Some(row), s)
                    }
                    None => (None, Vec::new()),
                }
            };
            let Some(c) = row else {
                return Ok(None);
            };
            let forms = fetch_core_forms_cached(db, c.id)?;
            let bookmarked = {
                let user = db
                    .user
                    .lock()
                    .map_err(|_| "user db mutex poisoned".to_string())?;
                is_bookmarked(&user, &c.headword_norm, &c.lang)?
            };
            let mut detail = EntryDetail {
                id: c.id,
                headword: c.headword,
                headword_norm: c.headword_norm,
                lang: c.lang,
                ipa: c.ipa,
                etymology: c.etymology,
                source: c.source,
                origin: "core".to_string(),
                is_bookmarked: bookmarked,
                senses,
                forms,
                kbbi_explanations: Vec::new(),
            };
            if detail.lang == "en" && detail.senses.iter().any(|s| s.target_lang == "id") {
                let core = db
                    .core
                    .lock()
                    .map_err(|_| "core db mutex poisoned".to_string())?;
                detail.kbbi_explanations =
                    hydrate_kbbi_explanations_for_en(&core, &detail, has_sense_source);
            }
            Ok(Some(detail))
        }
        "user" => {
            let opt: Option<(String, String)> = {
                let user = db
                    .user
                    .lock()
                    .map_err(|_| "user db mutex poisoned".to_string())?;
                user.query_row(
                    "SELECT headword_norm, lang FROM user_entries WHERE id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| format!("failed to query user_entries by id {id}: {e}"))?
            };
            let Some((norm, lang)) = opt else {
                return Ok(None);
            };
            if let Some(mut merged) = build_merged_entry_for_norm_lang(db, &norm, &lang)? {
                merged.id = id;
                return Ok(Some(merged));
            }
            Ok(None)
        }
        "imported" => {
            let opt: Option<(String, String)> = {
                let user = db
                    .user
                    .lock()
                    .map_err(|_| "user db mutex poisoned".to_string())?;
                user.query_row(
                    "SELECT headword_norm, lang FROM imported_entries WHERE id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| format!("failed to query imported_entries by id {id}: {e}"))?
            };
            let Some((norm, lang)) = opt else {
                return Ok(None);
            };
            build_merged_entry_for_norm_lang(db, &norm, &lang)
        }
        other => Err(format!("invalid entry origin: '{other}'")),
    }
}

fn is_spell_root(core: &Connection, word_norm: &str, lang: &str) -> Result<bool, String> {
    core.query_row(
        "SELECT 1 FROM spell_lexicon WHERE word_norm = ?1 AND lang = ?2 AND is_root = 1 LIMIT 1",
        params![word_norm, lang],
        |_| Ok(()),
    )
    .optional()
    .map(|opt| opt.is_some())
    .map_err(|e| format!("failed to query spell_lexicon root guard: {e}"))
}

fn resolve_stem_candidates(
    db: &DbHandles,
    candidates: &[String],
    lang: &str,
) -> Result<Option<EntryDetail>, String> {
    if candidates.is_empty() {
        return Ok(None);
    }

    let mut user_matched: HashSet<String> = HashSet::new();
    {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        let mut u_stmt = user
            .prepare_cached(
                "SELECT 1 FROM user_entries WHERE headword_norm = ?1 AND lang = ?2 LIMIT 1",
            )
            .map_err(|e| format!("failed to prepare user_entries stem probe: {e}"))?;
        let mut i_stmt = user
            .prepare_cached(
                "SELECT 1 FROM imported_entries WHERE headword_norm = ?1 AND lang = ?2 LIMIT 1",
            )
            .map_err(|e| format!("failed to prepare imported_entries stem probe: {e}"))?;
        for cand in candidates {
            let in_u = u_stmt
                .query_row(params![cand, lang], |_| Ok(()))
                .optional()
                .map_err(|e| format!("failed to probe user_entries: {e}"))?
                .is_some();
            if in_u {
                user_matched.insert(cand.clone());
                continue;
            }
            let in_i = i_stmt
                .query_row(params![cand, lang], |_| Ok(()))
                .optional()
                .map_err(|e| format!("failed to probe imported_entries: {e}"))?
                .is_some();
            if in_i {
                user_matched.insert(cand.clone());
            }
        }
    }

    let mut first_existing: Option<String> = None;
    let mut best_root: Option<String> = None;
    {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let mut e_stmt = core
            .prepare_cached("SELECT 1 FROM entries WHERE headword_norm = ?1 AND lang = ?2 LIMIT 1")
            .map_err(|e| format!("failed to prepare core entries stem probe: {e}"))?;
        let mut s_stmt = core
            .prepare_cached(
                "SELECT 1 FROM spell_lexicon WHERE word_norm = ?1 AND lang = ?2 AND is_root = 1 LIMIT 1",
            )
            .map_err(|e| format!("failed to prepare spell_lexicon stem probe: {e}"))?;

        for cand in candidates {
            let exists = user_matched.contains(cand)
                || e_stmt
                    .query_row(params![cand, lang], |_| Ok(()))
                    .optional()
                    .map_err(|e| format!("failed to probe core entries: {e}"))?
                    .is_some();
            if !exists {
                continue;
            }
            let is_root = s_stmt
                .query_row(params![cand, lang], |_| Ok(()))
                .optional()
                .map_err(|e| format!("failed to probe spell_lexicon: {e}"))?
                .is_some();
            if is_root {
                best_root = Some(cand.clone());
                break;
            }
            if first_existing.is_none() {
                first_existing = Some(cand.clone());
            }
        }
    }

    if let Some(winner) = best_root.or(first_existing) {
        return build_merged_entry_for_norm_lang(db, &winner, lang);
    }
    Ok(None)
}

fn resolve_via_forms_or_morphology(
    db: &DbHandles,
    query_norm: &str,
    dir: Direction,
) -> Result<Option<(EntryDetail, String)>, String> {
    let langs = allowed_langs(dir);

    // 1. Check forms table first (irregulars like went -> go, or indexed inflections)
    let form_match: Option<(String, String)> = {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let mut stmt = core
            .prepare(
                "SELECT e.headword_norm, e.lang
                 FROM forms f
                 JOIN entries e ON e.id = f.entry_id
                 WHERE f.form_norm = ?1
                 ORDER BY EXISTS(SELECT 1 FROM senses s WHERE s.entry_id = e.id) DESC, e.id ASC",
            )
            .map_err(|e| format!("failed to prepare forms lookup: {e}"))?;
        let rows = stmt
            .query_map(params![query_norm], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| format!("failed to query forms: {e}"))?;
        let mut found = None;
        for row_res in rows {
            let (hw_norm, lang) = row_res.map_err(|e| format!("failed to read form row: {e}"))?;
            if langs.contains(&lang.as_str()) {
                found = Some((hw_norm, lang));
                break;
            }
        }
        found
    };

    if let Some((hw_norm, lang)) = form_match {
        if let Some(entry) = build_merged_entry_for_norm_lang(db, &hw_norm, &lang)? {
            let root = entry.headword.clone();
            return Ok(Some((entry, root)));
        }
    }

    // 2. Root guard check against spell_lexicon (Review Focus #1: e.g. 'mengapa' with is_root=1)
    let (is_id_root, is_en_root) = {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        (
            is_spell_root(&core, query_norm, "id")?,
            is_spell_root(&core, query_norm, "en")?,
        )
    };

    // 3. Stemmer / lemmatizer fallback (lang-scoped to avoid cross-language false positives)
    if (dir == Direction::Auto || dir == Direction::IdToEn) && !is_id_root {
        let id_candidates = indonesian_stem_candidates(query_norm);
        if let Some(entry) = resolve_stem_candidates(db, &id_candidates, "id")? {
            let root = entry.headword.clone();
            return Ok(Some((entry, root)));
        }
    }

    if (dir == Direction::Auto || dir == Direction::EnToId) && !is_en_root {
        let en_candidates = english_lemma_candidates(query_norm);
        if let Some(entry) = resolve_stem_candidates(db, &en_candidates, "en")? {
            let root = entry.headword.clone();
            return Ok(Some((entry, root)));
        }
    }

    Ok(None)
}

fn fetch_neighbors(
    db: &DbHandles,
    query_norm: &str,
    dir: Direction,
    words_before: usize,
    words_after: usize,
) -> Result<Vec<NeighborItem>, String> {
    let mut before_items = Vec::new();
    let mut after_items = Vec::new();
    let after_limit = words_after.saturating_add(1);

    let lang_filter: Option<&str> = match dir {
        Direction::Auto => None,
        Direction::EnToId => Some("en"),
        Direction::IdToEn => Some("id"),
    };

    {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;

        if words_before > 0 {
            let fetch_before = words_before.saturating_add(4) as i64;
            let sql = match lang_filter {
                Some(_) => {
                    "SELECT e.id, e.headword, e.headword_norm, e.lang,
                            (SELECT s.definition FROM senses s WHERE s.entry_id = e.id ORDER BY s.sense_order ASC, s.id ASC LIMIT 1)
                     FROM entries e
                     WHERE e.headword_norm < ?1 AND e.lang = ?2
                     ORDER BY e.headword_norm DESC
                     LIMIT ?3"
                }
                None => {
                    "SELECT e.id, e.headword, e.headword_norm, e.lang,
                            (SELECT s.definition FROM senses s WHERE s.entry_id = e.id ORDER BY s.sense_order ASC, s.id ASC LIMIT 1)
                     FROM entries e
                     WHERE e.headword_norm < ?1
                     ORDER BY e.headword_norm DESC
                     LIMIT ?2"
                }
            };
            let mut stmt = core
                .prepare_cached(sql)
                .map_err(|e| format!("failed to prepare neighbors-before query: {e}"))?;
            let rows: Vec<NeighborItem> = match lang_filter {
                Some(lang) => stmt
                    .query_map(params![query_norm, lang, fetch_before], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "core".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query neighbors-before: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read neighbors-before row: {e}"))?,
                None => stmt
                    .query_map(params![query_norm, fetch_before], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "core".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query neighbors-before: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read neighbors-before row: {e}"))?,
            };
            before_items.extend(rows);
        }

        if after_limit > 0 {
            let fetch_after = after_limit.saturating_add(4) as i64;
            let sql = match lang_filter {
                Some(_) => {
                    "SELECT e.id, e.headword, e.headword_norm, e.lang,
                            (SELECT s.definition FROM senses s WHERE s.entry_id = e.id ORDER BY s.sense_order ASC, s.id ASC LIMIT 1)
                     FROM entries e
                     WHERE e.headword_norm >= ?1 AND e.lang = ?2
                     ORDER BY e.headword_norm ASC
                     LIMIT ?3"
                }
                None => {
                    "SELECT e.id, e.headword, e.headword_norm, e.lang,
                            (SELECT s.definition FROM senses s WHERE s.entry_id = e.id ORDER BY s.sense_order ASC, s.id ASC LIMIT 1)
                     FROM entries e
                     WHERE e.headword_norm >= ?1
                     ORDER BY e.headword_norm ASC
                     LIMIT ?2"
                }
            };
            let mut stmt = core
                .prepare_cached(sql)
                .map_err(|e| format!("failed to prepare neighbors-after query: {e}"))?;
            let rows: Vec<NeighborItem> = match lang_filter {
                Some(lang) => stmt
                    .query_map(params![query_norm, lang, fetch_after], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "core".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query neighbors-after: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read neighbors-after row: {e}"))?,
                None => stmt
                    .query_map(params![query_norm, fetch_after], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "core".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query neighbors-after: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read neighbors-after row: {e}"))?,
            };
            after_items.extend(rows);
        }
    }

    // Merge user_entries into neighbor window so custom words appear in alphabetical index too.
    {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        if words_before > 0 {
            let sql = match lang_filter {
                Some(_) => {
                    "SELECT id, headword, headword_norm, lang, definition
                     FROM user_entries
                     WHERE headword_norm < ?1 AND lang = ?2
                     ORDER BY headword_norm DESC, id DESC
                     LIMIT ?3"
                }
                None => {
                    "SELECT id, headword, headword_norm, lang, definition
                     FROM user_entries
                     WHERE headword_norm < ?1
                     ORDER BY headword_norm DESC, id DESC
                     LIMIT ?2"
                }
            };
            let mut stmt = user
                .prepare(sql)
                .map_err(|e| format!("failed to prepare user neighbors-before: {e}"))?;
            let rows: Vec<NeighborItem> = match lang_filter {
                Some(lang) => stmt
                    .query_map(params![query_norm, lang, words_before as i64], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "user".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query user neighbors-before: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read user neighbors-before: {e}"))?,
                None => stmt
                    .query_map(params![query_norm, words_before as i64], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "user".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query user neighbors-before: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read user neighbors-before: {e}"))?,
            };
            before_items.extend(rows);
        }
        if after_limit > 0 {
            let sql = match lang_filter {
                Some(_) => {
                    "SELECT id, headword, headword_norm, lang, definition
                     FROM user_entries
                     WHERE headword_norm >= ?1 AND lang = ?2
                     ORDER BY headword_norm ASC, id ASC
                     LIMIT ?3"
                }
                None => {
                    "SELECT id, headword, headword_norm, lang, definition
                     FROM user_entries
                     WHERE headword_norm >= ?1
                     ORDER BY headword_norm ASC, id ASC
                     LIMIT ?2"
                }
            };
            let mut stmt = user
                .prepare(sql)
                .map_err(|e| format!("failed to prepare user neighbors-after: {e}"))?;
            let rows: Vec<NeighborItem> = match lang_filter {
                Some(lang) => stmt
                    .query_map(params![query_norm, lang, after_limit as i64], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "user".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query user neighbors-after: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read user neighbors-after: {e}"))?,
                None => stmt
                    .query_map(params![query_norm, after_limit as i64], |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "user".to_string(),
                            preview: r.get(4)?,
                        })
                    })
                    .map_err(|e| format!("failed to query user neighbors-after: {e}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("failed to read user neighbors-after: {e}"))?,
            };
            after_items.extend(rows);
        }
    }

    let origin_rank = |o: &str| -> u8 {
        match o {
            "user" => 0,
            "imported" => 1,
            _ => 2,
        }
    };

    // Deduplicate (headword_norm, lang) preferring user over core, and entries with preview/senses
    let should_keep_existing = |existing: &NeighborItem, candidate: &NeighborItem| -> bool {
        let r_exist = origin_rank(&existing.origin);
        let r_cand = origin_rank(&candidate.origin);
        r_exist < r_cand
            || (r_exist == r_cand && (existing.preview.is_some() || candidate.preview.is_none()))
    };

    let mut before_map: HashMap<(String, String), NeighborItem> = HashMap::new();
    for item in before_items {
        let key = (item.headword_norm.clone(), item.lang.clone());
        match before_map.get(&key) {
            Some(existing) if should_keep_existing(existing, &item) => {}
            _ => {
                before_map.insert(key, item);
            }
        }
    }
    let mut before_sorted: Vec<NeighborItem> = before_map.into_values().collect();
    before_sorted.sort_by(|a, b| {
        b.headword_norm
            .cmp(&a.headword_norm)
            .then_with(|| b.lang.cmp(&a.lang))
            .then_with(|| b.id.cmp(&a.id))
    });
    before_sorted.truncate(words_before);
    before_sorted.reverse();

    let mut after_map: HashMap<(String, String), NeighborItem> = HashMap::new();
    for item in after_items {
        let key = (item.headword_norm.clone(), item.lang.clone());
        match after_map.get(&key) {
            Some(existing) if should_keep_existing(existing, &item) => {}
            _ => {
                after_map.insert(key, item);
            }
        }
    }
    let mut after_sorted: Vec<NeighborItem> = after_map.into_values().collect();
    after_sorted.sort_by(|a, b| {
        a.headword_norm
            .cmp(&b.headword_norm)
            .then_with(|| a.lang.cmp(&b.lang))
            .then_with(|| a.id.cmp(&b.id))
    });
    after_sorted.truncate(after_limit);

    before_sorted.extend(after_sorted);
    Ok(before_sorted)
}

fn sanitize_fts5_prefix_tokens(query_norm: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in query_norm.chars() {
        if ch.is_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
            if tokens.len() >= 6 {
                break;
            }
        }
    }
    if !cur.is_empty() && tokens.len() < 6 {
        tokens.push(cur);
    }
    tokens
}

fn build_fts5_match_expr(tokens: &[String]) -> Option<String> {
    if tokens.is_empty() {
        return None;
    }
    let expr = tokens
        .iter()
        .map(|t| format!("\"{}\"*", t.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ");
    Some(expr)
}

fn fetch_phrases(db: &DbHandles, query_norm: &str) -> Result<Vec<PhraseItem>, String> {
    const MAX_PHRASES: usize = 25;
    let tokens = sanitize_fts5_prefix_tokens(query_norm);
    let Some(fts_expr) = build_fts5_match_expr(&tokens) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;

        // Check user_phrases (small table, bounded LIKE on norm_id / norm_en using first token)
        if let Some(first_tok) = tokens.first() {
            let pattern = format!("%{first_tok}%");
            let mut stmt = user
                .prepare(
                    "SELECT text_id, text_en, norm_id, norm_en
                     FROM user_phrases
                     WHERE norm_id LIKE ?1 OR norm_en LIKE ?1
                     ORDER BY updated_at DESC, id ASC
                     LIMIT 25",
                )
                .map_err(|e| format!("failed to prepare user_phrases query: {e}"))?;
            let rows = stmt
                .query_map(params![pattern], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })
                .map_err(|e| format!("failed to query user_phrases: {e}"))?;
            for row_res in rows {
                let (tid, ten, nid, nen) =
                    row_res.map_err(|e| format!("failed to read user_phrases row: {e}"))?;
                let matches_all = tokens
                    .iter()
                    .all(|t| nid.contains(t.as_str()) || nen.contains(t.as_str()));
                if matches_all && seen.insert((tid.clone(), ten.clone())) {
                    out.push(PhraseItem {
                        text_id: tid,
                        text_en: ten,
                        source: "user".to_string(),
                    });
                    if out.len() >= MAX_PHRASES {
                        return Ok(out);
                    }
                }
            }
        }

        // Check imported_phrases_fts
        if let Ok(mut stmt) = user.prepare(
            "SELECT p.text_id, p.text_en, p.source
             FROM imported_phrases_fts f
             JOIN imported_phrases p ON p.id = f.rowid
             WHERE imported_phrases_fts MATCH ?1
             LIMIT 25",
        ) {
            if let Ok(rows) = stmt.query_map(params![fts_expr], |r| {
                Ok(PhraseItem {
                    text_id: r.get(0)?,
                    text_en: r.get(1)?,
                    source: r.get(2)?,
                })
            }) {
                for row_res in rows.flatten() {
                    if seen.insert((row_res.text_id.clone(), row_res.text_en.clone())) {
                        out.push(row_res);
                        if out.len() >= MAX_PHRASES {
                            return Ok(out);
                        }
                    }
                }
            }
        };
    }

    {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let remaining = MAX_PHRASES - out.len();
        if remaining > 0 {
            let mut stmt = core
                .prepare_cached(
                    "SELECT p.text_id, p.text_en, p.source
                     FROM phrases_fts f
                     JOIN phrases p ON p.id = f.rowid
                     WHERE phrases_fts MATCH ?1
                     LIMIT ?2",
                )
                .map_err(|e| format!("failed to prepare core phrases_fts query: {e}"))?;
            let rows = stmt
                .query_map(params![fts_expr, remaining as i64], |r| {
                    Ok(PhraseItem {
                        text_id: r.get(0)?,
                        text_en: r.get(1)?,
                        source: r.get(2)?,
                    })
                })
                .map_err(|e| format!("failed to query core phrases_fts: {e}"))?;
            for row_res in rows {
                let item =
                    row_res.map_err(|e| format!("failed to read core phrases_fts row: {e}"))?;
                if seen.insert((item.text_id.clone(), item.text_en.clone())) {
                    out.push(item);
                    if out.len() >= MAX_PHRASES {
                        break;
                    }
                }
            }
        }
    }

    Ok(out)
}

fn fetch_contains(
    db: &DbHandles,
    query_norm: &str,
    exact_norm: Option<&str>,
    dir: Direction,
    max_contains: usize,
) -> Result<Vec<NeighborItem>, String> {
    if max_contains == 0 {
        return Ok(Vec::new());
    }
    let tokens = sanitize_fts5_prefix_tokens(query_norm);
    let Some(fts_expr) = build_fts5_match_expr(&tokens) else {
        return Ok(Vec::new());
    };

    let exclude_alt = exact_norm.unwrap_or(query_norm);
    let lang_filter: Option<&str> = match dir {
        Direction::Auto => None,
        Direction::EnToId => Some("en"),
        Direction::IdToEn => Some("id"),
    };

    let mut out = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let sql = match lang_filter {
            Some(_) => {
                "SELECT e.id, e.headword, e.headword_norm, e.lang,
                        (SELECT s.definition FROM senses s WHERE s.entry_id = e.id ORDER BY s.sense_order ASC, s.id ASC LIMIT 1)
                 FROM entries_fts f
                 JOIN entries e ON e.id = f.rowid
                 WHERE entries_fts MATCH ?1
                   AND e.headword_norm != ?2
                   AND e.headword_norm != ?3
                   AND e.lang = ?4
                 LIMIT ?5"
            }
            None => {
                "SELECT e.id, e.headword, e.headword_norm, e.lang,
                        (SELECT s.definition FROM senses s WHERE s.entry_id = e.id ORDER BY s.sense_order ASC, s.id ASC LIMIT 1)
                 FROM entries_fts f
                 JOIN entries e ON e.id = f.rowid
                 WHERE entries_fts MATCH ?1
                   AND e.headword_norm != ?2
                   AND e.headword_norm != ?3
                 LIMIT ?4"
            }
        };

        let mut stmt = core
            .prepare_cached(sql)
            .map_err(|e| format!("failed to prepare contains query: {e}"))?;
        let rows: Vec<NeighborItem> = match lang_filter {
            Some(lang) => stmt
                .query_map(
                    params![fts_expr, query_norm, exclude_alt, lang, max_contains as i64],
                    |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "core".to_string(),
                            preview: r.get(4)?,
                        })
                    },
                )
                .map_err(|e| format!("failed to query contains: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("failed to read contains row: {e}"))?,
            None => stmt
                .query_map(
                    params![fts_expr, query_norm, exclude_alt, max_contains as i64],
                    |r| {
                        Ok(NeighborItem {
                            id: r.get(0)?,
                            headword: r.get(1)?,
                            headword_norm: r.get(2)?,
                            lang: r.get(3)?,
                            origin: "core".to_string(),
                            preview: r.get(4)?,
                        })
                    },
                )
                .map_err(|e| format!("failed to query contains: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("failed to read contains row: {e}"))?,
        };
        for item in rows {
            if seen.insert((item.headword_norm.clone(), item.lang.clone())) {
                out.push(item);
                if out.len() >= max_contains {
                    return Ok(out);
                }
            }
        }
    }

    if out.len() < max_contains {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        let remaining = max_contains - out.len();
        let imp_sql = match lang_filter {
            Some(_) => {
                "SELECT e.id, e.headword, e.headword_norm, e.lang, e.definition
                 FROM imported_fts f
                 JOIN imported_entries e ON e.id = f.rowid
                 WHERE imported_fts MATCH ?1
                   AND e.headword_norm != ?2
                   AND e.headword_norm != ?3
                   AND e.lang = ?4
                 LIMIT ?5"
            }
            None => {
                "SELECT e.id, e.headword, e.headword_norm, e.lang, e.definition
                 FROM imported_fts f
                 JOIN imported_entries e ON e.id = f.rowid
                 WHERE imported_fts MATCH ?1
                   AND e.headword_norm != ?2
                   AND e.headword_norm != ?3
                 LIMIT ?4"
            }
        };
        if let Ok(mut stmt) = user.prepare(imp_sql) {
            let map_row = |r: &rusqlite::Row<'_>| {
                Ok(NeighborItem {
                    id: r.get(0)?,
                    headword: r.get(1)?,
                    headword_norm: r.get(2)?,
                    lang: r.get(3)?,
                    origin: "imported".to_string(),
                    preview: r.get(4)?,
                })
            };
            let rows_res = match lang_filter {
                Some(lang) => stmt.query_map(
                    params![fts_expr, query_norm, exclude_alt, lang, remaining as i64],
                    map_row,
                ),
                None => stmt.query_map(
                    params![fts_expr, query_norm, exclude_alt, remaining as i64],
                    map_row,
                ),
            };
            if let Ok(rows) = rows_res {
                for item in rows.flatten() {
                    if seen.insert((item.headword_norm.clone(), item.lang.clone())) {
                        out.push(item);
                        if out.len() >= max_contains {
                            break;
                        }
                    }
                }
            }
        };
    }

    Ok(out)
}

fn next_prefix_bound(prefix: &str) -> Option<String> {
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        let mut code = (last as u32).checked_add(1)?;
        if (0xD800..=0xDFFF).contains(&code) {
            code = 0xE000;
        }
        if code <= char::MAX as u32 {
            if let Some(next_ch) = char::from_u32(code) {
                chars.push(next_ch);
                return Some(chars.into_iter().collect());
            }
        }
    }
    None
}

fn collect_prefix_candidates(
    conn: &Connection,
    sql_with_bound: &str,
    prefix: &str,
    min_len: usize,
    max_len: usize,
    limit: usize,
    in_entries: bool,
    pool: &mut HashMap<String, bool>,
) {
    let Some(upper) = next_prefix_bound(prefix) else {
        return;
    };
    if let Ok(mut stmt) = conn.prepare_cached(sql_with_bound) {
        if let Ok(rows) = stmt.query_map(
            params![prefix, upper, min_len as i64, max_len as i64, limit as i64],
            |r| r.get::<_, String>(0),
        ) {
            for w in rows.flatten() {
                pool.entry(w)
                    .and_modify(|e| *e = *e || in_entries)
                    .or_insert(in_entries);
            }
        }
    }
}

fn fetch_suggestions(
    db: &DbHandles,
    query_norm: &str,
    dir: Direction,
) -> Result<Vec<String>, String> {
    let chars: Vec<char> = query_norm.chars().collect();
    if chars.is_empty() {
        return Ok(Vec::new());
    }

    let qlen = chars.len();
    let max_dist = if qlen >= 7 { 3 } else { 2 };
    let min_len = qlen.saturating_sub(max_dist).max(1);
    let max_len = qlen + max_dist;

    let mut prefixes: Vec<(String, usize)> = Vec::new();
    let mut push_prefix = |pref: String, limit: usize| {
        if !pref.is_empty() && !prefixes.iter().any(|(p, _)| p == &pref) {
            prefixes.push((pref, limit));
        }
    };

    if qlen >= 4 {
        push_prefix(chars.iter().take(4).collect(), 300);
        push_prefix(chars.iter().take(3).collect(), 600);
        push_prefix(chars.iter().take(2).collect(), 1200);
    } else if qlen == 3 {
        push_prefix(chars.iter().take(3).collect(), 600);
        push_prefix(chars.iter().take(2).collect(), 1200);
    } else {
        push_prefix(chars.iter().take(2.min(qlen)).collect(), 1200);
        push_prefix(chars.iter().take(1).collect(), 400);
    }

    if qlen >= 3 {
        let swapped: String = [chars[1], chars[0]].into_iter().collect();
        push_prefix(swapped, 250);
        let drop_first: String = chars.iter().skip(1).take(2).collect();
        push_prefix(drop_first, 250);
    }

    let mut pool: HashMap<String, bool> = HashMap::new();
    let lang_clause = match dir {
        Direction::Auto => "",
        Direction::EnToId => " AND lang = 'en'",
        Direction::IdToEn => " AND lang = 'id'",
    };

    let entries_sql = format!(
        "SELECT DISTINCT headword_norm FROM entries
         WHERE headword_norm >= ?1 AND headword_norm < ?2
           AND LENGTH(headword_norm) BETWEEN ?3 AND ?4{lang_clause}
         LIMIT ?5"
    );
    let spell_sql = format!(
        "SELECT DISTINCT word_norm FROM spell_lexicon
         WHERE word_norm >= ?1 AND word_norm < ?2
           AND LENGTH(word_norm) BETWEEN ?3 AND ?4{lang_clause}
         LIMIT ?5"
    );

    {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        for (idx, (pref, limit)) in prefixes.iter().enumerate() {
            if idx >= 2 && qlen >= 4 && pool.len() >= 40 {
                break;
            }
            collect_prefix_candidates(
                &core,
                &entries_sql,
                pref,
                min_len,
                max_len,
                *limit,
                true,
                &mut pool,
            );
            collect_prefix_candidates(
                &core,
                &spell_sql,
                pref,
                min_len,
                max_len,
                *limit,
                false,
                &mut pool,
            );
        }
    }

    {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        let user_sql = format!(
            "SELECT DISTINCT headword_norm FROM user_entries
             WHERE headword_norm >= ?1 AND headword_norm < ?2
               AND LENGTH(headword_norm) BETWEEN ?3 AND ?4{lang_clause}
             LIMIT ?5"
        );
        let imp_sql = format!(
            "SELECT DISTINCT headword_norm FROM imported_entries
             WHERE headword_norm >= ?1 AND headword_norm < ?2
               AND LENGTH(headword_norm) BETWEEN ?3 AND ?4{lang_clause}
             LIMIT ?5"
        );
        for (pref, limit) in &prefixes {
            collect_prefix_candidates(
                &user,
                &user_sql,
                pref,
                min_len,
                max_len,
                (*limit).min(250),
                true,
                &mut pool,
            );
            collect_prefix_candidates(
                &user,
                &imp_sql,
                pref,
                min_len,
                max_len,
                (*limit).min(250),
                true,
                &mut pool,
            );
        }
    }

    let mut scored: Vec<(usize, bool, std::cmp::Reverse<usize>, usize, usize, String)> = Vec::new();
    for (cand, in_entries) in pool {
        if cand == query_norm {
            continue;
        }
        if let Some(dist) = bounded_levenshtein(query_norm, &cand, max_dist) {
            let common_prefix_len = query_norm
                .chars()
                .zip(cand.chars())
                .take_while(|(a, b)| a == b)
                .count();
            let cand_chars = cand.chars().count();
            let len_diff = cand_chars.abs_diff(qlen);
            scored.push((
                dist,
                !in_entries,
                std::cmp::Reverse(common_prefix_len),
                len_diff,
                cand_chars,
                cand,
            ));
        }
    }

    scored.sort();

    Ok(scored.into_iter().take(5).map(|x| x.5).collect())
}

fn has_exact_phrase_match(db: &DbHandles, candidate: &str) -> Result<bool, String> {
    {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let mut stmt_id = core
            .prepare_cached("SELECT 1 FROM phrases WHERE norm_id = ?1 LIMIT 1")
            .map_err(|e| format!("failed to prepare phrase norm_id probe: {e}"))?;
        if stmt_id
            .query_row(params![candidate], |_| Ok(()))
            .optional()
            .map_err(|e| format!("failed to probe phrase norm_id: {e}"))?
            .is_some()
        {
            return Ok(true);
        }
        let mut stmt_en = core
            .prepare_cached("SELECT 1 FROM phrases WHERE norm_en = ?1 LIMIT 1")
            .map_err(|e| format!("failed to prepare phrase norm_en probe: {e}"))?;
        if stmt_en
            .query_row(params![candidate], |_| Ok(()))
            .optional()
            .map_err(|e| format!("failed to probe phrase norm_en: {e}"))?
            .is_some()
        {
            return Ok(true);
        }
    }

    let user = db
        .user
        .lock()
        .map_err(|_| "user db mutex poisoned".to_string())?;
    let mut u_stmt = user
        .prepare_cached("SELECT 1 FROM user_phrases WHERE norm_id = ?1 OR norm_en = ?1 LIMIT 1")
        .map_err(|e| format!("failed to prepare user_phrases probe: {e}"))?;
    if u_stmt
        .query_row(params![candidate], |_| Ok(()))
        .optional()
        .map_err(|e| format!("failed to probe user_phrases: {e}"))?
        .is_some()
    {
        return Ok(true);
    }
    if let Ok(mut imp_stmt) =
        user.prepare_cached("SELECT 1 FROM imported_phrases WHERE norm_id = ?1 OR norm_en = ?1 LIMIT 1")
    {
        if imp_stmt
            .query_row(params![candidate], |_| Ok(()))
            .optional()
            .unwrap_or(None)
            .is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn resolve_compound_space_split(
    db: &DbHandles,
    query_norm: &str,
    dir: Direction,
) -> Result<(Option<EntryDetail>, Option<String>), String> {
    let char_indices: Vec<usize> = query_norm.char_indices().map(|(idx, _)| idx).collect();
    let char_len = char_indices.len();
    if query_norm.contains(' ') || char_len < 5 {
        return Ok((None, None));
    }

    let mut first_zero_sense: Option<EntryDetail> = None;
    let mut phrase_suggestion: Option<String> = None;

    for i in 2..=char_len - 2 {
        let byte_idx = char_indices[i];
        let candidate = format!("{} {}", &query_norm[..byte_idx], &query_norm[byte_idx..]);
        if let Some(detail) = find_exact_entry(db, &candidate, dir)? {
            if !detail.senses.is_empty() {
                return Ok((Some(detail), None));
            }
            if first_zero_sense.is_none() {
                first_zero_sense = Some(detail);
            }
        } else if first_zero_sense.is_none()
            && phrase_suggestion.is_none()
            && has_exact_phrase_match(db, &candidate)?
        {
            phrase_suggestion = Some(candidate);
        }
    }

    if let Some(detail) = first_zero_sense {
        return Ok((Some(detail), None));
    }
    Ok((None, phrase_suggestion))
}

fn find_alternate_lang_match(
    db: &DbHandles,
    query_norm: &str,
    dir: Direction,
) -> Result<Option<String>, String> {
    let other_lang = match dir {
        Direction::EnToId => "id",
        Direction::IdToEn => "en",
        Direction::Auto => return Ok(None),
    };

    {
        let user = db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        let mut u_stmt = user
            .prepare_cached(
                "SELECT 1 FROM user_entries WHERE headword_norm = ?1 AND lang = ?2 LIMIT 1",
            )
            .map_err(|e| format!("failed to prepare user alternate lang check: {e}"))?;
        if u_stmt
            .query_row(params![query_norm, other_lang], |_| Ok(()))
            .optional()
            .map_err(|e| format!("failed to query user alternate lang: {e}"))?
            .is_some()
        {
            return Ok(Some(other_lang.to_string()));
        }
        let mut i_stmt = user
            .prepare_cached(
                "SELECT 1 FROM imported_entries WHERE headword_norm = ?1 AND lang = ?2 LIMIT 1",
            )
            .map_err(|e| format!("failed to prepare imported alternate lang check: {e}"))?;
        if i_stmt
            .query_row(params![query_norm, other_lang], |_| Ok(()))
            .optional()
            .map_err(|e| format!("failed to query imported alternate lang: {e}"))?
            .is_some()
        {
            return Ok(Some(other_lang.to_string()));
        }
    }

    {
        let core = db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        let mut e_stmt = core
            .prepare_cached(
                "SELECT 1 FROM entries e
                 WHERE e.headword_norm = ?1 AND e.lang = ?2
                   AND EXISTS(SELECT 1 FROM senses s WHERE s.entry_id = e.id)
                 LIMIT 1",
            )
            .map_err(|e| format!("failed to prepare core alternate lang check: {e}"))?;
        if e_stmt
            .query_row(params![query_norm, other_lang], |_| Ok(()))
            .optional()
            .map_err(|e| format!("failed to query core alternate lang: {e}"))?
            .is_some()
        {
            return Ok(Some(other_lang.to_string()));
        }
        let mut f_stmt = core
            .prepare_cached(
                "SELECT 1 FROM forms f
                 JOIN entries e ON e.id = f.entry_id
                 WHERE f.form_norm = ?1 AND e.lang = ?2
                   AND EXISTS(SELECT 1 FROM senses s WHERE s.entry_id = e.id)
                 LIMIT 1",
            )
            .map_err(|e| format!("failed to prepare core forms alternate lang check: {e}"))?;
        if f_stmt
            .query_row(params![query_norm, other_lang], |_| Ok(()))
            .optional()
            .map_err(|e| format!("failed to query core forms alternate lang: {e}"))?
            .is_some()
        {
            return Ok(Some(other_lang.to_string()));
        }
    }

    Ok(None)
}

fn apply_monolingual_filter(entry: &mut EntryDetail, opts: &SearchOptions) {
    if entry.lang == "id"
        && !opts.show_id_monolingual
        && entry.senses.iter().any(|s| s.target_lang == "en")
    {
        entry.senses.retain(|s| s.target_lang != "id");
    }
}

/// Perform a bilingual search across core, imported, and user dictionaries,
/// including morphological root resolution, neighbor index, phrases, contains, and fuzzy suggestions.
pub fn search(
    db: &DbHandles,
    query: &str,
    dir: Direction,
    opts: &SearchOptions,
) -> Result<SearchResponse, String> {
    let query_norm = normalize_query(query, opts.strip_edge_punct);
    if query_norm.is_empty() {
        let resolved_direction = match dir {
            Direction::EnToId => "en-id".to_string(),
            Direction::IdToEn => "id-en".to_string(),
            Direction::Auto => "auto".to_string(),
        };
        return Ok(SearchResponse {
            query: query.to_string(),
            query_norm,
            resolved_direction,
            resolved_root: None,
            exact_entry: None,
            neighbors: Vec::new(),
            phrases: Vec::new(),
            contains: Vec::new(),
            suggestions: Vec::new(),
            alternate_lang_match: None,
        });
    }

    let mut resolved_root: Option<String> = None;
    let mut exact_entry = find_exact_entry(db, &query_norm, dir)?;

    if exact_entry.is_none() {
        if let Some((entry, root)) = resolve_via_forms_or_morphology(db, &query_norm, dir)? {
            exact_entry = Some(entry);
            resolved_root = Some(root);
        }
    }

    let mut compound_phrase_match: Option<String> = None;
    if exact_entry.is_none() && !query_norm.contains(' ') && query_norm.chars().count() >= 5 {
        let (split_entry, phrase_cand) = resolve_compound_space_split(db, &query_norm, dir)?;
        if let Some(detail) = split_entry {
            resolved_root = Some(detail.headword.clone());
            exact_entry = Some(detail);
        } else {
            compound_phrase_match = phrase_cand;
        }
    }

    if let Some(ref mut entry) = exact_entry {
        apply_monolingual_filter(entry, opts);
    }

    let resolved_direction = match dir {
        Direction::EnToId => "en-id".to_string(),
        Direction::IdToEn => "id-en".to_string(),
        Direction::Auto => match exact_entry.as_ref() {
            Some(e) => direction_label_for_lang(&e.lang),
            None => "auto".to_string(),
        },
    };

    let neighbor_anchor = exact_entry
        .as_ref()
        .map(|e| e.headword_norm.as_str())
        .unwrap_or(&query_norm);
    let neighbors = fetch_neighbors(db, neighbor_anchor, dir, opts.words_before, opts.words_after)?;

    let phrases = if opts.show_phrases {
        fetch_phrases(db, &query_norm)?
    } else {
        Vec::new()
    };

    let contains = if opts.show_contains && opts.max_contains > 0 {
        let exact_norm = exact_entry.as_ref().map(|e| e.headword_norm.as_str());
        fetch_contains(db, &query_norm, exact_norm, dir, opts.max_contains)?
    } else {
        Vec::new()
    };

    let alternate_lang_match = if exact_entry.is_none() && dir != Direction::Auto {
        find_alternate_lang_match(db, &query_norm, dir)?
    } else {
        None
    };

    let suggestions = if exact_entry.is_none() {
        let mut list = fetch_suggestions(db, &query_norm, dir)?;
        if let Some(phrase_cand) = compound_phrase_match {
            list.retain(|s| s != &phrase_cand);
            list.insert(0, phrase_cand);
            list.truncate(5);
        }
        list
    } else {
        Vec::new()
    };

    Ok(SearchResponse {
        query: query.to_string(),
        query_norm,
        resolved_direction,
        resolved_root,
        exact_entry,
        neighbors,
        phrases,
        contains,
        suggestions,
        alternate_lang_match,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_databases;
    use rusqlite::Connection;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn test_tmp_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("working")
            .join("test-tmp")
            .join("task4")
            .join(name);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).expect("create task4 tmp dir");
        dir
    }

    fn setup_fixture_db(name: &str) -> (PathBuf, DbHandles) {
        let dir = test_tmp_dir(name);
        let core_path = dir.join("core.db");
        let override_path = dir.join("override.db");
        let user_path = dir.join("user.db");

        let schema_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("pipeline")
            .join("schema.sql");
        let schema = fs::read_to_string(schema_path).expect("read schema.sql");

        let conn = Connection::open(&core_path).expect("open core fixture");
        conn.execute_batch(&schema).expect("apply schema");

        let entries = [
            (1i64, "à la", "a la", "en", Some("/ɑː lɑː/"), "fixture"),
            (2, "alpha", "alpha", "en", None, "fixture"),
            (3, "apa", "apa", "id", None, "fixture"),
            (4, "baik", "baik", "id", None, "fixture"),
            (5, "beta", "beta", "en", None, "fixture"),
            (6, "c++ guide", "c++ guide", "en", None, "fixture"),
            (7, "gamma", "gamma", "en", None, "fixture"),
            (8, "go", "go", "en", Some("/ɡoʊ/"), "fixture"),
            (9, "makan", "makan", "id", None, "fixture"),
            (10, "makan malam", "makan malam", "id", None, "fixture"),
            (11, "makan siang", "makan siang", "id", None, "fixture"),
            (12, "makna", "makna", "id", None, "fixture"),
            (13, "zebra", "zebra", "en", None, "fixture"),
        ];
        for (id, hw, hw_norm, lang, ipa, src) in entries {
            conn.execute(
                "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6)",
                rusqlite::params![id, hw, hw_norm, lang, ipa, src],
            )
            .expect("insert entry");
        }

        let senses = [
            (1i64, "adverb", "id", "menurut cara; sesuai gaya", None),
            (2, "noun", "id", "huruf pertama alfabet Yunani", None),
            (3, "pronoun", "en", "what", None),
            (4, "adjective", "en", "good; fine", None),
            (4, "adjective", "id", "elok; patut", None),
            (5, "noun", "id", "huruf kedua", None),
            (6, "noun", "id", "panduan <script>alert(1)</script>", None),
            (7, "noun", "id", "huruf ketiga", None),
            (8, "verb", "id", "pergi; berangkat", Some("[\"Let's go home.\"]")),
            (9, "verb", "en", "to eat", Some("[\"Saya makan nasi.\"]")),
            (10, "noun", "en", "dinner", None),
            (11, "noun", "en", "lunch", None),
            (12, "noun", "en", "meaning; sense", None),
            (13, "noun", "id", "zebra", None),
        ];
        for (idx, (entry_id, pos, target_lang, def, ex)) in senses.iter().enumerate() {
            conn.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition, examples_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![entry_id, (idx + 1) as i64, pos, target_lang, def, ex],
            )
            .expect("insert sense");
        }

        conn.execute(
            "INSERT INTO forms (form_norm, entry_id, form_label) VALUES ('went', 8, 'past')",
            [],
        )
        .expect("insert form");

        let spell = [
            ("mengapa", "id", 1i64),
            ("apa", "id", 1),
            ("makan", "id", 1),
            ("makna", "id", 1),
            ("baik", "id", 1),
            ("go", "en", 1),
        ];
        for (w, l, r) in spell {
            conn.execute(
                "INSERT INTO spell_lexicon (word_norm, lang, is_root) VALUES (?1, ?2, ?3)",
                rusqlite::params![w, l, r],
            )
            .expect("insert spell_lexicon");
        }

        let phrases = [
            (
                1i64,
                "mari makan malam bersama",
                "let's eat dinner together",
                "mari makan malam bersama",
                "lets eat dinner together",
                "tatoeba",
            ),
            (
                2,
                "belajar bahasa c++ setiap hari",
                "study c++ language every day",
                "belajar bahasa c++ setiap hari",
                "study c++ language every day",
                "fixture",
            ),
            (
                3,
                "pukul 8 a.m. pagi",
                "8 a.m. in the morning",
                "pukul 8 a.m. pagi",
                "8 a.m. in the morning",
                "fixture",
            ),
        ];
        for (id, tid, ten, nid, nen, src) in phrases {
            conn.execute(
                "INSERT INTO phrases (id, text_id, text_en, norm_id, norm_en, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![id, tid, ten, nid, nen, src],
            )
            .expect("insert phrase");
        }

        conn.execute_batch(
            "INSERT INTO entries_fts(entries_fts) VALUES('rebuild');
             INSERT INTO phrases_fts(phrases_fts) VALUES('rebuild');",
        )
        .expect("rebuild fts");
        drop(conn);

        let handles = open_databases(&core_path, &override_path, &user_path)
            .expect("open fixture databases");
        (dir, handles)
    }

    #[test]
    fn test_stemmed_id_and_root_guard_no_overstem() {
        let (dir, db) = setup_fixture_db("stemmed_and_guard");
        let opts = SearchOptions::default();

        let res1 = search(&db, "memakannya", Direction::Auto, &opts).expect("search memakannya");
        assert_eq!(res1.resolved_root.as_deref(), Some("makan"));
        assert_eq!(
            res1.exact_entry.as_ref().map(|e| e.headword_norm.as_str()),
            Some("makan")
        );

        let res2 = search(&db, "diperbaiki", Direction::IdToEn, &opts).expect("search diperbaiki");
        assert_eq!(res2.resolved_root.as_deref(), Some("baik"));
        assert_eq!(
            res2.exact_entry.as_ref().map(|e| e.headword_norm.as_str()),
            Some("baik")
        );

        let res3 = search(&db, "mengapa", Direction::Auto, &opts).expect("search mengapa");
        assert!(
            res3.exact_entry.is_none(),
            "mengapa is not in fixture entries and must NOT overstem to 'apa': {:?}",
            res3.exact_entry
        );
        assert_ne!(
            res3.resolved_root.as_deref(),
            Some("apa"),
            "mengapa must NEVER strip meng- to apa when is_root=1"
        );

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_irregular_forms_and_diacritics_and_xss_safe_raw_data() {
        let (dir, db) = setup_fixture_db("forms_diacritics_xss");
        let opts = SearchOptions::default();

        let went_res = search(&db, "went", Direction::EnToId, &opts).expect("search went");
        assert_eq!(went_res.resolved_root.as_deref(), Some("go"));
        assert_eq!(
            went_res.exact_entry.as_ref().map(|e| e.headword.as_str()),
            Some("go")
        );

        let ala_res = search(&db, "  à la, ", Direction::Auto, &opts).expect("search a la");
        assert!(ala_res.resolved_root.is_none());
        let ala_entry = ala_res.exact_entry.expect("expected exact match for a la");
        assert_eq!(ala_entry.headword_norm, "a la");
        assert_eq!(ala_entry.headword, "à la");

        let xss_res = search(&db, "c++ guide", Direction::Auto, &opts).expect("search xss");
        let xss_entry = xss_res.exact_entry.expect("expected c++ guide entry");
        assert_eq!(
            xss_entry.senses[0].definition,
            "panduan <script>alert(1)</script>"
        );

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_auto_direction_neighbors_phrases_contains_and_user_override() {
        let (dir, db) = setup_fixture_db("neighbors_phrases_user");
        {
            let user = db.user.lock().expect("lock user");
            user.execute(
                "INSERT INTO user_entries (headword, headword_norm, lang, ipa, pos, target_lang, definition, examples_json, tags_json, updated_at)
                 VALUES ('makan', 'makan', 'id', NULL, 'verb', 'en', 'custom user eat definition', '[\"custom example\"]', '[\"custom\"]', 1000)",
                [],
            )
            .expect("insert user override");
        }

        let opts = SearchOptions {
            words_before: 2,
            words_after: 2,
            show_phrases: true,
            show_contains: true,
            max_contains: 1,
            strip_edge_punct: true,
            show_id_monolingual: true,
        };

        let res = search(&db, "makan", Direction::Auto, &opts).expect("search makan");
        assert_eq!(res.resolved_direction, "id-en");
        let entry = res.exact_entry.expect("expected makan entry");
        assert_eq!(entry.origin, "user");
        assert!(
            entry.senses.len() >= 2,
            "user sense should augment core senses: {:?}",
            entry.senses
        );
        assert_eq!(
            entry.senses[0].definition,
            "custom user eat definition"
        );
        assert_eq!(entry.senses[0].origin, "user");
        assert_eq!(entry.senses[1].origin, "core");

        let neighbor_norms: Vec<&str> = res
            .neighbors
            .iter()
            .map(|n| n.headword_norm.as_str())
            .collect();
        assert!(
            neighbor_norms.windows(2).all(|w| w[0] <= w[1]),
            "neighbors must be alphabetically ordered: {neighbor_norms:?}"
        );
        assert!(neighbor_norms.contains(&"makan"));
        assert!(neighbor_norms.len() <= opts.words_before + opts.words_after + 1);

        assert!(
            !res.phrases.is_empty(),
            "expected phrases matching 'makan'"
        );
        assert_eq!(
            res.contains.len(),
            1,
            "contains must be capped at max_contains=1: {:?}",
            res.contains
        );
        assert_ne!(res.contains[0].headword_norm, "makan");

        // Punctuation safety in FTS5 phrase queries
        let punct_opts = SearchOptions {
            strip_edge_punct: false,
            ..opts
        };
        let cpp_res = search(&db, "c++", Direction::Auto, &punct_opts)
            .expect("c++ must not crash FTS5");
        assert!(!cpp_res.phrases.is_empty());
        let am_res = search(&db, "a.m.", Direction::Auto, &punct_opts)
            .expect("a.m. must not crash FTS5");
        assert!(!am_res.phrases.is_empty());

        // Verify get_entry_by_id & Direction::from_str
        let by_id = get_entry_by_id(&db, 8, "core")
            .expect("get_entry_by_id")
            .expect("core entry 8 should exist");
        assert_eq!(by_id.headword, "go");
        assert_eq!(by_id.forms.len(), 1);
        assert_eq!("en-id".parse::<Direction>(), Ok(Direction::EnToId));
        assert_eq!("ID-EN".parse::<Direction>(), Ok(Direction::IdToEn));
        assert_eq!("Auto".parse::<Direction>(), Ok(Direction::Auto));

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_fuzzy_suggestions_on_typo() {
        let (dir, db) = setup_fixture_db("fuzzy_typo");
        let opts = SearchOptions::default();

        let res = search(&db, "maknaa", Direction::Auto, &opts).expect("search maknaa");
        assert!(res.exact_entry.is_none());
        assert!(
            res.suggestions.iter().any(|s| s == "makna" || s == "makan"),
            "expected 'makna' or 'makan' in suggestions: {:?}",
            res.suggestions
        );
        assert!(res.suggestions.len() <= 5);

        assert_eq!(bounded_levenshtein("maknaa", "makna", 2), Some(1));
        assert_eq!(bounded_levenshtein("maknaa", "makan", 2), Some(2));
        assert_eq!(bounded_levenshtein("maknaa", "zebra", 2), None);

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn test_real_core_db_latency_and_morphology() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root");
        let core_path = workspace.join("outputs").join("katabridge-core.db");
        if !core_path.is_file() {
            return;
        }
        let dir = test_tmp_dir("real_core_bench");
        let override_path = dir.join("missing-override.db");
        let user_path = dir.join("user.db");
        let db = open_databases(&core_path, &override_path, &user_path)
            .expect("open real katabridge-core.db");
        let opts = SearchOptions::default();

        let cases = [
            "makan",
            "memakannya",
            "diperbaiki",
            "mengapa",
            "maknaa",
            "went",
            "running",
            "penulisan",
            "anytime",
            "computer",
            "freedom",
            "algorithm",
            "podcast",
            "beautiful",
            "hello",
            "because",
            "doomscroll",
            "daring",
            "gabut",
            "terima kasih",
            "terimakasih",
        ];
        // Prime SQLite/OS page cache across benchmark queries to measure steady-state search latency.
        for q in cases {
            let _ = search(&db, q, Direction::Auto, &opts).expect("warmup search");
        }
        let mut latencies_ms = Vec::new();
        for q in cases {
            let t0 = std::time::Instant::now();
            let res = search(&db, q, Direction::Auto, &opts).expect("real search");
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            latencies_ms.push((q, ms));
            match q {
                "memakannya" => assert_eq!(res.resolved_root.as_deref(), Some("makan")),
                "diperbaiki" => {
                    let entry = res.exact_entry.as_ref().expect("diperbaiki entry");
                    assert!(
                        entry.headword_norm == "diperbaiki"
                            || res.resolved_root.as_deref() == Some("memperbaiki"),
                        "unexpected diperbaiki resolution: headword={}, root={:?}",
                        entry.headword_norm,
                        res.resolved_root
                    );
                }
                "mengapa" => assert_eq!(
                    res.exact_entry.as_ref().map(|e| e.headword_norm.as_str()),
                    Some("mengapa")
                ),
                "maknaa" => assert!(
                    res.suggestions.iter().any(|s| s == "makna" || s == "makan"),
                    "suggestions: {:?}",
                    res.suggestions
                ),
                "terimakasih" => {
                    let entry = res.exact_entry.as_ref().expect("terimakasih entry");
                    assert!(
                        entry.headword_norm == "terimakasih"
                            || (entry.headword_norm == "terima kasih"
                                && res.resolved_root.as_deref() == Some("terima kasih")),
                        "unexpected terimakasih resolution: headword={}, root={:?}",
                        entry.headword_norm,
                        res.resolved_root
                    );
                    assert!(!entry.senses.is_empty());
                }
                "anytime" | "computer" | "freedom" | "algorithm" | "podcast" | "beautiful"
                | "hello" | "because" | "doomscroll" | "daring" | "gabut" | "terima kasih" => {
                    let entry = res
                        .exact_entry
                        .as_ref()
                        .unwrap_or_else(|| panic!("expected exact_entry for '{q}'"));
                    assert!(
                        !entry.senses.is_empty(),
                        "expected senses for '{q}'"
                    );
                    if matches!(
                        q,
                        "anytime" | "computer" | "freedom" | "algorithm" | "podcast" | "beautiful"
                    ) {
                        assert!(
                            !entry.kbbi_explanations.is_empty(),
                            "expected non-empty kbbi_explanations for '{q}'"
                        );
                        assert!(
                            entry
                                .kbbi_explanations
                                .iter()
                                .any(|k| !k.senses.is_empty() && !k.senses[0].definition.is_empty()),
                            "expected real KBBI VI definitions for '{q}': {:?}",
                            entry.kbbi_explanations
                        );
                    }
                }
                _ => {}
            }
        }
        let mut sorted_ms: Vec<f64> = latencies_ms.iter().map(|(_, ms)| *ms).collect();
        sorted_ms.sort_by(|a, b| a.total_cmp(b));
        let p95_idx = ((sorted_ms.len() as f64) * 0.95).ceil() as usize;
        let p95_ms = sorted_ms[p95_idx.saturating_sub(1).min(sorted_ms.len() - 1)];
        for (q, ms) in &latencies_ms {
            eprintln!("real_core_db[{q}] = {ms:.2} ms");
        }
        eprintln!("real_core_db[p95] = {p95_ms:.2} ms");
        assert!(p95_ms < 15.0, "p95 latency {p95_ms:.2} ms (>= 15 ms)");

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_suggestions_reach_later_subprefix_past_dense_prefix() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("working")
            .join("test-tmp")
            .join("task_phase3_1");
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).expect("create task_phase3_1 dir");

        let core_path = dir.join("core.db");
        let override_path = dir.join("override.db");
        let user_path = dir.join("user.db");

        let schema_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("pipeline")
            .join("schema.sql");
        let schema = fs::read_to_string(schema_path).expect("read schema.sql");

        {
            let mut conn = Connection::open(&core_path).expect("open core.db");
            conn.execute_batch(&schema).expect("apply schema");
            let tx = conn.transaction().expect("begin tx");
            {
                let mut e_stmt = tx
                    .prepare(
                        "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                         VALUES (?1, ?2, ?3, 'en', NULL, NULL, 'fixture')",
                    )
                    .expect("prepare entry");
                let mut s_stmt = tx
                    .prepare(
                        "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition)
                         VALUES (?1, 1, 'noun', 'id', 'dummy')",
                    )
                    .expect("prepare sense");

                let mut id = 1i64;
                // Seed >2500 dense "ana..." and "and..." rows so naive p2=an LIMIT 2500 starves "any*"
                for i in 0..1350 {
                    let w = format!("ana{i:04}");
                    e_stmt.execute(rusqlite::params![id, w, w]).expect("ins ana");
                    s_stmt.execute(rusqlite::params![id]).expect("ins ana sense");
                    id += 1;
                }
                for i in 0..1350 {
                    let w = format!("and{i:04}");
                    e_stmt.execute(rusqlite::params![id, w, w]).expect("ins and");
                    s_stmt.execute(rusqlite::params![id]).expect("ins and sense");
                    id += 1;
                }
                for w in ["anytime", "anymore"] {
                    e_stmt.execute(rusqlite::params![id, w, w]).expect("ins any");
                    s_stmt.execute(rusqlite::params![id]).expect("ins any sense");
                    id += 1;
                }
            }
            tx.commit().expect("commit dense prefix fixture");
        }

        let db = open_databases(&core_path, &override_path, &user_path).expect("open dbs");
        let opts = SearchOptions::default();
        let res = search(&db, "anytim", Direction::EnToId, &opts).expect("search anytim");
        assert!(res.exact_entry.is_none());
        assert!(
            res.suggestions.iter().any(|s| s == "anytime"),
            "expected 'anytime' in suggestions, got: {:?}",
            res.suggestions
        );

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_compound_space_split_resolves_missing_joined_word() {
        let (dir, db) = setup_fixture_db("compound_space_split");
        drop(db);

        let core_path = dir.join("core.db");
        let override_path = dir.join("override.db");
        let user_path = dir.join("user.db");
        {
            let core = Connection::open(&core_path).expect("open core rw");
            core.execute(
                "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                 VALUES (20, 'terima kasih', 'terima kasih', 'id', NULL, NULL, 'fixture')",
                [],
            )
            .expect("insert terima kasih");
            core.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition)
                 VALUES (20, 1, 'interjection', 'en', 'thank you')",
                [],
            )
            .expect("insert terima kasih sense");
            core.execute(
                "INSERT INTO phrases (id, text_id, text_en, norm_id, norm_en, source)
                 VALUES (20, 'makan pagi', 'eat breakfast', 'makan pagi', 'eat breakfast', 'fixture')",
                [],
            )
            .expect("insert makan pagi phrase");
        }
        let db = open_databases(&core_path, &override_path, &user_path).expect("reopen dbs");

        let opts = SearchOptions::default();
        let res = search(&db, "terimakasih", Direction::Auto, &opts).expect("search terimakasih");
        assert_eq!(res.resolved_root.as_deref(), Some("terima kasih"));
        let entry = res
            .exact_entry
            .expect("expected compound split to resolve 'terima kasih'");
        assert_eq!(entry.headword, "terima kasih");
        assert_eq!(res.resolved_direction, "id-en");

        let phrase_res =
            search(&db, "makanpagi", Direction::Auto, &opts).expect("search makanpagi");
        assert!(phrase_res.exact_entry.is_none());
        assert_eq!(
            phrase_res.suggestions.first().map(String::as_str),
            Some("makan pagi"),
            "expected phrase compound split at index 0: {:?}",
            phrase_res.suggestions
        );

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_alternate_lang_hint_when_locked_direction_misses() {
        let (dir, db) = setup_fixture_db("alternate_lang_hint");
        let opts = SearchOptions::default();

        // 'makan' is seeded only with lang='id' in setup_fixture_db
        let res = search(&db, "makan", Direction::EnToId, &opts).expect("search makan EnToId");
        assert!(res.exact_entry.is_none());
        assert_eq!(res.alternate_lang_match.as_deref(), Some("id"));

        // When exact match exists in requested direction, alternate_lang_match must be None
        let res_ok = search(&db, "makan", Direction::IdToEn, &opts).expect("search makan IdToEn");
        assert!(res_ok.exact_entry.is_some());
        assert_eq!(res_ok.alternate_lang_match, None);

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_next_prefix_bound_handles_max_unicode_without_hang() {
        assert_eq!(next_prefix_bound("a\u{10FFFF}"), Some("b".to_string()));
        assert_eq!(next_prefix_bound("\u{10FFFF}"), None);
        assert_eq!(next_prefix_bound("ma"), Some("mb".to_string()));
    }

    #[test]
    fn test_en_lookup_hydrates_kbbi_v6_explanations() {
        let (dir, db) = setup_fixture_db("en_kbbi_hydration");
        drop(db);

        let core_path = dir.join("core.db");
        let override_path = dir.join("override.db");
        let user_path = dir.join("user.db");
        {
            let core = Connection::open(&core_path).expect("open core rw");
            core.execute(
                "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                 VALUES (30, 'freedom', 'freedom', 'en', '/ˈfriːdəm/', NULL, 'enwiktionary')",
                [],
            )
            .expect("insert freedom");
            core.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition, source)
                 VALUES (30, 1, 'noun', 'id', 'kebebasan, kemerdekaan', 'enwiktionary')",
                [],
            )
            .expect("insert freedom id sense");
            core.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition, source)
                 VALUES (30, 2, 'noun', 'en', 'the state of being free', 'enwiktionary')",
                [],
            )
            .expect("insert freedom en sense");

            core.execute(
                "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                 VALUES (31, 'kebebasan', 'kebebasan', 'id', '/kə.be.ba.san/', NULL, 'kbbi_v6,idwiktionary')",
                [],
            )
            .expect("insert kebebasan");
            core.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition, examples_json, tags_json, source)
                 VALUES (31, 1, 'noun', 'id', 'keadaan bebas; kemerdekaan', '[\"kebebasan pers\"]', '[\"kbbi\"]', 'kbbi_v6')",
                [],
            )
            .expect("insert kebebasan kbbi sense");

            core.execute(
                "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                 VALUES (32, 'kemerdekaan', 'kemerdekaan', 'id', '/kə.mər.de.ka.an/', NULL, 'kbbi_v6')",
                [],
            )
            .expect("insert kemerdekaan");
            core.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition, examples_json, tags_json, source)
                 VALUES (32, 1, 'noun', 'id', 'keadaan berdiri sendiri; tidak terjajah lagi', '[\"hari kemerdekaan\"]', '[]', 'kbbi_v6')",
                [],
            )
            .expect("insert kemerdekaan kbbi sense");
        }

        let db = open_databases(&core_path, &override_path, &user_path).expect("reopen dbs");
        let res = search(&db, "freedom", Direction::Auto, &SearchOptions::default())
            .expect("search freedom");
        let entry = res.exact_entry.expect("expected freedom entry");
        assert_eq!(entry.lang, "en");
        assert_eq!(entry.kbbi_explanations.len(), 2);

        assert_eq!(entry.kbbi_explanations[0].term, "kebebasan");
        assert_eq!(entry.kbbi_explanations[0].headword, "kebebasan");
        assert_eq!(entry.kbbi_explanations[0].source, "kbbi_v6");
        assert_eq!(
            entry.kbbi_explanations[0].senses[0].definition,
            "keadaan bebas; kemerdekaan"
        );
        assert_eq!(
            entry.kbbi_explanations[0].senses[0].examples,
            vec!["kebebasan pers".to_string()]
        );

        assert_eq!(entry.kbbi_explanations[1].term, "kemerdekaan");
        assert_eq!(entry.kbbi_explanations[1].headword, "kemerdekaan");
        assert_eq!(entry.kbbi_explanations[1].source, "kbbi_v6");
        assert_eq!(
            entry.kbbi_explanations[1].senses[0].definition,
            "keadaan berdiri sendiri; tidak terjajah lagi"
        );
        assert_eq!(
            entry.kbbi_explanations[1].senses[0].examples,
            vec!["hari kemerdekaan".to_string()]
        );

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_id_lookup_prioritizes_kbbi_v6_senses_first() {
        let (dir, db) = setup_fixture_db("id_kbbi_first");
        drop(db);

        let core_path = dir.join("core.db");
        let override_path = dir.join("override.db");
        let user_path = dir.join("user.db");
        {
            let core = Connection::open(&core_path).expect("open core rw");
            core.execute(
                "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                 VALUES (40, 'rumah', 'rumah', 'id', NULL, NULL, 'kbbi_v6,idwiktionary')",
                [],
            )
            .expect("insert rumah");
            core.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition, source)
                 VALUES (40, 0, 'noun', 'id', 'tempat tinggal dari idwiktionary', 'idwiktionary')",
                [],
            )
            .expect("insert rumah idwiktionary");
            core.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition, source)
                 VALUES (40, 1, 'noun', 'id', 'bangunan untuk tempat tinggal', 'kbbi_v6')",
                [],
            )
            .expect("insert rumah kbbi_v6");
        }

        let db = open_databases(&core_path, &override_path, &user_path).expect("reopen dbs");
        let res = search(&db, "rumah", Direction::IdToEn, &SearchOptions::default())
            .expect("search rumah");
        let entry = res.exact_entry.expect("expected rumah entry");
        assert_eq!(entry.senses.len(), 2);
        assert_eq!(entry.senses[0].source, "kbbi_v6");
        assert_eq!(entry.senses[0].definition, "bangunan untuk tempat tinggal");
        assert_eq!(entry.senses[1].source, "idwiktionary");
        assert!(entry.kbbi_explanations.is_empty());

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_user_en_entry_hydrates_kbbi_and_older_core_without_source_col() {
        let dir = test_tmp_dir("legacy_core_no_source_col");
        let core_path = dir.join("legacy-core.db");
        let override_path = dir.join("override.db");
        let user_path = dir.join("user.db");

        {
            let conn = Connection::open(&core_path).expect("open legacy core");
            conn.execute_batch(
                "CREATE TABLE entries (
                    id INTEGER PRIMARY KEY,
                    headword TEXT NOT NULL,
                    headword_norm TEXT NOT NULL,
                    lang TEXT NOT NULL CHECK(lang IN ('en', 'id')),
                    ipa TEXT,
                    etymology TEXT,
                    source TEXT NOT NULL
                );
                CREATE TABLE senses (
                    id INTEGER PRIMARY KEY,
                    entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
                    sense_order INTEGER NOT NULL,
                    pos TEXT,
                    target_lang TEXT NOT NULL CHECK(target_lang IN ('en', 'id')),
                    definition TEXT NOT NULL,
                    examples_json TEXT,
                    synonyms_json TEXT,
                    antonyms_json TEXT,
                    tags_json TEXT
                );
                CREATE TABLE forms (
                    form_norm TEXT NOT NULL,
                    entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
                    form_label TEXT
                );
                CREATE TABLE phrases (
                    id INTEGER PRIMARY KEY,
                    text_id TEXT NOT NULL,
                    text_en TEXT NOT NULL,
                    norm_id TEXT NOT NULL,
                    norm_en TEXT NOT NULL,
                    source TEXT NOT NULL
                );
                CREATE TABLE spell_lexicon (
                    word_norm TEXT NOT NULL,
                    lang TEXT NOT NULL CHECK(lang IN ('en', 'id')),
                    is_root INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY(word_norm, lang)
                );
                CREATE VIRTUAL TABLE entries_fts USING fts5(headword, headword_norm, content='entries', content_rowid='id');
                CREATE VIRTUAL TABLE phrases_fts USING fts5(text_id, text_en, content='phrases', content_rowid='id');",
            )
            .expect("create legacy schema without senses.source");

            conn.execute(
                "INSERT INTO entries (id, headword, headword_norm, lang, ipa, etymology, source)
                 VALUES (1, 'bebas', 'bebas', 'id', NULL, NULL, 'legacy')",
                [],
            )
            .expect("insert bebas");
            // Circular sense equal to term_norm should be skipped; real sense kept
            conn.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition)
                 VALUES (1, 1, 'adj', 'id', 'bebas')",
                [],
            )
            .expect("insert circular sense");
            conn.execute(
                "INSERT INTO senses (entry_id, sense_order, pos, target_lang, definition)
                 VALUES (1, 2, 'adj', 'id', 'lepas sama sekali (tidak terhalang, terganggu, dan sebagainya)')",
                [],
            )
            .expect("insert real sense");
        }

        let db = open_databases(&core_path, &override_path, &user_path).expect("open legacy dbs");
        {
            let user = db.user.lock().expect("lock user");
            user.execute(
                "INSERT INTO user_entries (headword, headword_norm, lang, ipa, pos, target_lang, definition, examples_json, tags_json, updated_at)
                 VALUES ('unfettered', 'unfettered', 'en', NULL, 'adj', 'id', 'bebas (tanpa ikatan)', NULL, NULL, 100)",
                [],
            )
            .expect("insert custom en word");
        }

        let res = search(&db, "unfettered", Direction::Auto, &SearchOptions::default())
            .expect("search unfettered");
        let entry = res.exact_entry.expect("expected unfettered entry");
        assert_eq!(entry.senses[0].source, "user");
        assert_eq!(entry.kbbi_explanations.len(), 1);
        assert_eq!(entry.kbbi_explanations[0].term, "bebas");
        assert_eq!(entry.kbbi_explanations[0].senses.len(), 1);
        assert_eq!(
            entry.kbbi_explanations[0].senses[0].definition,
            "lepas sama sekali (tidak terhalang, terganggu, dan sebagainya)"
        );

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }
}
