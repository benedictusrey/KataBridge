use std::collections::HashMap;

const MAX_DECOMPRESS_BYTES: usize = 16 * 1024 * 1024;
const KAMUS2_MAGIC_EN_ID: u32 = 0x4126_61fc;
const KAMUS2_MAGIC_PR: u32 = 0x4126_5cee;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSense {
    pub pos: Option<String>,
    pub definition: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedEntry {
    pub headword: String,
    pub headword_norm: String,
    pub senses: Vec<ParsedSense>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportStats {
    pub raw_count: usize,
    pub kept_count: usize,
    pub dropped_self_ref: usize,
    pub dropped_empty: usize,
    pub merged_dups: usize,
}

/// Decompress a single UCL `NRV2E_8` compressed stream with a strict upper bound
/// capped at 16 MiB.
pub fn ucl_nrv2e_8_decompress(src: &[u8], max_out: usize) -> Result<Vec<u8>, String> {
    let cap = max_out.min(MAX_DECOMPRESS_BYTES);
    let mut dst = Vec::new();
    let mut ip: usize = 0;
    let mut bb: u8 = 0;
    let mut bc: u8 = 0;
    let mut last_m_off: u32 = 1;

    let getbit = |ip: &mut usize, bb: &mut u8, bc: &mut u8| -> Result<u8, String> {
        if *bc == 0 {
            if *ip >= src.len() {
                return Err("ucl nrv2e: unexpected end of input".to_string());
            }
            *bb = src[*ip];
            *ip += 1;
            *bc = 8;
        }
        *bc -= 1;
        let bit = (*bb >> 7) & 1;
        *bb <<= 1;
        Ok(bit)
    };

    loop {
        while getbit(&mut ip, &mut bb, &mut bc)? == 1 {
            if ip >= src.len() {
                return Err("ucl nrv2e: unexpected end of input in literal".to_string());
            }
            if dst.len() >= cap {
                return Err("ucl nrv2e: output exceeds max_out".to_string());
            }
            dst.push(src[ip]);
            ip += 1;
        }

        let mut m_off: u32 = 1;
        loop {
            m_off = m_off * 2 + getbit(&mut ip, &mut bb, &mut bc)? as u32;
            if m_off > 0x0100_0002 {
                return Err("ucl nrv2e: match offset overflow".to_string());
            }
            if getbit(&mut ip, &mut bb, &mut bc)? == 1 {
                break;
            }
            m_off = (m_off - 1) * 2 + getbit(&mut ip, &mut bb, &mut bc)? as u32;
            if m_off > 0x0100_0002 {
                return Err("ucl nrv2e: match offset overflow".to_string());
            }
        }

        let mut m_len: usize;
        if m_off == 2 {
            m_off = last_m_off;
            m_len = getbit(&mut ip, &mut bb, &mut bc)? as usize;
        } else {
            if ip >= src.len() {
                return Err("ucl nrv2e: unexpected end of input in offset".to_string());
            }
            m_off = (m_off - 3) * 256 + src[ip] as u32;
            ip += 1;
            if m_off == 0xFFFF_FFFF {
                break;
            }
            m_len = ((m_off ^ 1) & 1) as usize;
            m_off = (m_off >> 1) + 1;
            last_m_off = m_off;
        }

        if m_len != 0 {
            m_len = 1 + getbit(&mut ip, &mut bb, &mut bc)? as usize;
        } else if getbit(&mut ip, &mut bb, &mut bc)? != 0 {
            m_len = 3 + getbit(&mut ip, &mut bb, &mut bc)? as usize;
        } else {
            m_len = 1;
            loop {
                m_len = m_len * 2 + getbit(&mut ip, &mut bb, &mut bc)? as usize;
                if m_len > cap {
                    return Err("ucl nrv2e: match length exceeds max_out".to_string());
                }
                if getbit(&mut ip, &mut bb, &mut bc)? == 1 {
                    break;
                }
            }
            m_len += 3;
        }

        if m_off > 0x500 {
            m_len += 1;
        }
        m_len += 1;

        let off = m_off as usize;
        if off == 0 || off > dst.len() {
            return Err("ucl nrv2e: match offset out of bounds".to_string());
        }
        if dst.len().saturating_add(m_len) > cap {
            return Err("ucl nrv2e: output exceeds max_out".to_string());
        }
        for _ in 0..m_len {
            let b = dst[dst.len() - off];
            dst.push(b);
        }
    }

    Ok(dst)
}

fn read_le_u32(slice: &[u8], offset: usize) -> Result<u32, String> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| "kamus2: integer overflow reading u32".to_string())?;
    let bytes: [u8; 4] = slice
        .get(offset..end)
        .ok_or_else(|| "kamus2: unexpected EOF reading u32".to_string())?
        .try_into()
        .map_err(|_| "kamus2: failed to read 4 bytes".to_string())?;
    Ok(u32::from_le_bytes(bytes))
}

