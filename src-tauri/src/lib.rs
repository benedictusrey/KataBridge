pub mod clipboard;
pub mod db;
pub mod morphology;
pub mod search;
pub mod updater;
pub mod user_store;

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::path::BaseDirectory;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::db::DbHandles;
use crate::search::{Direction, EntryDetail, SearchOptions, SearchResponse};
use crate::updater::{UpdateCheckResult, UpdateManifest};
use crate::user_store::{
    AppSettings, BookmarkItem, CustomWord, CustomWordInput, HistoryItem, PackImportReport,
};

pub struct AppState {
    pub db: DbHandles,
    pub data_dir: PathBuf,
    pub settings_path: PathBuf,
    pub bundled_core_path: PathBuf,
    pub override_core_path: PathBuf,
    pub settings: Mutex<AppSettings>,
    pub clipboard_enabled: Arc<AtomicBool>,
    pub strip_non_alnum: Arc<AtomicBool>,
    pub full_bounds: Mutex<Option<(u32, u32)>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportResult {
    pub count: usize,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DictionaryStats {
    pub entries_total: usize,
    pub entries_en: usize,
    pub entries_id: usize,
    pub senses_total: usize,
    pub senses_id_mono: usize,
    pub senses_kbbi_v6: usize,
    pub forms: usize,
    pub phrases: usize,
    pub spell_lexicon: usize,
    pub build_date: Option<String>,
    pub profile: Option<String>,
    pub licenses_summary: Option<String>,
    pub user_entries: usize,
    pub imported_entries: usize,
    pub imported_phrases: usize,
    pub active_core_path: String,
    pub data_dir: String,
}

fn resolve_bundled_core_path(app: &AppHandle) -> PathBuf {
    if let Ok(resolved) = app
        .path()
        .resolve("resources/katabridge-core.db", BaseDirectory::Resource)
    {
        if resolved.is_file() {
            return resolved;
        }
    }

    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("outputs").join("katabridge-core.db"));
        candidates.push(cwd.join("src-tauri").join("resources").join("katabridge-core.db"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("outputs").join("katabridge-core.db"));
            candidates.push(
                parent
                    .join("src-tauri")
                    .join("resources")
                    .join("katabridge-core.db"),
            );
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let bundled_sibling = exe_dir.join("resources").join("katabridge-core.db");
            if bundled_sibling.is_file() {
                return bundled_sibling;
            }
            let direct_sibling = exe_dir.join("katabridge-core.db");
            if direct_sibling.is_file() {
                return direct_sibling;
            }
        }
        for ancestor in exe.ancestors() {
            let out_db = ancestor.join("outputs").join("katabridge-core.db");
            if out_db.is_file() {
                return out_db;
            }
            let res_db = ancestor
                .join("src-tauri")
                .join("resources")
                .join("katabridge-core.db");
            if res_db.is_file() {
                return res_db;
            }
        }
    }

    for candidate in &candidates {
        if candidate.is_file() {
            return candidate.clone();
        }
    }

    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("resources/katabridge-core.db"))
}

fn resolve_default_export_dir(data_dir: &Path) -> PathBuf {
    if let Some(workspace) = data_dir.parent() {
        let outputs_dir = workspace.join("outputs");
        if outputs_dir.is_dir() {
            return outputs_dir.join("exports");
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let outputs_dir = cwd.join("outputs");
        if outputs_dir.is_dir() {
            return outputs_dir.join("exports");
        }
        if let Some(parent) = cwd.parent() {
            let parent_outputs = parent.join("outputs");
            if parent_outputs.is_dir() {
                return parent_outputs.join("exports");
            }
        }
    }
    data_dir.to_path_buf()
}

fn apply_window_opacity(window: &WebviewWindow, opacity: f64) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{COLORREF, HWND};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, SetLayeredWindowAttributes, SetWindowLongW, GWL_EXSTYLE, LWA_ALPHA,
            WS_EX_LAYERED,
        };

        let clamped = if opacity.is_finite() {
            opacity.clamp(0.35, 1.0)
        } else {
            1.0
        };

        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = HWND(raw_hwnd.0 as _);
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let layered_bit = WS_EX_LAYERED.0 as i32;
            if clamped >= 0.999 {
                if (ex_style & layered_bit) != 0 {
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                    SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style & !layered_bit);
                }
            } else {
                let alpha_u8 = (clamped * 255.0).round().clamp(1.0, 255.0) as u8;
                if (ex_style & layered_bit) == 0 {
                    SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style | layered_bit);
                }
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha_u8, LWA_ALPHA);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, opacity);
    }
}

