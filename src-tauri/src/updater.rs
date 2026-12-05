use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::db::{reload_core_db, validate_core_db, DbHandles};

const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
const MAX_COMPRESSED_CORE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_DECOMPRESSED_CORE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
struct ManifestCounts {
    entries_total: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawUpdateManifest {
    #[serde(alias = "schema_version")]
    version: String,
    build_date: String,
    profile: String,
    sha256: String,
    #[serde(default)]
    download_url: String,
    entry_count: Option<usize>,
    counts: Option<ManifestCounts>,
    notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(from = "RawUpdateManifest")]
pub struct UpdateManifest {
    pub version: String,
    pub build_date: String,
    pub profile: String,
    pub sha256: String,
    pub download_url: String,
    pub entry_count: Option<usize>,
    pub notes: Option<String>,
}

impl From<RawUpdateManifest> for UpdateManifest {
    fn from(raw: RawUpdateManifest) -> Self {
        Self {
            version: raw.version,
            build_date: raw.build_date,
            profile: raw.profile,
            sha256: raw.sha256,
            download_url: raw.download_url,
            entry_count: raw
                .entry_count
                .or_else(|| raw.counts.and_then(|c| c.entries_total)),
            notes: raw.notes,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub update_available: bool,
    pub current_build_date: Option<String>,
    pub latest: Option<UpdateManifest>,
    pub message: String,
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn validate_update_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("update URL cannot be empty".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("https://") {
        if rest.is_empty() || rest.starts_with('/') {
            return Err(format!("invalid https URL: '{trimmed}'"));
        }
        return Ok(trimmed.to_string());
    }
    for local_prefix in ["http://127.0.0.1", "http://localhost"] {
        if let Some(rest) = lower.strip_prefix(local_prefix) {
            if rest.is_empty() || rest.starts_with('/') || rest.starts_with(':') {
                return Ok(trimmed.to_string());
            }
        }
    }
    Err(format!(
        "update URL must use https:// (or local http://127.0.0.1 / http://localhost): '{trimmed}'"
    ))
}

fn stage_verified_core_db_tmp(
    gz_bytes: &[u8],
    expected_sha256: &str,
    dest_override: &Path,
) -> Result<(PathBuf, String), String> {
    let expected_norm = expected_sha256.trim().to_ascii_lowercase();
    if expected_norm.len() != 64 || !expected_norm.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected SHA-256 must be a 64-character hex digest".to_string());
    }

    if let Some(parent) = dest_override.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("failed to create directory '{}': {e}", parent.display())
            })?;
        }
    }

    let tmp_path = dest_override.with_extension("db.tmp");
    let _ = fs::remove_file(&tmp_path);

    let stage_result: Result<String, String> = (|| {
        let mut decoder = GzDecoder::new(gz_bytes).take(MAX_DECOMPRESSED_CORE_BYTES + 1);
        let mut hasher = Sha256::new();
        let mut total_written: u64 = 0;

        {
            let mut tmp_file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp_path)
                .map_err(|e| format!("failed to open staging file '{}': {e}", tmp_path.display()))?;

            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = decoder
                    .read(&mut buf)
                    .map_err(|e| format!("gzip decompression failed: {e}"))?;
                if n == 0 {
                    break;
                }
                total_written += n as u64;
                if total_written > MAX_DECOMPRESSED_CORE_BYTES {
                    return Err("decompressed core database exceeds 512 MiB safety cap".to_string());
                }
                hasher.update(&buf[..n]);
                tmp_file.write_all(&buf[..n]).map_err(|e| {
                    format!("failed to write staging file '{}': {e}", tmp_path.display())
                })?;
            }
            tmp_file.sync_all().map_err(|e| {
                format!("failed to sync staging file '{}': {e}", tmp_path.display())
            })?;
        }

        if total_written == 0 {
            return Err("decompressed core database is empty".to_string());
        }

        let actual_hex: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        if !constant_time_eq(actual_hex.as_bytes(), expected_norm.as_bytes()) {
            return Err(format!(
                "SHA-256 mismatch: expected {expected_norm}, got {actual_hex}"
            ));
        }

        {
            let conn = Connection::open_with_flags(&tmp_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|e| format!("failed to open staged SQLite DB: {e}"))?;
            validate_core_db(&conn)?;
        }

        Ok(actual_hex)
    })();

    match stage_result {
        Ok(actual_hex) => Ok((tmp_path, actual_hex)),
        Err(err) => {
            let _ = fs::remove_file(&tmp_path);
            Err(err)
        }
    }
}