fn decode_section(section: &[u8]) -> Result<Vec<u8>, String> {
    if section.len() < 4 {
        return Err("kamus2: section shorter than 4 bytes".to_string());
    }
    let total_uncompressed_len = read_le_u32(section, 0)? as usize;
    if total_uncompressed_len > MAX_DECOMPRESS_BYTES {
        return Err(format!(
            "kamus2: section uncompressed length {} exceeds 16 MiB cap",
            total_uncompressed_len
        ));
    }

    let mut pos = 4usize;
    let mut out = Vec::with_capacity(total_uncompressed_len);
    if pos == section.len() && total_uncompressed_len > 0 {
        return Err("kamus2: section has no compressed chunks".to_string());
    }

    while pos < section.len() {
        let chunk_len = read_le_u32(section, pos)? as usize;
        pos += 4;
        if chunk_len == 0 {
            return Err("kamus2: zero-length compressed chunk".to_string());
        }
        let chunk_end = pos
            .checked_add(chunk_len)
            .ok_or_else(|| "kamus2: chunk length overflow".to_string())?;
        if chunk_end > section.len() {
            return Err("kamus2: compressed chunk extends past section end".to_string());
        }
        let remaining = total_uncompressed_len
            .checked_sub(out.len())
            .ok_or_else(|| "kamus2: decompressed output exceeded header length".to_string())?;
        let chunk_out = ucl_nrv2e_8_decompress(&section[pos..chunk_end], remaining)?;
        out.extend_from_slice(&chunk_out);
        pos = chunk_end;
    }

    if out.len() != total_uncompressed_len {
        return Err(format!(
            "kamus2: decompressed length mismatch: expected {}, got {}",
            total_uncompressed_len,
            out.len()
        ));
    }
    Ok(out)
}

/// Decode a byte slice using ISO-8859-1 byte-to-char mapping, repairing valid
/// multi-byte UTF-8 sequences where present.
fn decode_latin1_repaired_utf8(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            out.push(b as char);
            i += 1;
            continue;
        }
        let seq_len = if (0xC2..=0xDF).contains(&b) {
            2
        } else if (0xE0..=0xEF).contains(&b) {
            3
        } else if (0xF0..=0xF4).contains(&b) {
            4
        } else {
            0
        };
        if seq_len > 0 && i + seq_len <= bytes.len() {
            if let Ok(valid) = std::str::from_utf8(&bytes[i..i + seq_len]) {
                out.push_str(valid);
                i += seq_len;
                continue;
            }
        }
        out.push(b as char);
        i += 1;
    }
    out
}