fn show_and_focus_window(win: &WebviewWindow) {
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
}

fn toggle_window_visibility(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
        } else {
            show_and_focus_window(&win);
        }
    }
}

fn apply_compact_mode_window(
    app: &AppHandle,
    state: &AppState,
    enabled: bool,
    always_on_top_pref: bool,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        if enabled {
            if let Ok(phys) = win.inner_size() {
                let scale = win.scale_factor().unwrap_or(1.0);
                let logical = phys.to_logical::<u32>(scale);
                if logical.width >= 500 && logical.height >= 360 {
                    if let Ok(mut bounds) = state.full_bounds.lock() {
                        *bounds = Some((logical.width, logical.height));
                    }
                }
            }
            win.set_min_size(Some(LogicalSize::new(400u32, 280u32)))
                .map_err(|e| format!("failed to set compact min_size: {e}"))?;
            win.set_size(LogicalSize::new(500u32, 400u32))
                .map_err(|e| format!("failed to set compact window size: {e}"))?;
            win.set_always_on_top(true)
                .map_err(|e| format!("failed to enable always_on_top: {e}"))?;
        } else {
            let (w, h) = state
                .full_bounds
                .lock()
                .ok()
                .and_then(|g| *g)
                .unwrap_or((1040, 700));
            let target_w = w.max(720);
            let target_h = h.max(500);
            win.set_min_size(Some(LogicalSize::new(720u32, 500u32)))
                .map_err(|e| format!("failed to restore full min_size: {e}"))?;
            win.set_size(LogicalSize::new(target_w, target_h))
                .map_err(|e| format!("failed to restore full window size: {e}"))?;
            win.set_always_on_top(always_on_top_pref)
                .map_err(|e| format!("failed to update always_on_top: {e}"))?;
        }
    }
    Ok(())
}

fn set_compact_mode_internal(
    app: &AppHandle,
    state: &AppState,
    enabled: bool,
) -> Result<bool, String> {
    let always_on_top_pref = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?
        .always_on_top;
    apply_compact_mode_window(app, state, enabled, always_on_top_pref)?;
    {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings mutex poisoned".to_string())?;
        guard.compact_mode = enabled;
        user_store::save_settings(&state.settings_path, &guard)?;
    }
    let _ = app.emit("compact-mode-changed", enabled);
    Ok(enabled)
}

#[tauri::command]
fn search_dictionary(
    query: String,
    direction: String,
    record_history: Option<bool>,
    state: State<AppState>,
) -> Result<SearchResponse, String> {
    let dir = Direction::from_str(&direction)?;
    let (opts, max_history) = {
        let s = state
            .settings
            .lock()
            .map_err(|_| "settings mutex poisoned".to_string())?;
        (
            SearchOptions {
                words_before: s.words_before,
                words_after: s.words_after,
                show_phrases: s.show_phrases,
                show_contains: s.show_contains,
                max_contains: s.max_contains,
                strip_edge_punct: s.auto_strip_non_alnum,
                show_id_monolingual: s.show_id_monolingual,
            },
            s.max_history,
        )
    };

    let response = search::search(&state.db, &query, dir, &opts)?;
    if record_history.unwrap_or(false) && !response.query_norm.is_empty() {
        user_store::record_history(
            &state.db,
            &response.query,
            &response.resolved_direction,
            max_history,
        )?;
    }
    Ok(response)
}

