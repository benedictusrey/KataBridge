use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use rusqlite::{Connection, OpenFlags};

static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);

const REQUIRED_CORE_TABLES: &[&str] = &[
    "entries",
    "senses",
    "forms",
    "phrases",
    "spell_lexicon",
];

pub struct DbHandles {
    pub core: Mutex<Connection>,
    pub user: Mutex<Connection>,
    pub core_path: Mutex<PathBuf>,
}

/// Probe whether `dir` exists and allows creating and deleting a file.
fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let seq = PROBE_SEQ.fetch_add(1, Ordering::Relaxed);
    let probe_name = format!(".katabridge_write_probe_{}_{}", std::process::id(), seq);
    let probe_path = dir.join(probe_name);
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
    {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe_path);
            true
        }
        Err(_) => false,
    }
}

/// Return true when `path` lives inside a macOS `.app` bundle (where sidecar `data/` writes fail or break codesigning).
fn is_inside_macos_app_bundle(path: &Path) -> bool {
    path.components().any(|c| {
        c.as_os_str()
            .to_str()
            .is_some_and(|s| s.ends_with(".app"))
    })
}

/// Collect candidate base directories (ordered by priority) for a local `data/` directory.
fn local_base_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let in_target = exe_dir
                .components()
                .any(|c| c.as_os_str() == "target");
            if in_target {
                // Walk up from target/<profile>/... (and optional src-tauri/) to workspace root.
                for ancestor in exe_dir.ancestors() {
                    if ancestor.join("data").is_dir() || ancestor.join("pipeline").is_dir() {
                        candidates.push(ancestor.to_path_buf());
                        break;
                    }
                }
            } else if !is_inside_macos_app_bundle(exe_dir) {
                candidates.push(exe_dir.to_path_buf());
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.clone());
        if cwd.file_name().is_some_and(|n| n == "src-tauri") {
            if let Some(parent) = cwd.parent() {
                candidates.push(parent.to_path_buf());
            }
        }
    }

    candidates
}

/// Resolve the runtime data directory.
///
/// Priority:
/// 1. Non-empty `KATABRIDGE_DATA_DIR` environment variable.
/// 2. `<base>/data` under a writable executable/workspace directory.
/// 3. `app_data_fallback` (e.g. `%APPDATA%\KataBridge`).
pub fn resolve_data_dir(app_data_fallback: &Path) -> PathBuf {
    if let Ok(env_val) = std::env::var("KATABRIDGE_DATA_DIR") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            let env_path = PathBuf::from(trimmed);
            if fs::create_dir_all(&env_path).is_ok() {
                return env_path;
            }
        }
    }

    for base in local_base_candidates() {
        let data_dir = base.join("data");
        if data_dir.is_dir() {
            if is_dir_writable(&data_dir) {
                return data_dir;
            }
        } else if is_dir_writable(&base) && fs::create_dir_all(&data_dir).is_ok() {
            return data_dir;
        }
    }

    let _ = fs::create_dir_all(app_data_fallback);
    app_data_fallback.to_path_buf()
}