fn split_crlf_lines(bytes: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'\r' && bytes[i + 1] == b'\n' {
            lines.push(decode_latin1_repaired_utf8(&bytes[start..i]));
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    lines.push(decode_latin1_repaired_utf8(&bytes[start..]));
    lines
}

/// Decode a Kamus2 `.dat` binary (`DataEn.dat`, `DataId.dat`, `DataPr.dat`)
/// into raw `(headword, definition)` line pairs.
pub fn decode_kamus2_dat(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
    if bytes.len() < 16 {
        return Err("kamus2: file shorter than 16-byte footer".to_string());
    }
    let footer_start = bytes.len() - 16;
    let part1_len = read_le_u32(bytes, footer_start)? as usize;
    let part2_len = read_le_u32(bytes, footer_start + 4)? as usize;
    let reserved = read_le_u32(bytes, footer_start + 8)?;
    let magic = read_le_u32(bytes, footer_start + 12)?;

    if reserved != 0 {
        return Err(format!("kamus2: non-zero reserved field {}", reserved));
    }
    if magic != KAMUS2_MAGIC_EN_ID && magic != KAMUS2_MAGIC_PR {
        return Err(format!("kamus2: invalid magic 0x{:08x}", magic));
    }
    if part1_len < 4 || part2_len < 4 {
        return Err("kamus2: section length smaller than 4-byte header".to_string());
    }
    let total_payload = part1_len
        .checked_add(part2_len)
        .and_then(|s| s.checked_add(16))
        .ok_or_else(|| "kamus2: section length overflow".to_string())?;
    if total_payload > bytes.len() {
        return Err("kamus2: section lengths exceed file size".to_string());
    }

    let part1_bytes = decode_section(&bytes[..part1_len])?;
    let part2_bytes = decode_section(&bytes[part1_len..part1_len + part2_len])?;

    let lines1 = split_crlf_lines(&part1_bytes);
    let lines2 = split_crlf_lines(&part2_bytes);
    if lines1.len() != lines2.len() {
        return Err(format!(
            "kamus2: line count mismatch between part1 ({}) and part2 ({})",
            lines1.len(),
            lines2.len()
        ));
    }

    Ok(lines1.into_iter().zip(lines2).collect())
}

fn repair_latin1_artifacts(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut latin1_run: Vec<u8> = Vec::new();

    let flush_run = |run: &mut Vec<u8>, out: &mut String| {
        if !run.is_empty() {
            let repaired = decode_latin1_repaired_utf8(run);
            for ch in repaired.chars() {
                if ch == '\u{00A0}' {
                    out.push(' ');
                } else {
                    out.push(ch);
                }
            }
            run.clear();
        }
    };

    for ch in s.chars() {
        let code = ch as u32;
        if code <= 0xFF {
            latin1_run.push(code as u8);
        } else {
            flush_run(&mut latin1_run, &mut out);
            out.push(ch);
        }
    }
    flush_run(&mut latin1_run, &mut out);
    out
}

/// Normalize a Kamus2 headword key: trim, collapse internal spaces, lowercase,
/// and strip basic Latin accents so `"à la"` becomes `"a la"`.
pub fn normalize_kamus2_key(s: &str) -> String {
    let repaired = repair_latin1_artifacts(s);
    let mut stripped = String::with_capacity(repaired.len());
    for ch in repaired.chars() {
        if ('\u{0300}'..='\u{036F}').contains(&ch) {
            continue;
        }
        match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => {
                stripped.push('a')
            }
            'ç' | 'Ç' => stripped.push('c'),
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => stripped.push('e'),
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => stripped.push('i'),
            'ñ' | 'Ñ' => stripped.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => {
                stripped.push('o')
            }
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => stripped.push('u'),
            'ý' | 'ÿ' | 'Ý' | 'Ÿ' => stripped.push('y'),
            'ð' | 'Ð' => stripped.push('d'),
            'þ' | 'Þ' => stripped.push_str("th"),
            'ß' => stripped.push_str("ss"),
            'æ' | 'Æ' => stripped.push_str("ae"),
            'œ' | 'Œ' => stripped.push_str("oe"),
            _ => {
                for lc in ch.to_lowercase() {
                    stripped.push(lc);
                }
            }
        }
    }
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Expand Kamus2 Indonesian part-of-speech abbreviations to full English labels.
pub fn expand_kamus2_pos(token: &str) -> Option<&'static str> {
    match token.trim().to_ascii_lowercase().as_str() {
        "kb." => Some("noun"),
        "kkt." => Some("transitive verb"),
        "kki." => Some("intransitive verb"),
        "kk." => Some("adverb"),
        "ks." => Some("adjective"),
        "kg." => Some("pronoun"),
        "kseru." => Some("interjection"),
        "kdt." => Some("conjunction"),
        "kp." => Some("preposition"),
        _ => None,
    }
}

