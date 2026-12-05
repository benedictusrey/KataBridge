fn fold_diacritic_char(ch: char, out: &mut String) {
    // Strip Unicode combining diacritical marks (Mn category ranges matching NFD stripping).
    if ('\u{0300}'..='\u{036F}').contains(&ch)
        || ('\u{1AB0}'..='\u{1AFF}').contains(&ch)
        || ('\u{1DC0}'..='\u{1DFF}').contains(&ch)
        || ('\u{20D0}'..='\u{20FF}').contains(&ch)
        || ('\u{FE20}'..='\u{FE2F}').contains(&ch)
    {
        return;
    }

    match ch {
        'À'..='Å' | 'à'..='å' | 'Ā' | 'ā' | 'Ă' | 'ă' | 'Ą' | 'ą' => out.push('a'),
        'Ç' | 'ç' | 'Ć' | 'ć' | 'Ĉ' | 'ĉ' | 'Ċ' | 'ċ' | 'Č' | 'č' => out.push('c'),
        'Ď' | 'ď' | 'Ð' | 'ð' => out.push('d'),
        'È'..='Ë' | 'è'..='ë' | 'Ē' | 'ē' | 'Ĕ' | 'ĕ' | 'Ė' | 'ė' | 'Ę' | 'ę' | 'Ě' | 'ě' => {
            out.push('e')
        }
        'Ĝ' | 'ĝ' | 'Ğ' | 'ğ' | 'Ġ' | 'ġ' | 'Ģ' | 'ģ' => out.push('g'),
        'Ĥ' | 'ĥ' => out.push('h'),
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ' | 'ĩ' | 'Ī' | 'ī' | 'Ĭ' | 'ĭ' | 'Į' | 'į' | 'İ' => {
            out.push('i')
        }
        'Ĵ' | 'ĵ' => out.push('j'),
        'Ķ' | 'ķ' => out.push('k'),
        'Ĺ' | 'ĺ' | 'Ļ' | 'ļ' | 'Ľ' | 'ľ' => out.push('l'),
        'Ñ' | 'ñ' | 'Ń' | 'ń' | 'Ņ' | 'ņ' | 'Ň' | 'ň' => out.push('n'),
        'Ò'..='Ö' | 'ò'..='ö' | 'Ø' | 'ø' | 'Ō' | 'ō' | 'Ŏ' | 'ŏ' | 'Ő' | 'ő' => {
            out.push('o')
        }
        'Ŕ' | 'ŕ' | 'Ŗ' | 'ŗ' | 'Ř' | 'ř' => out.push('r'),
        'Ś' | 'ś' | 'Ŝ' | 'ŝ' | 'Ş' | 'ş' | 'Š' | 'š' => out.push('s'),
        'Ţ' | 'ţ' | 'Ť' | 'ť' => out.push('t'),
        'Ù'..='Ü'
        | 'ù'..='ü'
        | 'Ũ'
        | 'ũ'
        | 'Ū'
        | 'ū'
        | 'Ŭ'
        | 'ŭ'
        | 'Ů'
        | 'ů'
        | 'Ű'
        | 'ű'
        | 'Ų'
        | 'ų' => out.push('u'),
        'Ŵ' | 'ŵ' => out.push('w'),
        'Ý' | 'ý' | 'ÿ' | 'Ÿ' | 'Ŷ' | 'ŷ' => out.push('y'),
        'Ź' | 'ź' | 'Ż' | 'ż' | 'Ž' | 'ž' => out.push('z'),
        'Þ' | 'þ' => out.push_str("th"),
        'ß' | 'ẞ' => out.push_str("ss"),
        'Æ' | 'æ' => out.push_str("ae"),
        'Œ' | 'œ' => out.push_str("oe"),
        _ => {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
}

/// Normalize a query string: fold diacritics, lowercase, collapse internal whitespace runs
/// to single spaces, trim, and optionally strip leading/trailing non-alphanumeric characters
/// while preserving internal hyphens/apostrophes/spaces.
pub fn normalize_query(raw: &str, strip_edge_punct: bool) -> String {
    let mut folded = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_whitespace() {
            folded.push(' ');
        } else {
            fold_diacritic_char(ch, &mut folded);
        }
    }

    let collapsed = folded.split_whitespace().collect::<Vec<_>>().join(" ");
    if !strip_edge_punct {
        return collapsed;
    }

    let trimmed = collapsed.trim_matches(|c: char| !c.is_alphanumeric());
    trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn push_unique_candidate(out: &mut Vec<String>, cand: String, original: &str) {
    if cand.is_empty() || cand == original || cand.chars().count() < 2 {
        return;
    }
    if !out.iter().any(|existing| existing == &cand) {
        out.push(cand);
    }
}

fn is_ascii_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

fn strip_id_enclitics(word: &str) -> Vec<String> {
    const PARTICLES: &[&str] = &["lah", "kah", "tah", "pun"];
    const POSSESSIVES: &[&str] = &["ku", "mu", "nya"];

    let mut out = vec![word.to_string()];

    let mut without_particle = None;
    for p in PARTICLES {
        if let Some(stem) = word.strip_suffix(p) {
            if stem.chars().count() >= 2 {
                let s = stem.to_string();
                without_particle = Some(s.clone());
                if !out.contains(&s) {
                    out.push(s);
                }
                break;
            }
        }
    }

    for source in [Some(word.to_string()), without_particle].into_iter().flatten() {
        for poss in POSSESSIVES {
            if let Some(stem) = source.strip_suffix(poss) {
                if stem.chars().count() >= 2 {
                    let s = stem.to_string();
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
        }
    }

    out
}

fn strip_id_derivational_suffixes(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    for suffix in ["kan", "i", "an"] {
        if let Some(stem) = word.strip_suffix(suffix) {
            if stem.chars().count() >= 2 {
                out.push(stem.to_string());
            }
        }
    }
    out
}

fn strip_id_prefixes_once(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: String| {
        if s.chars().count() >= 2 && !out.contains(&s) {
            out.push(s);
        }
    };

    // Nasalized prefixes: meng- / peng-
    for pref in ["meng", "peng"] {
        if let Some(rem) = word.strip_prefix(pref) {
            if let Some(&first) = rem.as_bytes().first() {
                if is_ascii_vowel(first) {
                    push(rem.to_string());
                    push(format!("k{rem}"));
                } else {
                    push(rem.to_string());
                }
            }
        }
    }

    // meny- / peny- -> s + rem
    for pref in ["meny", "peny"] {
        if let Some(rem) = word.strip_prefix(pref) {
            if rem.as_bytes().first().is_some_and(|&b| is_ascii_vowel(b)) {
                push(format!("s{rem}"));
            }
        }
    }

    // men- / pen-
    for pref in ["men", "pen"] {
        if let Some(rem) = word.strip_prefix(pref) {
            if let Some(&first) = rem.as_bytes().first() {
                if is_ascii_vowel(first) {
                    push(format!("t{rem}"));
                } else if matches!(first, b'c' | b'd' | b'j' | b'z' | b's') {
                    push(rem.to_string());
                }
            }
        }
    }

    // mem- / pem- before b/f/p/v drop prefix (no restoration needed)
    for pref in ["mem", "pem"] {
        if let Some(rem) = word.strip_prefix(pref) {
            if let Some(&first) = rem.as_bytes().first() {
                if matches!(first, b'b' | b'f' | b'p' | b'v') {
                    push(rem.to_string());
                }
            }
        }
    }

    // me- / pe- (handles nasal-initial roots like me + makan -> memakan, me + nyanyi -> menyanyi)
    for pref in ["me", "pe"] {
        if let Some(rem) = word.strip_prefix(pref) {
            push(rem.to_string());
        }
    }

    // mem- / pem- before vowel restore p (e.g. memukul -> pukul, memakai -> pakai)
    for pref in ["mem", "pem"] {
        if let Some(rem) = word.strip_prefix(pref) {
            if let Some(&first) = rem.as_bytes().first() {
                if is_ascii_vowel(first) {
                    push(format!("p{rem}"));
                }
            }
        }
    }

    // Fallback for men-/pen-/mem-/pem- before vowel without restoration
    for pref in ["men", "pen", "mem", "pem"] {
        if let Some(rem) = word.strip_prefix(pref) {
            if rem.as_bytes().first().is_some_and(|&b| is_ascii_vowel(b)) {
                push(rem.to_string());
            }
        }
    }

    // ber- / bel- / be-
    if let Some(rem) = word.strip_prefix("ber") {
        push(rem.to_string());
    }
    if let Some(rem) = word.strip_prefix("bel") {
        push(rem.to_string());
    }
    if let Some(rem) = word.strip_prefix("be") {
        push(rem.to_string());
    }

    // per- / pel-
    if let Some(rem) = word.strip_prefix("per") {
        push(rem.to_string());
    }
    if let Some(rem) = word.strip_prefix("pel") {
        push(rem.to_string());
    }

    // ter- / te-
    if let Some(rem) = word.strip_prefix("ter") {
        push(rem.to_string());
    }
    if let Some(rem) = word.strip_prefix("te") {
        push(rem.to_string());
    }

    // di- / ke- / se-
    for pref in ["di", "ke", "se"] {
        if let Some(rem) = word.strip_prefix(pref) {
            push(rem.to_string());
        }
    }

    out
}

fn generate_id_single_word_stems(word: &str, original: &str, out: &mut Vec<String>) {
    let enclitic_forms = strip_id_enclitics(word);

    // 1. Direct enclitic-stripped forms (excluding original)
    for form in &enclitic_forms {
        if form != original {
            push_unique_candidate(out, form.clone(), original);
        }
    }

    // 2. Prefix -> Suffix & Suffix -> Prefix for each enclitic form
    for form in &enclitic_forms {
        // First-pass prefixes + suffixes on those
        let p1_list = strip_id_prefixes_once(form);
        for p1 in &p1_list {
            push_unique_candidate(out, p1.clone(), original);
            for suf in strip_id_derivational_suffixes(p1) {
                push_unique_candidate(out, suf, original);
            }
        }

        // Stacked prefixes (e.g. diperbaiki -> perbaiki -> baiki -> baik, memperbesar -> besar)
        for p1 in &p1_list {
            let p2_list = strip_id_prefixes_once(p1);
            for p2 in &p2_list {
                push_unique_candidate(out, p2.clone(), original);
                for suf in strip_id_derivational_suffixes(p2) {
                    push_unique_candidate(out, suf, original);
                }
            }
        }

        // Derivational suffix directly on form, then prefix strip
        for suf in strip_id_derivational_suffixes(form) {
            push_unique_candidate(out, suf.clone(), original);
            for p1 in strip_id_prefixes_once(&suf) {
                push_unique_candidate(out, p1.clone(), original);
                for p2 in strip_id_prefixes_once(&p1) {
                    push_unique_candidate(out, p2, original);
                }
            }
        }
    }
}

/// Generate ordered, deduplicated Indonesian morphological stem candidates (Sastrawi-inspired).
pub fn indonesian_stem_candidates(word: &str) -> Vec<String> {
    let norm = normalize_query(word, true);
    if norm.is_empty() || norm.contains(' ') {
        return Vec::new();
    }

    let mut out = Vec::new();

    // Reduplication handling: e.g. buku-buku -> buku, berjalan-jalan -> jalan
    if let Some((left, right)) = norm.split_once('-') {
        let right_enclitics = strip_id_enclitics(right);
        for r in &right_enclitics {
            if left == r {
                push_unique_candidate(&mut out, left.to_string(), &norm);
                generate_id_single_word_stems(left, &norm, &mut out);
            } else if left.ends_with(r.as_str()) && r.chars().count() >= 2 {
                push_unique_candidate(&mut out, r.clone(), &norm);
                generate_id_single_word_stems(r, &norm, &mut out);
            } else if r.starts_with(left) && left.chars().count() >= 2 {
                push_unique_candidate(&mut out, left.to_string(), &norm);
                generate_id_single_word_stems(left, &norm, &mut out);
            }
        }

        let mut left_stems = vec![left.to_string()];
        generate_id_single_word_stems(left, "", &mut left_stems);
        let mut right_stems = vec![right.to_string()];
        generate_id_single_word_stems(right, "", &mut right_stems);

        for ls in &left_stems {
            if right_stems.contains(ls) {
                push_unique_candidate(&mut out, ls.clone(), &norm);
            }
        }
        for rs in right_stems {
            push_unique_candidate(&mut out, rs, &norm);
        }
        for ls in left_stems {
            push_unique_candidate(&mut out, ls, &norm);
        }
        return out;
    }

    generate_id_single_word_stems(&norm, &norm, &mut out);
    out
}

fn is_doubled_ascii_consonant(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let last = bytes[bytes.len() - 1];
    let prev = bytes[bytes.len() - 2];
    last == prev && last.is_ascii_alphabetic() && !is_ascii_vowel(last)
}

/// Generate ordered, deduplicated English lemma candidates.
pub fn english_lemma_candidates(word: &str) -> Vec<String> {
    let norm = normalize_query(word, true);
    if norm.is_empty() || norm.contains(' ') {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut push = |cand: String| push_unique_candidate(&mut out, cand, &norm);

    if let Some(stem) = norm.strip_suffix("ies") {
        push(format!("{stem}y"));
    }

    if let Some(stem) = norm.strip_suffix("ves") {
        push(format!("{stem}fe"));
        push(format!("{stem}f"));
    }

    if let Some(es_stem) = norm.strip_suffix("es") {
        let sibilant = es_stem.ends_with('s')
            || es_stem.ends_with('x')
            || es_stem.ends_with('z')
            || es_stem.ends_with("ch")
            || es_stem.ends_with("sh");
        if sibilant {
            push(es_stem.to_string());
            if let Some(s_stem) = norm.strip_suffix('s') {
                push(s_stem.to_string());
            }
        } else {
            if let Some(s_stem) = norm.strip_suffix('s') {
                push(s_stem.to_string());
            }
            push(es_stem.to_string());
        }
    } else if let Some(s_stem) = norm.strip_suffix('s') {
        push(s_stem.to_string());
    }

    if let Some(stem) = norm.strip_suffix("ied") {
        push(format!("{stem}y"));
    }
    if let Some(stem) = norm.strip_suffix("ed") {
        push(stem.to_string());
        push(format!("{stem}e"));
        if is_doubled_ascii_consonant(stem) {
            push(stem[..stem.len() - 1].to_string());
        }
    }

    if let Some(stem) = norm.strip_suffix("ying") {
        push(format!("{stem}ie"));
    }
    if let Some(stem) = norm.strip_suffix("ing") {
        push(stem.to_string());
        push(format!("{stem}e"));
        if is_doubled_ascii_consonant(stem) {
            push(stem[..stem.len() - 1].to_string());
        }
    }

    if let Some(stem) = norm.strip_suffix("ier") {
        push(format!("{stem}y"));
    }
    if let Some(stem) = norm.strip_suffix("er") {
        push(stem.to_string());
        push(format!("{stem}e"));
        if is_doubled_ascii_consonant(stem) {
            push(stem[..stem.len() - 1].to_string());
        }
    }

    if let Some(stem) = norm.strip_suffix("iest") {
        push(format!("{stem}y"));
    }
    if let Some(stem) = norm.strip_suffix("est") {
        push(stem.to_string());
        push(format!("{stem}e"));
        if is_doubled_ascii_consonant(stem) {
            push(stem[..stem.len() - 1].to_string());
        }
    }

    if let Some(stem) = norm.strip_suffix("ily") {
        push(format!("{stem}y"));
    }
    if let Some(stem) = norm.strip_suffix("ly") {
        push(stem.to_string());
        push(format!("{stem}le"));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_folds_diacritics_and_strips_edge_punct() {
        assert_eq!(normalize_query("  À la, ", true), "a la");
        assert_eq!(normalize_query("buku-buku!", true), "buku-buku");
        assert_eq!(normalize_query("  Jum'at? ", true), "jum'at");
        assert_eq!(normalize_query("  Café   crème  ", false), "cafe creme");
        assert_eq!(normalize_query("  c++  ", false), "c++");
    }

    #[test]
    fn test_normalize_folds_ligatures() {
        assert_eq!(normalize_query("encyclopædia", true), "encyclopaedia");
        assert_eq!(normalize_query("Æther", true), "aether");
        assert_eq!(normalize_query("cœur Œuvre", false), "coeur oeuvre");
        assert_eq!(normalize_query("Straße", true), "strasse");
        assert_eq!(normalize_query("København", true), "kobenhavn");
        assert_eq!(normalize_query("þorn Ð", false), "thorn d");
    }

    #[test]
    fn test_indonesian_stemmer_candidates() {
        let memakannya = indonesian_stem_candidates("memakannya");
        assert!(
            memakannya.iter().any(|c| c == "makan"),
            "expected 'makan' in {memakannya:?}"
        );

        let penulisan = indonesian_stem_candidates("penulisan");
        assert!(
            penulisan.iter().any(|c| c == "tulis"),
            "expected 'tulis' in {penulisan:?}"
        );

        let diperbaiki = indonesian_stem_candidates("diperbaiki");
        assert!(
            diperbaiki.iter().any(|c| c == "baik"),
            "expected 'baik' in {diperbaiki:?}"
        );

        let buku_buku = indonesian_stem_candidates("buku-buku");
        assert!(
            buku_buku.iter().any(|c| c == "buku"),
            "expected 'buku' in {buku_buku:?}"
        );

        let berjalan_jalan = indonesian_stem_candidates("berjalan-jalan");
        assert!(
            berjalan_jalan.iter().any(|c| c == "jalan"),
            "expected 'jalan' in {berjalan_jalan:?}"
        );

        let mengirim = indonesian_stem_candidates("mengirim");
        assert!(
            mengirim.iter().any(|c| c == "kirim"),
            "expected 'kirim' in {mengirim:?}"
        );

        let menyapu = indonesian_stem_candidates("menyapu");
        assert!(
            menyapu.iter().any(|c| c == "sapu"),
            "expected 'sapu' in {menyapu:?}"
        );

        let belajar = indonesian_stem_candidates("belajar");
        assert!(
            belajar.iter().any(|c| c == "ajar"),
            "expected 'ajar' in {belajar:?}"
        );
    }

    #[test]
    fn test_english_lemma_candidates() {
        let running = english_lemma_candidates("running");
        assert!(
            running.iter().any(|c| c == "run"),
            "expected 'run' in {running:?}"
        );

        let cities = english_lemma_candidates("cities");
        assert!(
            cities.iter().any(|c| c == "city"),
            "expected 'city' in {cities:?}"
        );

        let studied = english_lemma_candidates("studied");
        assert!(
            studied.iter().any(|c| c == "study"),
            "expected 'study' in {studied:?}"
        );

        let knives = english_lemma_candidates("knives");
        assert!(
            knives.iter().any(|c| c == "knife"),
            "expected 'knife' in {knives:?}"
        );

        let leaves = english_lemma_candidates("leaves");
        assert!(
            leaves.iter().any(|c| c == "leaf"),
            "expected 'leaf' in {leaves:?}"
        );

        let boxes = english_lemma_candidates("boxes");
        assert!(
            boxes.iter().any(|c| c == "box"),
            "expected 'box' in {boxes:?}"
        );

        let making = english_lemma_candidates("making");
        assert!(
            making.iter().any(|c| c == "make"),
            "expected 'make' in {making:?}"
        );

        let bigger = english_lemma_candidates("bigger");
        assert!(
            bigger.iter().any(|c| c == "big"),
            "expected 'big' in {bigger:?}"
        );
    }
}