/// Initialize the read-write user database schema and pragmas idempotently.
pub fn init_user_db(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;

         CREATE TABLE IF NOT EXISTS user_entries (
             id INTEGER PRIMARY KEY,
             headword TEXT NOT NULL,
             headword_norm TEXT NOT NULL,
             lang TEXT NOT NULL CHECK(lang IN ('en', 'id')),
             ipa TEXT,
             pos TEXT,
             target_lang TEXT NOT NULL CHECK(target_lang IN ('en', 'id')),
             definition TEXT NOT NULL,
             examples_json TEXT,
             tags_json TEXT,
             updated_at INTEGER NOT NULL
         );

         CREATE TABLE IF NOT EXISTS user_phrases (
             id INTEGER PRIMARY KEY,
             text_id TEXT NOT NULL,
             text_en TEXT NOT NULL,
             norm_id TEXT NOT NULL,
             norm_en TEXT NOT NULL,
             updated_at INTEGER NOT NULL
         );

         CREATE TABLE IF NOT EXISTS history (
             id INTEGER PRIMARY KEY,
             query TEXT NOT NULL,
             query_norm TEXT NOT NULL UNIQUE,
             lang TEXT NOT NULL,
             searched_at INTEGER NOT NULL
         );

         CREATE TABLE IF NOT EXISTS bookmarks (
             id INTEGER PRIMARY KEY,
             headword TEXT NOT NULL,
             headword_norm TEXT NOT NULL,
             lang TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             UNIQUE(headword_norm, lang)
         );

         CREATE TABLE IF NOT EXISTS imported_entries (
             id INTEGER PRIMARY KEY,
             headword TEXT NOT NULL,
             headword_norm TEXT NOT NULL,
             lang TEXT NOT NULL CHECK(lang IN ('en', 'id')),
             pos TEXT,
             target_lang TEXT NOT NULL CHECK(target_lang IN ('en', 'id')),
             definition TEXT NOT NULL,
             source TEXT NOT NULL
         );

         CREATE TABLE IF NOT EXISTS imported_phrases (
             id INTEGER PRIMARY KEY,
             text_id TEXT NOT NULL,
             text_en TEXT NOT NULL,
             norm_id TEXT NOT NULL,
             norm_en TEXT NOT NULL,
             source TEXT NOT NULL
         );

         CREATE INDEX IF NOT EXISTS idx_user_entries_norm_lang
             ON user_entries(headword_norm, lang);
         CREATE INDEX IF NOT EXISTS idx_imported_entries_norm_lang
             ON imported_entries(headword_norm, lang);
         CREATE INDEX IF NOT EXISTS idx_imported_phrases_norm_id
             ON imported_phrases(norm_id);
         CREATE INDEX IF NOT EXISTS idx_imported_phrases_norm_en
             ON imported_phrases(norm_en);

         CREATE VIRTUAL TABLE IF NOT EXISTS imported_fts USING fts5(
             headword,
             headword_norm,
             content='imported_entries',
             content_rowid='id'
         );

         CREATE VIRTUAL TABLE IF NOT EXISTS imported_phrases_fts USING fts5(
             text_id,
             text_en,
             content='imported_phrases',
             content_rowid='id'
         );",
    )
}

/// Fast startup check verifying the SQLite header and required core tables exist without
/// scanning the entire multi-hundred-megabyte database on every launch.
fn verify_core_schema_fast(conn: &Connection) -> Result<(), String> {
    for table in REQUIRED_CORE_TABLES {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to inspect sqlite_master for '{table}': {e}"))?;
        if exists == 0 {
            return Err(format!("missing required table '{table}'"));
        }
    }
    Ok(())
}

/// Validate that a core database passes SQLite integrity checks and has all required tables.
pub fn validate_core_db(conn: &Connection) -> Result<(), String> {
    let check_result: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| format!("integrity_check failed: {e}"))?;

    if !check_result.eq_ignore_ascii_case("ok") {
        return Err(format!("integrity_check returned: {check_result}"));
    }

    verify_core_schema_fast(conn)
}

fn apply_readonly_perf_pragmas(conn: &Connection) {
    let _ = conn.execute_batch(
        "PRAGMA cache_size = -16384; PRAGMA mmap_size = 536870912; PRAGMA temp_store = MEMORY;",
    );
}

fn open_fast_core_readonly(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err(format!("database file does not exist: {}", path.display()));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("unable to open read-only core db '{}': {e}", path.display()))?;
    verify_core_schema_fast(&conn)?;
    apply_readonly_perf_pragmas(&conn);
    Ok(conn)
}

fn open_validated_core_readonly(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err(format!("database file does not exist: {}", path.display()));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("unable to open read-only core db '{}': {e}", path.display()))?;
    validate_core_db(&conn)?;
    apply_readonly_perf_pragmas(&conn);
    Ok(conn)
}