fn match_pos_prefix(s: &str) -> Option<(&'static str, usize)> {
    const TOKENS: &[&str] = &[
        "kseru.", "kkt.", "kki.", "kdt.", "kb.", "kk.", "ks.", "kg.", "kp.",
    ];
    for &tok in TOKENS {
        if let Some(prefix) = s.get(..tok.len()) {
            if prefix.eq_ignore_ascii_case(tok) {
                let rest = &s[tok.len()..];
                if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                    let expanded = expand_kamus2_pos(tok)?;
                    let ws_len = rest.len() - rest.trim_start().len();
                    return Some((expanded, tok.len() + ws_len));
                }
            }
        }
    }
    None
}

fn match_sense_number_prefix(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut d_len = 0usize;
    while d_len < bytes.len() && d_len < 2 && bytes[d_len].is_ascii_digit() {
        d_len += 1;
    }
    if d_len == 0 {
        return None;
    }
    let num: u32 = s[..d_len].parse().ok()?;
    if num == 0 {
        return None;
    }
    let after_digits = &s[d_len..];
    if after_digits.starts_with('.') || after_digits.starts_with(')') {
        let after_punct = &after_digits[1..];
        if after_punct.starts_with(char::is_whitespace) {
            let ws_len = after_punct.len() - after_punct.trim_start().len();
            return Some(d_len + 1 + ws_len);
        }
        return None;
    }
    if num <= 25 && after_digits.starts_with(char::is_whitespace) {
        let trimmed = after_digits.trim_start();
        if let Some(next_ch) = trimmed.chars().next() {
            if next_ch.is_alphabetic() || next_ch == '(' {
                let ws_len = after_digits.len() - trimmed.len();
                return Some(d_len + ws_len);
            }
        }
    }
    None
}

fn flush_sense(
    buf: &mut String,
    pos: &Option<String>,
    senses: &mut Vec<ParsedSense>,
    strip_sep: bool,
) {
    let mut text = buf.trim();
    if strip_sep {
        text = text.trim_end_matches(['.', ';']).trim();
    }
    if !text.is_empty() {
        senses.push(ParsedSense {
            pos: pos.clone(),
            definition: text.to_string(),
        });
    }
    buf.clear();
}

fn split_definition_senses(def: &str) -> Vec<ParsedSense> {
    let mut senses = Vec::new();
    let mut current_pos: Option<String> = None;
    let mut buf = String::new();
    let mut i = 0usize;
    let mut at_word_start = true;
    let mut at_sense_boundary = true;

    while i < def.len() {
        let rest = &def[i..];
        if at_word_start {
            if let Some((expanded, consumed)) = match_pos_prefix(rest) {
                flush_sense(&mut buf, &current_pos, &mut senses, true);
                current_pos = Some(expanded.to_string());
                i += consumed;
                at_word_start = true;
                at_sense_boundary = true;
                continue;
            }
            if at_sense_boundary {
                if let Some(consumed) = match_sense_number_prefix(rest) {
                    flush_sense(&mut buf, &current_pos, &mut senses, true);
                    i += consumed;
                    at_word_start = true;
                    at_sense_boundary = true;
                    continue;
                }
            }
        }

        let ch = rest.chars().next().expect("i < def.len()");
        let ch_len = ch.len_utf8();
        buf.push(ch);
        i += ch_len;

        if ch.is_whitespace() {
            let trimmed_buf = buf.trim_end();
            at_sense_boundary = trimmed_buf.ends_with('.') || trimmed_buf.ends_with(';');
            at_word_start = true;
        } else {
            at_word_start = false;
            at_sense_boundary = false;
        }
    }

    flush_sense(&mut buf, &current_pos, &mut senses, false);
    senses
}