#[tauri::command]
fn get_entry(
    id: i64,
    origin: String,
    state: State<AppState>,
) -> Result<Option<EntryDetail>, String> {
    search::get_entry_by_id(&state.db, id, &origin)
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Result<AppSettings, String> {
    let guard = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
fn update_settings(
    settings: AppSettings,
    app: AppHandle,
    state: State<AppState>,
) -> Result<AppSettings, String> {
    user_store::save_settings(&state.settings_path, &settings)?;
    let saved = user_store::load_settings(&state.settings_path);

    let (prev_shortcut, prev_compact) = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings mutex poisoned".to_string())?;
        let prev_sc = guard.global_shortcut.clone();
        let prev_cmp = guard.compact_mode;
        *guard = saved.clone();
        (prev_sc, prev_cmp)
    };

    state
        .clipboard_enabled
        .store(saved.clipboard_monitor, Ordering::Relaxed);
    state
        .strip_non_alnum
        .store(saved.auto_strip_non_alnum, Ordering::Relaxed);

    if prev_compact != saved.compact_mode {
        apply_compact_mode_window(&app, &state, saved.compact_mode, saved.always_on_top)?;
        let _ = app.emit("compact-mode-changed", saved.compact_mode);
    } else if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(saved.compact_mode || saved.always_on_top);
    }

    if let Some(win) = app.get_webview_window("main") {
        apply_window_opacity(&win, saved.opacity);
    }

    if prev_shortcut != saved.global_shortcut {
        let gs = app.global_shortcut();
        if !prev_shortcut.trim().is_empty() {
            let _ = gs.unregister(prev_shortcut.as_str());
        }
        if !saved.global_shortcut.trim().is_empty() {
            let _ = gs.register(saved.global_shortcut.as_str());
        }
    }

    Ok(saved)
}

#[tauri::command]
fn set_compact_mode(
    enabled: bool,
    app: AppHandle,
    state: State<AppState>,
) -> Result<bool, String> {
    set_compact_mode_internal(&app, &state, enabled)
}

#[tauri::command]
fn set_clipboard_monitor(enabled: bool, state: State<AppState>) -> Result<bool, String> {
    state.clipboard_enabled.store(enabled, Ordering::Relaxed);
    let mut guard = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?;
    guard.clipboard_monitor = enabled;
    user_store::save_settings(&state.settings_path, &guard)?;
    Ok(enabled)
}