/// Decompress gzipped core DB bytes into `<dest_override>.db.tmp` (capped at 512 MiB),
/// verify the SHA-256 hex digest and SQLite integrity + required tables, then atomically
/// rename into `dest_override`. On any failure `.tmp` is deleted and `dest_override` is untouched.
pub fn verify_and_stage_core_db(
    gz_bytes: &[u8],
    expected_sha256: &str,
    dest_override: &Path,
) -> Result<String, String> {
    let (tmp_path, actual_hex) =
        stage_verified_core_db_tmp(gz_bytes, expected_sha256, dest_override)?;

    if let Err(e) = fs::rename(&tmp_path, dest_override) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "failed to atomically swap '{}' to '{}': {e}",
            tmp_path.display(),
            dest_override.display()
        ));
    }

    Ok(actual_hex)
}

fn build_update_client(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.stop();
        }
        if let Err(msg) = validate_update_url(attempt.url().as_str()) {
            return attempt.error(std::io::Error::new(std::io::ErrorKind::InvalidInput, msg));
        }
        if attempt
            .previous()
            .iter()
            .any(|prev| prev.scheme().eq_ignore_ascii_case("https"))
            && !attempt.url().scheme().eq_ignore_ascii_case("https")
        {
            return attempt.error(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing HTTPS-to-HTTP redirect downgrade",
            ));
        }
        attempt.follow()
    });

    reqwest::blocking::Client::builder()
        .timeout(timeout)
        .redirect(policy)
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))
}

fn read_response_bytes_capped(
    resp: reqwest::blocking::Response,
    max_bytes: u64,
    label: &str,
) -> Result<Vec<u8>, String> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes {
            return Err(format!(
                "{label} exceeds maximum allowed size of {max_bytes} bytes (Content-Length: {len})"
            ));
        }
    }
    let mut limited = resp.take(max_bytes.saturating_add(1));
    let mut buf = Vec::new();
    limited
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read {label} body: {e}"))?;
    if (buf.len() as u64) > max_bytes {
        return Err(format!(
            "{label} exceeds maximum allowed size of {max_bytes} bytes"
        ));
    }
    Ok(buf)
}

/// Fetch and parse an update manifest JSON from `manifest_url` with a 15-second timeout,
/// redirect validation/hop cap, and 1 MiB response body cap.
pub fn fetch_update_manifest(manifest_url: &str) -> Result<UpdateManifest, String> {
    let url = validate_update_url(manifest_url)?;
    let client = build_update_client(Duration::from_secs(15))?;

    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("failed to fetch update manifest: {e}"))?
        .error_for_status()
        .map_err(|e| format!("update manifest request returned error status: {e}"))?;

    if resp.status().is_redirection() {
        return Err("update manifest exceeded maximum redirect hops".to_string());
    }

    let body = read_response_bytes_capped(resp, MAX_MANIFEST_BYTES as u64, "update manifest")?;
    serde_json::from_slice::<UpdateManifest>(&body)
        .map_err(|e| format!("failed to parse update manifest JSON: {e}"))
}