/// Repair Latin-1 artifacts, drop empty/self-referential pairs, merge
/// case-insensitive duplicate headwords, and split numbered/POS-tagged definitions.
pub fn sanitize_kamus2_pairs(
    pairs: Vec<(String, String)>,
    _lang: &str,
) -> (Vec<SanitizedEntry>, ImportStats) {
    let mut stats = ImportStats {
        raw_count: pairs.len(),
        ..Default::default()
    };
    let mut entries: Vec<SanitizedEntry> = Vec::new();
    let mut index_by_key: HashMap<String, usize> = HashMap::new();

    for (raw_headword, raw_def) in pairs {
        let headword = repair_latin1_artifacts(&raw_headword).trim().to_string();
        let def = repair_latin1_artifacts(&raw_def).trim().to_string();

        if headword.is_empty() || def.is_empty() {
            stats.dropped_empty += 1;
            continue;
        }
        if headword.eq_ignore_ascii_case(&def) {
            stats.dropped_self_ref += 1;
            continue;
        }

        let senses = split_definition_senses(&def);
        if senses.is_empty() {
            stats.dropped_empty += 1;
            continue;
        }

        let dedup_key = headword.to_lowercase();
        if let Some(&existing_idx) = index_by_key.get(&dedup_key) {
            stats.merged_dups += 1;
            let existing = &mut entries[existing_idx];
            for sense in senses {
                if !existing.senses.contains(&sense) {
                    existing.senses.push(sense);
                }
            }
        } else {
            let headword_norm = normalize_kamus2_key(&headword);
            let idx = entries.len();
            index_by_key.insert(dedup_key, idx);
            entries.push(SanitizedEntry {
                headword,
                headword_norm,
                senses,
            });
        }
    }

    stats.kept_count = entries.len();
    (entries, stats)
}