/// Open the read-only core database (preferring a valid `override_core`, else `bundled_core`)
/// and the read-write WAL `user_path` database.
pub fn open_databases(
    bundled_core: &Path,
    override_core: &Path,
    user_path: &Path,
) -> Result<DbHandles, String> {
    let (core_conn, active_core_path) = if override_core.exists() {
        match open_fast_core_readonly(override_core) {
            Ok(conn) => (conn, override_core.to_path_buf()),
            Err(_) => {
                let conn = open_fast_core_readonly(bundled_core).map_err(|e| {
                    format!(
                        "override core invalid and bundled core '{}' failed: {e}",
                        bundled_core.display()
                    )
                })?;
                (conn, bundled_core.to_path_buf())
            }
        }
    } else {
        let conn = open_fast_core_readonly(bundled_core).map_err(|e| {
            format!("bundled core '{}' failed: {e}", bundled_core.display())
        })?;
        (conn, bundled_core.to_path_buf())
    };

    if let Some(parent) = user_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("failed to create user db directory '{}': {e}", parent.display())
            })?;
        }
    }

    let user_conn = Connection::open(user_path)
        .map_err(|e| format!("failed to open user db '{}': {e}", user_path.display()))?;
    init_user_db(&user_conn)
        .map_err(|e| format!("failed to initialize user db '{}': {e}", user_path.display()))?;

    Ok(DbHandles {
        core: Mutex::new(core_conn),
        user: Mutex::new(user_conn),
        core_path: Mutex::new(active_core_path),
    })
}