/// Download `.db.gz` from `manifest.download_url`, verify & stage `override_path`,
/// release any active Windows lock on `override_path` by temporarily swapping to
/// `bundled_core_path`, rename the staged file into place, and reload `handles`.
pub fn download_and_apply_update(
    manifest: &UpdateManifest,
    override_path: &Path,
    bundled_core_path: &Path,
    handles: &DbHandles,
) -> Result<String, String> {
    let url = validate_update_url(&manifest.download_url)?;
    let client = build_update_client(Duration::from_secs(120))?;

    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("failed to download dataset update: {e}"))?
        .error_for_status()
        .map_err(|e| format!("dataset download returned error status: {e}"))?;

    if resp.status().is_redirection() {
        return Err("dataset download exceeded maximum redirect hops".to_string());
    }

    let gz_bytes = read_response_bytes_capped(resp, MAX_COMPRESSED_CORE_BYTES, "dataset update")?;
    let (tmp_path, verified_sha) =
        stage_verified_core_db_tmp(&gz_bytes, &manifest.sha256, override_path)?;

    let swapped_to_bundled = {
        let current_path = handles
            .core_path
            .lock()
            .map_err(|_| "core_path mutex poisoned".to_string())?
            .clone();
        if (current_path == override_path || override_path.exists())
            && bundled_core_path != override_path
        {
            reload_core_db(handles, bundled_core_path).map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                format!("failed to release active override DB lock via bundled core: {e}")
            })?;
            true
        } else {
            false
        }
    };

    if let Err(e) = fs::rename(&tmp_path, override_path) {
        let _ = fs::remove_file(&tmp_path);
        if swapped_to_bundled {
            let _ = reload_core_db(handles, bundled_core_path);
        }
        return Err(format!(
            "failed to atomically swap '{}' to '{}': {e}",
            tmp_path.display(),
            override_path.display()
        ));
    }

    if let Err(e) = reload_core_db(handles, override_path) {
        let _ = reload_core_db(handles, bundled_core_path);
        return Err(format!(
            "updated core DB failed reload after swap (restored bundled core): {e}"
        ));
    }

    Ok(verified_sha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;

    use flate2::write::GzEncoder;
    use flate2::Compression;
    use rusqlite::Connection;
    use sha2::{Digest, Sha256};

    fn test_tmp_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("working")
            .join("test-tmp")
            .join("task6")
            .join(name);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).expect("create task6 test tmp dir");
        dir
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let digest = hasher.finalize();
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn gzip_bytes(raw: &[u8]) -> Vec<u8> {
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(raw).expect("write gzip");
        enc.finish().expect("finish gzip")
    }

    fn build_valid_core_db_bytes(dir: &Path) -> Vec<u8> {
        let db_path = dir.join("seed_core.db");
        let schema_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("pipeline")
            .join("schema.sql");
        let schema = fs::read_to_string(&schema_path).expect("read pipeline/schema.sql");
        let conn = Connection::open(&db_path).expect("create seed db");
        conn.execute_batch(&schema).expect("apply schema.sql");
        conn.execute(
            "INSERT INTO entries (headword, headword_norm, lang, source) VALUES ('makan', 'makan', 'id', 'test')",
            [],
        )
        .expect("insert seed entry");
        drop(conn);
        let bytes = fs::read(&db_path).expect("read seed db bytes");
        let _ = fs::remove_file(&db_path);
        bytes
    }

    #[test]
    fn test_updater_rejects_bad_sha256_without_touching_existing() {
        let dir = test_tmp_dir("bad_sha");
        let override_path = dir.join("core-override.db");
        let sentinel = b"SENTINEL_EXISTING_CORE_DB";
        fs::write(&override_path, sentinel).expect("write sentinel");

        let db_bytes = build_valid_core_db_bytes(&dir);
        let gz = gzip_bytes(&db_bytes);
        let wrong_sha = "0".repeat(64);

        let err = verify_and_stage_core_db(&gz, &wrong_sha, &override_path)
            .expect_err("bad SHA-256 must fail");
        assert!(
            err.contains("SHA-256"),
            "expected SHA-256 error message, got: {err}"
        );
        assert_eq!(
            fs::read(&override_path).expect("read sentinel"),
            sentinel,
            "existing core-override.db must remain untouched on SHA-256 mismatch"
        );
        assert!(
            !override_path.with_extension("db.tmp").exists(),
            ".tmp file must be cleaned up"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_updater_rejects_corrupt_sqlite_even_with_matching_sha256() {
        let dir = test_tmp_dir("corrupt_sqlite");
        let override_path = dir.join("core-override.db");
        let sentinel = b"SENTINEL_EXISTING_CORE_DB_2";
        fs::write(&override_path, sentinel).expect("write sentinel");

        let garbage = b"not a sqlite database at all - corrupt payload";
        let matching_sha = sha256_hex(garbage);
        let gz = gzip_bytes(garbage);

        let err = verify_and_stage_core_db(&gz, &matching_sha, &override_path)
            .expect_err("corrupt SQLite payload must fail validation");
        assert!(
            err.contains("integrity_check") || err.contains("SQLite"),
            "expected SQLite validation error, got: {err}"
        );
        assert_eq!(
            fs::read(&override_path).expect("read sentinel"),
            sentinel,
            "existing core-override.db must remain untouched on SQLite validation failure"
        );
        assert!(
            !override_path.with_extension("db.tmp").exists(),
            ".tmp file must be cleaned up"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_updater_accepts_valid_gz_db_and_swaps_atomically() {
        let dir = test_tmp_dir("valid_swap");
        let override_path = dir.join("core-override.db");
        fs::write(&override_path, b"OLD_OVERRIDE_SENTINEL").expect("write old sentinel");

        let db_bytes = build_valid_core_db_bytes(&dir);
        let expected_sha = sha256_hex(&db_bytes);
        let gz = gzip_bytes(&db_bytes);

        let verified = verify_and_stage_core_db(&gz, &expected_sha, &override_path)
            .expect("valid gzipped core DB must succeed");
        assert_eq!(verified, expected_sha);
        assert_eq!(fs::read(&override_path).expect("read swapped db"), db_bytes);
        assert!(
            !override_path.with_extension("db.tmp").exists(),
            ".tmp file must be cleaned up after rename"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_parse_release_manifest_json() {
        let update_manifest_json = r#"{
            "version": "1",
            "build_date": "2026-12-05T07:00:00Z",
            "profile": "full",
            "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "download_url": "https://github.com/example/KataBridge/releases/download/dataset-20261205-1/katabridge-core.db.gz",
            "entry_count": 127320,
            "notes": "KataBridge core dataset (full)"
        }"#;
        let parsed: UpdateManifest =
            serde_json::from_str(update_manifest_json).expect("parse update-manifest.json");
        assert_eq!(parsed.version, "1");
        assert_eq!(parsed.entry_count, Some(127320));
        assert_eq!(parsed.profile, "full");

        let raw_pipeline_manifest_json = r#"{
            "schema_version": "1",
            "build_date": "2026-12-05T06:46:55Z",
            "profile": "fast",
            "sha256": "9b4f52037298472d78ca86f1ede341133e134e9f43786d25cca8dfd39e995001",
            "counts": {
                "entries_total": 127320,
                "senses_total": 357071
            }
        }"#;
        let compat: UpdateManifest = serde_json::from_str(raw_pipeline_manifest_json)
            .expect("parse raw manifest.json with schema_version and counts.entries_total");
        assert_eq!(compat.version, "1");
        assert_eq!(compat.entry_count, Some(127320));
        assert_eq!(compat.download_url, "");
    }

    fn build_core_db_with_word(dir: &Path, name: &str, word: &str) -> Vec<u8> {
        let db_path = dir.join(name);
        let schema_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("pipeline")
            .join("schema.sql");
        let schema = fs::read_to_string(&schema_path).expect("read pipeline/schema.sql");
        let conn = Connection::open(&db_path).expect("create seed db");
        conn.execute_batch(&schema).expect("apply schema.sql");
        conn.execute(
            "INSERT INTO entries (headword, headword_norm, lang, source) VALUES (?1, ?1, 'id', 'test')",
            [word],
        )
        .expect("insert seed entry");
        drop(conn);
        let bytes = fs::read(&db_path).expect("read seed db bytes");
        let _ = fs::remove_file(&db_path);
        bytes
    }

    fn spawn_single_http_server(status_line: &str, headers: &[(&str, &str)], body: &[u8]) -> String {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test server");
        let addr = listener.local_addr().expect("local addr");
        let status = status_line.to_string();
        let hdrs: Vec<(String, String)> = headers
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        let payload = body.to_vec();

        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req_buf = [0u8; 2048];
                let _ = stream.read(&mut req_buf);
                let mut head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    payload.len()
                );
                for (k, v) in hdrs {
                    head.push_str(&format!("{k}: {v}\r\n"));
                }
                head.push_str("\r\n");
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&payload);
                let _ = stream.flush();
            }
        });

        format!("http://127.0.0.1:{}/asset", addr.port())
    }

    #[test]
    fn test_updater_replaces_active_override_on_windows_without_lock_error() {
        let dir = test_tmp_dir("windows_reupdate");
        let bundled_core_path = dir.join("bundled-core.db");
        let override_path = dir.join("core-override.db");
        let user_db_path = dir.join("user.db");

        let bundled_bytes = build_core_db_with_word(&dir, "seed_bundled.db", "bundledword");
        fs::write(&bundled_core_path, &bundled_bytes).expect("write bundled core");

        let initial_override_bytes = build_core_db_with_word(&dir, "seed_override_v1.db", "oldoverride");
        fs::write(&override_path, &initial_override_bytes).expect("write initial override");

        // Open handles with override_path actively locked by SQLite.
        let handles = crate::db::open_databases(&bundled_core_path, &override_path, &user_db_path)
            .expect("open_databases on existing override");
        assert_eq!(
            *handles.core_path.lock().expect("lock core_path"),
            override_path
        );

        let updated_bytes = build_core_db_with_word(&dir, "seed_override_v2.db", "newoverride");
        let updated_sha = sha256_hex(&updated_bytes);
        let updated_gz = gzip_bytes(&updated_bytes);
        let download_url = spawn_single_http_server(
            "200 OK",
            &[("Content-Type", "application/gzip")],
            &updated_gz,
        );

        let manifest = UpdateManifest {
            version: "1".to_string(),
            build_date: "2026-12-06T00:00:00Z".to_string(),
            profile: "fast".to_string(),
            sha256: updated_sha.clone(),
            download_url,
            entry_count: Some(1),
            notes: None,
        };

        let applied_sha =
            download_and_apply_update(&manifest, &override_path, &bundled_core_path, &handles)
                .expect("re-update over locked active override_path must succeed");
        assert_eq!(applied_sha, updated_sha);
        assert_eq!(
            *handles.core_path.lock().expect("lock core_path"),
            override_path
        );

        {
            let core = handles.core.lock().expect("lock updated core");
            let count: i64 = core
                .query_row(
                    "SELECT COUNT(*) FROM entries WHERE headword = 'newoverride'",
                    [],
                    |r| r.get(0),
                )
                .expect("query updated word");
            assert_eq!(count, 1, "reloaded override DB must contain new word");
        }

        drop(handles);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_updater_rejects_oversized_manifest_and_unsafe_redirects() {
        let oversized = vec![b'a'; MAX_MANIFEST_BYTES + 128];
        let oversized_url = spawn_single_http_server(
            "200 OK",
            &[("Content-Type", "application/json")],
            &oversized,
        );
        let size_err = fetch_update_manifest(&oversized_url)
            .expect_err("manifest exceeding 1 MiB must be rejected");
        assert!(
            size_err.contains("exceeds maximum allowed size"),
            "unexpected size error: {size_err}"
        );

        let unsafe_redirect_url = spawn_single_http_server(
            "302 Found",
            &[("Location", "http://example.com/evil-manifest.json")],
            b"",
        );
        let redir_err = fetch_update_manifest(&unsafe_redirect_url)
            .expect_err("redirect to non-https non-local URL must be rejected");
        assert!(
            redir_err.contains("https://") || redir_err.contains("error following redirect"),
            "unexpected redirect error: {redir_err}"
        );
    }
}
