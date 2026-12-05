use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use tauri::Emitter;
use tauri::AppHandle;

/// Filter raw clipboard text to decide whether it is a clean lexical lookup candidate.
/// Rejects URLs, file paths, tokens, multi-line text, code syntax, pure numbers,
/// or strings exceeding 64 chars / 4 words.
pub fn filter_clipboard_candidate(raw: &str, strip_non_alnum: bool) -> Option<String> {
    if raw.contains('\n') || raw.contains('\r') {
        return None;
    }

    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 64 {
        return None;
    }

    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() > 4 {
        return None;
    }

    if trimmed
        .chars()
        .any(|c| matches!(c, '<' | '>' | '{' | '}' | '=' | ';'))
    {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("://")
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("www.")
        || words
            .iter()
            .any(|w| w.to_ascii_lowercase().starts_with("www."))
    {
        return None;
    }

    if trimmed.contains('@') && trimmed.contains('.') {
        return None;
    }

    let bytes = trimmed.as_bytes();
    let has_drive_prefix = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    if has_drive_prefix
        || trimmed.starts_with("\\\\")
        || lower.starts_with("/users/")
        || lower.starts_with("/home/")
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
        || ((trimmed.contains('\\') || trimmed.contains('/'))
            && trimmed
                .split(['\\', '/'])
                .filter(|seg| !seg.is_empty())
                .count()
                > 1)
    {
        return None;
    }

    if trimmed.starts_with("eyJ")
        || trimmed.starts_with("sk-")
        || trimmed.starts_with("ghp_")
        || lower.starts_with("bearer ")
    {
        return None;
    }

    for tok in &words {
        if tok.chars().count() > 28
            && tok.chars().any(|c| c.is_ascii_alphabetic())
            && (tok.chars().any(|c| c.is_ascii_digit())
                || tok.contains('_')
                || tok.contains('-'))
        {
            return None;
        }
    }

    let candidate = if strip_non_alnum {
        trimmed
            .trim_matches(|c: char| !c.is_alphanumeric())
            .trim()
    } else {
        trimmed
    };

    if candidate.is_empty() || !candidate.chars().any(|c| c.is_alphabetic()) {
        return None;
    }

    Some(candidate.to_string())
}

#[cfg(windows)]
fn read_clipboard_unicode_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;
    const MAX_WCHARS: usize = 1024;

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    struct GlobalLockGuard(HGLOBAL);
    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = GlobalUnlock(self.0);
            }
        }
    }

    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let _clip_guard = ClipboardGuard;

        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        let hglobal = HGLOBAL(handle.0);
        if hglobal.is_invalid() {
            return None;
        }

        let ptr = GlobalLock(hglobal) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let _lock_guard = GlobalLockGuard(hglobal);

        let mut units = Vec::with_capacity(128);
        for offset in 0..MAX_WCHARS {
            let code_unit = *ptr.add(offset);
            if code_unit == 0 {
                return String::from_utf16(&units).ok();
            }
            units.push(code_unit);
        }
        // Longer than MAX_WCHARS without NUL; skip oversized clipboard payload.
        None
    }
}

/// Spawn the background Windows clipboard sequence watcher.
/// Polls `GetClipboardSequenceNumber` every 350ms only while `enabled` is `true`,
/// and avoids `OpenClipboard` unless the sequence number changed after enabling.
#[cfg(windows)]
pub fn spawn_clipboard_watcher(
    app: AppHandle,
    enabled: Arc<AtomicBool>,
    strip_non_alnum: Arc<AtomicBool>,
) {
    use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;

    std::thread::Builder::new()
        .name("katabridge-clipboard-watcher".to_string())
        .spawn(move || {
            let mut last_seq: Option<u32> = None;
            loop {
                std::thread::sleep(Duration::from_millis(350));
                if !enabled.load(Ordering::Relaxed) {
                    last_seq = None;
                    continue;
                }

                let seq = unsafe { GetClipboardSequenceNumber() };
                match last_seq {
                    None => {
                        // Record baseline sequence on enable so stale clipboard text does not fire.
                        last_seq = Some(seq);
                    }
                    Some(prev) if prev == seq => {}
                    Some(_) => {
                        last_seq = Some(seq);
                        if let Some(raw) = read_clipboard_unicode_text() {
                            let strip = strip_non_alnum.load(Ordering::Relaxed);
                            if let Some(candidate) = filter_clipboard_candidate(&raw, strip) {
                                let _ = app.emit("clipboard-lookup", candidate);
                            }
                        }
                    }
                }
            }
        })
        .ok();
}

/// Non-Windows no-op clipboard watcher stub.
#[cfg(not(windows))]
pub fn spawn_clipboard_watcher(
    _app: AppHandle,
    _enabled: Arc<AtomicBool>,
    _strip_non_alnum: Arc<AtomicBool>,
) {
    let _ = (&_app, &_enabled, &_strip_non_alnum);
    let _ = Ordering::Relaxed;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clipboard_filter_accepts_words_and_short_phrases() {
        assert_eq!(
            filter_clipboard_candidate("  makan! ", true),
            Some("makan".to_string())
        );
        assert_eq!(
            filter_clipboard_candidate("free trade zone", true),
            Some("free trade zone".to_string())
        );
        assert_eq!(
            filter_clipboard_candidate("buku-buku", true),
            Some("buku-buku".to_string())
        );
        assert_eq!(
            filter_clipboard_candidate("a.m.", false),
            Some("a.m.".to_string())
        );
        assert_eq!(
            filter_clipboard_candidate("Jum'at", true),
            Some("Jum'at".to_string())
        );
    }

    #[test]
    fn test_clipboard_filter_rejects_urls_paths_tokens_and_paragraphs() {
        assert_eq!(
            filter_clipboard_candidate("https://example.com/a?x=1", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("www.example.org/docs", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("user@example.com", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("C:\\Program Files\\KataBridge", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("/Users/alice/notes", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.abc.def", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("sk-proj-abc123def456", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("ghp_1234567890abcdef", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("Bearer abcdef123456", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("line1\nline2", true),
            None
        );
        assert_eq!(
            filter_clipboard_candidate("line1\r\nline2", true),
            None
        );
        assert_eq!(filter_clipboard_candidate("123456", true), None);
        assert_eq!(filter_clipboard_candidate("   ", true), None);
        assert_eq!(filter_clipboard_candidate("x = y + 1;", true), None);
        assert_eq!(filter_clipboard_candidate("one two three four five", true), None);
        let para_80 = "This is a much longer sentence that definitely exceeds sixty four characters easily!";
        assert!(para_80.chars().count() >= 80);
        assert_eq!(filter_clipboard_candidate(para_80, true), None);
    }
}