#[tauri::command]
fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        win.hide()
            .map_err(|e| format!("failed to hide window to tray: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn list_history(sort_alpha: bool, state: State<AppState>) -> Result<Vec<HistoryItem>, String> {
    user_store::get_history(&state.db, sort_alpha)
}

#[tauri::command]
fn clear_history(state: State<AppState>) -> Result<(), String> {
    user_store::clear_history(&state.db)
}

#[tauri::command]
fn toggle_bookmark(
    headword: String,
    lang: String,
    state: State<AppState>,
) -> Result<bool, String> {
    user_store::toggle_bookmark(&state.db, &headword, &lang)
}

#[tauri::command]
fn list_bookmarks(state: State<AppState>) -> Result<Vec<BookmarkItem>, String> {
    user_store::list_bookmarks(&state.db)
}

#[tauri::command]
fn list_custom_words(state: State<AppState>) -> Result<Vec<CustomWord>, String> {
    user_store::list_custom_words(&state.db)
}

#[tauri::command]
fn save_custom_word(input: CustomWordInput, state: State<AppState>) -> Result<i64, String> {
    user_store::upsert_custom_word(&state.db, input)
}

#[tauri::command]
fn delete_custom_word(id: i64, state: State<AppState>) -> Result<(), String> {
    user_store::delete_custom_word(&state.db, id)
}

#[tauri::command]
fn export_custom_words(
    dest_path: Option<String>,
    state: State<AppState>,
) -> Result<ExportResult, String> {
    let target = match dest_path {
        Some(raw) if !raw.trim().is_empty() => PathBuf::from(raw.trim()),
        _ => resolve_default_export_dir(&state.data_dir).join("katabridge-custom-words.jsonl"),
    };
    let count = user_store::export_custom_words_jsonl(&state.db, &target)?;
    Ok(ExportResult {
        count,
        path: target.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
fn import_vocab_pack(path: String, state: State<AppState>) -> Result<PackImportReport, String> {
    user_store::import_vocab_pack(&state.db, Path::new(&path))
}

#[tauri::command]
fn get_dictionary_stats(state: State<AppState>) -> Result<DictionaryStats, String> {
    let (
        entries_total,
        entries_en,
        entries_id,
        senses_total,
        senses_id_mono,
        senses_kbbi_v6,
        forms,
        phrases,
        spell_lexicon,
        build_date,
        profile,
        licenses_summary,
    ) = {
        let core = state
            .db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;

        let get_meta = |k: &str| -> Result<Option<String>, String> {
            core.query_row("SELECT value FROM meta WHERE key = ?1", [k], |r| r.get(0))
                .optional()
                .map_err(|e| format!("failed to query core meta '{k}': {e}"))
        };

        let build_date = get_meta("build_date")?;
        let profile = get_meta("profile")?;
        let licenses_summary = get_meta("licenses_summary")?;
        let counts_json = get_meta("counts_json")?;

        let parsed: Option<serde_json::Value> =
            counts_json.and_then(|raw| serde_json::from_str(&raw).ok());
        let json_count = |key: &str| -> Option<usize> {
            parsed
                .as_ref()
                .and_then(|v| v.get(key))
                .and_then(|n| n.as_u64())
                .map(|n| n as usize)
        };

        let count_sql = |sql: &str| -> Result<usize, String> {
            let n: i64 = core
                .query_row(sql, [], |r| r.get(0))
                .map_err(|e| format!("failed to count core table: {e}"))?;
            Ok(n.max(0) as usize)
        };

        let entries_total = match json_count("entries_total") {
            Some(v) => v,
            None => count_sql("SELECT COUNT(*) FROM entries")?,
        };
        let entries_en = match json_count("entries_en") {
            Some(v) => v,
            None => count_sql("SELECT COUNT(*) FROM entries WHERE lang = 'en'")?,
        };
        let entries_id = match json_count("entries_id") {
            Some(v) => v,
            None => count_sql("SELECT COUNT(*) FROM entries WHERE lang = 'id'")?,
        };
        let senses_total = match json_count("senses_total") {
            Some(v) => v,
            None => count_sql("SELECT COUNT(*) FROM senses")?,
        };
        let senses_id_mono = match json_count("senses_id_mono") {
            Some(v) => v,
            None => count_sql(
                "SELECT COUNT(*) FROM senses s JOIN entries e ON e.id = s.entry_id WHERE e.lang = 'id' AND s.target_lang = 'id'",
            )?,
        };
        let senses_kbbi_v6 = json_count("senses_kbbi_v6").unwrap_or(0);
        let forms = match json_count("forms") {
            Some(v) => v,
            None => count_sql("SELECT COUNT(*) FROM forms")?,
        };
        let phrases = match json_count("phrases") {
            Some(v) => v,
            None => count_sql("SELECT COUNT(*) FROM phrases")?,
        };
        let spell_lexicon = match json_count("spell_lexicon") {
            Some(v) => v,
            None => count_sql("SELECT COUNT(*) FROM spell_lexicon")?,
        };

        (
            entries_total,
            entries_en,
            entries_id,
            senses_total,
            senses_id_mono,
            senses_kbbi_v6,
            forms,
            phrases,
            spell_lexicon,
            build_date,
            profile,
            licenses_summary,
        )
    };

    let (user_entries, imported_entries, imported_phrases) = {
        let user = state
            .db
            .user
            .lock()
            .map_err(|_| "user db mutex poisoned".to_string())?;
        let count_user = |sql: &str| -> Result<usize, String> {
            let n: i64 = user
                .query_row(sql, [], |r| r.get(0))
                .map_err(|e| format!("failed to count user table: {e}"))?;
            Ok(n.max(0) as usize)
        };
        (
            count_user("SELECT COUNT(*) FROM user_entries")?,
            count_user("SELECT COUNT(*) FROM imported_entries")?,
            count_user("SELECT COUNT(*) FROM imported_phrases")?,
        )
    };

    let active_core_path = state
        .db
        .core_path
        .lock()
        .map_err(|_| "core_path mutex poisoned".to_string())?
        .to_string_lossy()
        .into_owned();

    Ok(DictionaryStats {
        entries_total,
        entries_en,
        entries_id,
        senses_total,
        senses_id_mono,
        senses_kbbi_v6,
        forms,
        phrases,
        spell_lexicon,
        build_date,
        profile,
        licenses_summary,
        user_entries,
        imported_entries,
        imported_phrases,
        active_core_path,
        data_dir: state.data_dir.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
fn check_dataset_update(
    manifest_url: Option<String>,
    state: State<AppState>,
) -> Result<UpdateCheckResult, String> {
    let url = match manifest_url {
        Some(u) if !u.trim().is_empty() => u.trim().to_string(),
        _ => state
            .settings
            .lock()
            .map_err(|_| "settings mutex poisoned".to_string())?
            .update_manifest_url
            .trim()
            .to_string(),
    };

    let current_build_date: Option<String> = {
        let core = state
            .db
            .core
            .lock()
            .map_err(|_| "core db mutex poisoned".to_string())?;
        core.query_row(
            "SELECT value FROM meta WHERE key = 'build_date'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("failed to query current build_date: {e}"))?
    };

    let latest = updater::fetch_update_manifest(&url)?;
    let update_available = match &current_build_date {
        Some(cur) => latest.build_date.as_str() > cur.as_str(),
        None => true,
    };
    let message = if update_available {
        format!("Update available: {} ({})", latest.version, latest.build_date)
    } else {
        format!("Core dictionary is up to date ({}).", latest.build_date)
    };

    Ok(UpdateCheckResult {
        update_available,
        current_build_date,
        latest: Some(latest),
        message,
    })
}

#[tauri::command]
fn apply_dataset_update(
    manifest: UpdateManifest,
    state: State<AppState>,
) -> Result<String, String> {
    updater::download_and_apply_update(
        &manifest,
        &state.override_core_path,
        &state.bundled_core_path,
        &state.db,
    )
}

pub(crate) fn validate_external_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| "Only https:// URLs are allowed.".to_string())?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || !host.contains('.') {
        return Err("URL must include a valid host.".to_string());
    }
    if !trimmed.bytes().all(|b| {
        b.is_ascii_graphic()
            && !matches!(b, b'"' | b'\'' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'|' | b'&')
    }) {
        return Err("URL contains unsupported characters.".to_string());
    }
    Ok(trimmed)
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let valid = validate_external_url(&url)?;
    #[cfg(windows)]
    let status = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", valid])
        .spawn();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(valid).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open").arg(valid).spawn();

    status
        .map(|_| ())
        .map_err(|e| format!("failed to launch browser: {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                show_and_focus_window(&win);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Some(win) = app.get_webview_window("main") {
                            show_and_focus_window(&win);
                            let _ = app.emit("focus-search", ());
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let app_data_fallback = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("data"));
            let data_dir = db::resolve_data_dir(&app_data_fallback);
            let settings_path = data_dir.join("settings.json");
            let override_core_path = data_dir.join("core-override.db");
            let user_db_path = data_dir.join("user.db");
            let bundled_core_path = resolve_bundled_core_path(app.handle());

            let settings = user_store::load_settings(&settings_path);
            let handles =
                db::open_databases(&bundled_core_path, &override_core_path, &user_db_path)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

            let clipboard_enabled = Arc::new(AtomicBool::new(settings.clipboard_monitor));
            let strip_non_alnum = Arc::new(AtomicBool::new(settings.auto_strip_non_alnum));

            let initial_compact = settings.compact_mode;
            let initial_top = settings.always_on_top;
            let initial_opacity = settings.opacity;
            let initial_shortcut = settings.global_shortcut.clone();

            app.manage(AppState {
                db: handles,
                data_dir,
                settings_path,
                bundled_core_path,
                override_core_path,
                settings: Mutex::new(settings),
                clipboard_enabled: Arc::clone(&clipboard_enabled),
                strip_non_alnum: Arc::clone(&strip_non_alnum),
                full_bounds: Mutex::new(None),
            });

            if initial_compact {
                let state = app.state::<AppState>();
                let _ = apply_compact_mode_window(app.handle(), &state, true, initial_top);
            } else if initial_top {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_always_on_top(true);
                }
            }

            if let Some(win) = app.get_webview_window("main") {
                apply_window_opacity(&win, initial_opacity);
                let _ = win.center();
            }

            clipboard::spawn_clipboard_watcher(
                app.handle().clone(),
                clipboard_enabled,
                strip_non_alnum,
            );

            if !initial_shortcut.trim().is_empty() {
                let _ = app.global_shortcut().register(initial_shortcut.as_str());
            }

            let show_hide_item =
                MenuItemBuilder::with_id("tray_show_hide", "Show / Hide KataBridge").build(app)?;
            let compact_item =
                MenuItemBuilder::with_id("tray_compact", "Compact Mode").build(app)?;
            let clipboard_item =
                MenuItemBuilder::with_id("tray_clipboard", "Toggle Clipboard Monitor")
                    .build(app)?;
            let about_item =
                MenuItemBuilder::with_id("tray_about", "About KataBridge").build(app)?;
            let quit_item = MenuItemBuilder::with_id("tray_quit", "Quit").build(app)?;

            let tray_menu = MenuBuilder::new(app)
                .items(&[
                    &show_hide_item,
                    &compact_item,
                    &clipboard_item,
                    &about_item,
                    &quit_item,
                ])
                .build()?;

            let mut tray_builder = TrayIconBuilder::new()
                .tooltip("KataBridge")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "tray_show_hide" => toggle_window_visibility(app),
                    "tray_compact" => {
                        let state = app.state::<AppState>();
                        let next_compact = state
                            .settings
                            .lock()
                            .map(|s| !s.compact_mode)
                            .unwrap_or(true);
                        let _ = set_compact_mode_internal(app, &state, next_compact);
                    }
                    "tray_clipboard" => {
                        let state = app.state::<AppState>();
                        let next = !state.clipboard_enabled.load(Ordering::Relaxed);
                        state.clipboard_enabled.store(next, Ordering::Relaxed);
                        if let Ok(mut guard) = state.settings.lock() {
                            guard.clipboard_monitor = next;
                            let _ = user_store::save_settings(&state.settings_path, &guard);
                        }
                        let _ = app.emit("clipboard-monitor-changed", next);
                    }
                    "tray_about" => {
                        if let Some(win) = app.get_webview_window("main") {
                            show_and_focus_window(&win);
                        }
                        let _ = app.emit("open-about", ());
                    }
                    "tray_quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_window_visibility(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search_dictionary,
            get_entry,
            get_settings,
            update_settings,
            set_compact_mode,
            set_clipboard_monitor,
            hide_to_tray,
            list_history,
            clear_history,
            toggle_bookmark,
            list_bookmarks,
            list_custom_words,
            save_custom_word,
            delete_custom_word,
            export_custom_words,
            import_vocab_pack,
            get_dictionary_stats,
            check_dataset_update,
            apply_dataset_update,
            open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KataBridge");
}

#[cfg(test)]
mod tests {
    use super::validate_external_url;

    #[test]
    fn test_validate_external_url() {
        assert_eq!(
            validate_external_url("https://github.com/benedictusrey").unwrap(),
            "https://github.com/benedictusrey"
        );
        assert!(validate_external_url("http://github.com/benedictusrey").is_err());
        assert!(validate_external_url("file:///C:/Windows/System32").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("https://github.com/foo\"bar").is_err());
        assert!(validate_external_url("https://github.com/foo bar").is_err());
    }
}
