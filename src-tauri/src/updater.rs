use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use flate2::read::GzDecoder;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::db::{reload_core_db, validate_core_db, DbHandles};

const MAX_DECOMPRESSED_CORE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpdateManifest {
    pub version: String,
    pub build_date: String,
    pub profile: String,
    pub sha256: String,
    pub download_url: String,
    pub entry_count: Option<usize>,
    pub notes: Option<String>,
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

/// Decompress gzipped core DB bytes into `<dest_override>.db.tmp` (capped at 512 MiB),
/// verify the SHA-256 hex digest and SQLite integrity + required tables, then atomically
/// rename into `dest_override`. On any failure `.tmp` is deleted and `dest_override` is untouched.
pub fn verify_and_stage_core_db(
    gz_bytes: &[u8],
    expected_sha256: &str,
    dest_override: &Path,
) -> Result<String, String> {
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

        fs::rename(&tmp_path, dest_override).map_err(|e| {
            format!(
                "failed to atomically swap '{}' to '{}': {e}",
                tmp_path.display(),
                dest_override.display()
            )
        })?;

        Ok(actual_hex)
    })();

    if stage_result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }

    stage_result
}

/// Fetch and parse an update manifest JSON from `manifest_url` with a 15-second timeout.
pub fn fetch_update_manifest(manifest_url: &str) -> Result<UpdateManifest, String> {
    let url = validate_update_url(manifest_url)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("failed to fetch update manifest: {e}"))?
        .error_for_status()
        .map_err(|e| format!("update manifest request returned error status: {e}"))?;

    resp.json::<UpdateManifest>()
        .map_err(|e| format!("failed to parse update manifest JSON: {e}"))
}

/// Download `.db.gz` from `manifest.download_url`, verify & stage `override_path`,
/// and atomically hot-reload `handles`.
pub fn download_and_apply_update(
    manifest: &UpdateManifest,
    override_path: &Path,
    handles: &DbHandles,
) -> Result<String, String> {
    let url = validate_update_url(&manifest.download_url)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("failed to download dataset update: {e}"))?
        .error_for_status()
        .map_err(|e| format!("dataset download returned error status: {e}"))?;

    let gz_bytes = resp
        .bytes()
        .map_err(|e| format!("failed to read dataset download body: {e}"))?;

    let verified_sha = verify_and_stage_core_db(&gz_bytes, &manifest.sha256, override_path)?;
    reload_core_db(handles, override_path)?;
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
}