/// Validate a candidate replacement core database and atomically swap it into `handles`.
pub fn reload_core_db(handles: &DbHandles, new_core: &Path) -> Result<(), String> {
    let new_conn = open_validated_core_readonly(new_core)?;
    let mut core_guard = handles
        .core
        .lock()
        .map_err(|_| "core db mutex poisoned".to_string())?;
    let mut path_guard = handles
        .core_path
        .lock()
        .map_err(|_| "core_path mutex poisoned".to_string())?;
    *core_guard = new_conn;
    *path_guard = new_core.to_path_buf();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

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

    fn create_valid_core_db(path: &Path) {
        let schema_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("pipeline")
            .join("schema.sql");
        let schema = fs::read_to_string(&schema_path).expect("read pipeline/schema.sql");
        let conn = Connection::open(path).expect("create core db");
        conn.execute_batch(&schema).expect("apply schema.sql");
    }

    #[test]
    fn test_open_databases_readonly_core_and_wal_user() {
        let dir = test_tmp_dir("task1_ro");
        let bundled_core = dir.join("core.db");
        let override_core = dir.join("core-override.db");
        let user_path = dir.join("user.db");
        create_valid_core_db(&bundled_core);

        let handles = open_databases(&bundled_core, &override_core, &user_path)
            .expect("open_databases should succeed");

        {
            let core = handles.core.lock().expect("lock core");
            let create_res = core.execute("CREATE TABLE evil (id INTEGER PRIMARY KEY)", []);
            assert!(create_res.is_err(), "core db must reject CREATE TABLE");

            let insert_res = core.execute(
                "INSERT INTO entries (headword, headword_norm, lang, source) VALUES ('test', 'test', 'en', 't')",
                [],
            );
            assert!(insert_res.is_err(), "core db must reject INSERT");
        }

        {
            let user = handles.user.lock().expect("lock user");
            let journal_mode: String = user
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .expect("query journal_mode");
            assert_eq!(journal_mode.to_lowercase(), "wal");

            for table in [
                "user_entries",
                "user_phrases",
                "history",
                "bookmarks",
                "imported_entries",
                "imported_phrases",
                "imported_fts",
                "imported_phrases_fts",
            ] {
                let count: i64 = user
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE name = ?1",
                        [table],
                        |r| r.get(0),
                    )
                    .expect("query sqlite_master");
                assert_eq!(count, 1, "missing user table {}", table);
            }

            init_user_db(&user).expect("init_user_db must be idempotent");
        }

        drop(handles);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_open_databases_falls_back_when_override_corrupt() {
        let dir = test_tmp_dir("task1_fallback");
        let bundled_core = dir.join("core.db");
        let override_core = dir.join("core-override.db");
        let user_path = dir.join("user.db");

        create_valid_core_db(&bundled_core);
        fs::write(&override_core, b"not a valid sqlite database at all")
            .expect("write corrupt file");

        let handles = open_databases(&bundled_core, &override_core, &user_path)
            .expect("should fall back to bundled_core when override is corrupt");
        let active_path = handles.core_path.lock().expect("lock core_path").clone();
        assert_eq!(active_path, bundled_core);

        drop(handles);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_resolve_data_dir_respects_env_and_local_writable() {
        struct EnvVarGuard {
            key: &'static str,
            prev: Option<std::ffi::OsString>,
        }
        impl EnvVarGuard {
            fn capture(key: &'static str) -> Self {
                Self {
                    key,
                    prev: std::env::var_os(key),
                }
            }
        }
        impl Drop for EnvVarGuard {
            fn drop(&mut self) {
                match &self.prev {
                    Some(val) => std::env::set_var(self.key, val),
                    None => std::env::remove_var(self.key),
                }
            }
        }

        let _guard = ENV_LOCK.lock().expect("lock env");
        let _env_restore = EnvVarGuard::capture("KATABRIDGE_DATA_DIR");
        let dir = test_tmp_dir("task1_env");
        let env_dir = dir.join("custom_data");
        let fallback = dir.join("fallback");

        std::env::set_var("KATABRIDGE_DATA_DIR", &env_dir);
        let resolved = resolve_data_dir(&fallback);
        assert_eq!(resolved, env_dir);
        assert!(resolved.is_dir(), "resolved env data dir should be created");

        std::env::remove_var("KATABRIDGE_DATA_DIR");
        let resolved_local = resolve_data_dir(&fallback);
        let expected_workspace_data = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("data");
        assert_eq!(resolved_local, expected_workspace_data);
        assert!(resolved_local.is_dir(), "resolved local data dir should exist");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_reload_core_db_rejects_invalid_and_swaps_valid() {
        let dir = test_tmp_dir("task1_reload");
        let bundled_core = dir.join("core.db");
        let override_core = dir.join("missing-override.db");
        let user_path = dir.join("user.db");
        let bad_core = dir.join("bad-core.db");
        let new_core = dir.join("new-core.db");

        create_valid_core_db(&bundled_core);
        fs::write(&bad_core, b"corrupt sqlite bytes").expect("write bad core");
        create_valid_core_db(&new_core);

        let handles = open_databases(&bundled_core, &override_core, &user_path)
            .expect("open_databases should succeed");

        let err = reload_core_db(&handles, &bad_core);
        assert!(err.is_err(), "reload_core_db must reject corrupt DB");
        assert_eq!(
            *handles.core_path.lock().expect("lock core_path"),
            bundled_core,
            "existing core_path must remain unchanged on failed reload"
        );

        reload_core_db(&handles, &new_core).expect("reload_core_db should accept valid DB");
        assert_eq!(
            *handles.core_path.lock().expect("lock core_path"),
            new_core,
            "core_path must swap to new_core"
        );

        {
            let core = handles.core.lock().expect("lock core");
            assert!(
                core.execute("CREATE TABLE nope (id INTEGER)", []).is_err(),
                "reloaded core db must be read-only"
            );
        }

        drop(handles);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_macos_app_bundle_excluded_from_local_candidates() {
        assert!(is_inside_macos_app_bundle(Path::new(
            "/Applications/KataBridge.app/Contents/MacOS"
        )));
        assert!(!is_inside_macos_app_bundle(Path::new(
            r"D:\Portable\KataBridge-portable"
        )));
    }
}