/// Parse Kamus2 user-custom dictionary lines (`word=translation`), skipping
/// blank lines and `#` or `;` comments and trimming both sides.
pub fn parse_kamus2_user_file(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((left, right)) = line.split_once('=') {
            let word = left.trim();
            let translation = right.trim();
            if !word.is_empty() && !translation.is_empty() {
                out.push((word.to_string(), translation.to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nrv2eBitWriter {
        buf: Vec<u8>,
        bb_pos: usize,
        bc: u8,
    }

    impl Nrv2eBitWriter {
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

        fn put_byte(&mut self, byte: u8) {
            self.buf.push(byte);
        }

        fn put_literal(&mut self, byte: u8) {
            self.put_bit(1);
            self.put_byte(byte);
        }

        fn put_eof(&mut self) {
            self.put_bit(0);
            self.put_bit(0);
            self.put_bit(0);
            self.put_bit(0);
            for _ in 0..10 {
                self.put_bit(1);
                self.put_bit(0);
                self.put_bit(0);
            }
            self.put_bit(1);
            self.put_bit(0);
            self.put_bit(1);
            self.put_bit(0);
            self.put_bit(1);
            self.put_byte(0xFF);
        }

        fn finish(self) -> Vec<u8> {
            self.buf
        }
    }

    #[test]
    fn test_nrv2e_decompress_valid_stream() {
        // Stream 1: exact byte output "a\r\na la" with EOF marker 0xFFFFFFFF
        let mut w1 = Nrv2eBitWriter::new();
        for &b in b"a\r\na la" {
            w1.put_literal(b);
        }
        w1.put_eof();
        let stream1 = w1.finish();
        let out1 = ucl_nrv2e_8_decompress(&stream1, 1024).expect("valid stream 1");
        assert_eq!(out1, b"a\r\na la");

        // Stream 2: literals "a la\r\n" + back-reference match (off=6, len=4) + EOF marker 0xFFFFFFFF
        let mut w2 = Nrv2eBitWriter::new();
        for &b in b"a la\r\n" {
            w2.put_literal(b);
        }
        w2.put_bit(0);
        w2.put_bit(1);
        w2.put_bit(1);
        w2.put_byte(0x0B);
        w2.put_bit(1);
        w2.put_bit(0);
        w2.put_eof();
        let stream2 = w2.finish();
        let out2 = ucl_nrv2e_8_decompress(&stream2, 1024).expect("valid stream 2");
        assert_eq!(out2, b"a la\r\na la");

        // Rejects truncated stream (missing EOF) and max_out cap exceeded
        assert!(ucl_nrv2e_8_decompress(&[0x80, b'a'], 1024).is_err());
        assert!(ucl_nrv2e_8_decompress(&stream1, 4).is_err());
    }

    #[test]
    fn test_decode_rejects_truncated_footer_and_bomb_header() {
        // < 16 byte buffer
        assert!(decode_kamus2_dat(&[0u8; 10]).is_err());

        // Oversized part1_len + part2_len
        let mut oversized = vec![0u8; 32];
        oversized[16..20].copy_from_slice(&100u32.to_le_bytes());
        oversized[20..24].copy_from_slice(&100u32.to_le_bytes());
        oversized[24..28].copy_from_slice(&0u32.to_le_bytes());
        oversized[28..32].copy_from_slice(&0x4126_61fcu32.to_le_bytes());
        assert!(decode_kamus2_dat(&oversized).is_err());

        // total_uncompressed_len > 16 MiB bomb header
        let mut bomb = Vec::new();
        bomb.extend_from_slice(&(17u32 * 1024 * 1024).to_le_bytes());
        bomb.extend_from_slice(&0u32.to_le_bytes());
        bomb.extend_from_slice(&0u32.to_le_bytes());
        bomb.extend_from_slice(&0u32.to_le_bytes());
        bomb.extend_from_slice(&8u32.to_le_bytes());
        bomb.extend_from_slice(&8u32.to_le_bytes());
        bomb.extend_from_slice(&0u32.to_le_bytes());
        bomb.extend_from_slice(&0x4126_61fcu32.to_le_bytes());
        assert!(decode_kamus2_dat(&bomb).is_err());
    }

    #[test]
    fn test_sanitizer_filters_self_ref_repairs_latin1_and_expands_pos() {
        let pairs = vec![
            ("abdication".to_string(), "abdication".to_string()),
            ("a la".to_string(), "cafÃ© mode".to_string()),
            ("A La".to_string(), "ks. tambahan".to_string()),
            (
                "a".to_string(),
                "kb. huruf pertama. 2 angka baik. ks. ulung".to_string(),
            ),
            ("   ".to_string(), "kosong".to_string()),
        ];

        let (entries, stats) = sanitize_kamus2_pairs(pairs, "en");
        assert_eq!(stats.raw_count, 5);
        assert_eq!(stats.dropped_self_ref, 1);
        assert_eq!(stats.dropped_empty, 1);
        assert_eq!(stats.merged_dups, 1);
        assert_eq!(stats.kept_count, 2);

        let ala = entries
            .iter()
            .find(|e| e.headword_norm == "a la")
            .expect("merged a la entry");
        assert_eq!(ala.senses[0].definition, "café mode");
        assert_eq!(ala.senses[1].pos.as_deref(), Some("adjective"));
        assert_eq!(ala.senses[1].definition, "tambahan");

        let a_entry = entries
            .iter()
            .find(|e| e.headword_norm == "a")
            .expect("entry a");
        let pos_labels: Vec<&str> = a_entry
            .senses
            .iter()
            .filter_map(|s| s.pos.as_deref())
            .collect();
        assert!(
            pos_labels.contains(&"noun"),
            "expected noun in {:?}",
            a_entry.senses
        );
        assert!(
            pos_labels.contains(&"adjective"),
            "expected adjective in {:?}",
            a_entry.senses
        );

        assert_eq!(normalize_kamus2_key("  À   lá  "), "a la");
        assert_eq!(expand_kamus2_pos("kb."), Some("noun"));
        assert_eq!(expand_kamus2_pos("kkt."), Some("transitive verb"));
        assert_eq!(expand_kamus2_pos("kki."), Some("intransitive verb"));
        assert_eq!(expand_kamus2_pos("kk."), Some("adverb"));
        assert_eq!(expand_kamus2_pos("ks."), Some("adjective"));
        assert_eq!(expand_kamus2_pos("kg."), Some("pronoun"));
        assert_eq!(expand_kamus2_pos("kseru."), Some("interjection"));
        assert_eq!(expand_kamus2_pos("kdt."), Some("conjunction"));
        assert_eq!(expand_kamus2_pos("kp."), Some("preposition"));
        assert_eq!(expand_kamus2_pos("unknown."), None);
    }

    #[test]
    fn test_parse_kamus2_user_file() {
        let input = "unicode=kode\r\n# comment\r\n\r\ndelphi = delphi language";
        let parsed = parse_kamus2_user_file(input);
        assert_eq!(
            parsed,
            vec![
                ("unicode".to_string(), "kode".to_string()),
                ("delphi".to_string(), "delphi language".to_string()),
            ]
        );
    }
}
