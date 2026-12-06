#!/usr/bin/env python3
"""Reproducible stdlib-only ETL pipeline for KataBridge core SQLite database."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import gzip
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import sys
import time
from typing import Iterable, Iterator
import unicodedata
import urllib.error
import urllib.request

PIPELINE_DIR = Path(__file__).resolve().parent
WORKSPACE_ROOT = PIPELINE_DIR.parent
DEFAULT_SOURCES_PATH = PIPELINE_DIR / "sources.json"
DEFAULT_SCHEMA_PATH = PIPELINE_DIR / "schema.sql"
USER_AGENT = "KataBridge-ETL/1.0"
CHUNK_SIZE = 64 * 1024

WN_POS_MAP = {
    "n": "noun",
    "v": "verb",
    "a": "adjective",
    "s": "adjective",
    "r": "adverb",
}

MODERN_TAGS_TOPICS = {
    "neologism",
    "internet",
    "slang",
    "computing",
    "software",
    "social-media",
    "technology",
    "informal",
    "colloquial",
    "memes",
    "video-games",
    "cryptocurrency",
    "ai",
}

_WN_QUOTE_RE = re.compile(r'"([^"]+)"')
_WN_ADJ_MARKER_RE = re.compile(r"\((?:a|p|ip)\)$")
_CONTENT_RANGE_TOTAL_RE = re.compile(r"bytes\s+(?:\*|\d+-\d+)/(\d+)", re.IGNORECASE)
_CLEAN_EN_GLOSS_RE = re.compile(r"^[A-Za-z][A-Za-z -]*$")

ENWIKT_SKIP_POS = {"character", "symbol", "punct"}
ENWIKT_CLOSED_POS = {
    "adv",
    "conj",
    "prep",
    "pron",
    "det",
    "intj",
    "num",
    "particle",
    "article",
}
ENWIKT_MODERN_KEEP_TAGS = {
    "slang",
    "informal",
    "colloquial",
    "internet",
    "neologism",
    "computing",
    "texting",
    "idiom",
    "african-american vernacular",
}
ENWIKT_NOISE_ARCHAIC_TAGS = {"obsolete", "archaic", "historical", "rare", "dated"}
ENWIKT_MAX_GLOSSES_PER_GROUP = 8
ENWIKT_MAX_EXAMPLES_PER_SENSE = 2
_FORM_OF_PREFIXES = (
    "plural of ",
    "simple past of ",
    "past participle of ",
    "present participle of ",
    "third-person singular simple present indicative of ",
    "comparative of ",
    "superlative of ",
    "alternative spelling of ",
    "alternative form of ",
    "misspelling of ",
    "eye dialect of ",
    "obsolete spelling of ",
    "archaic spelling of ",
)
_STOP_GLOSS_PREFIXES = {"a", "an", "the", "of", "in", "on", "by", "for", "with"}

KBBI_POS_MAP = {
    "n": "noun",
    "v": "verb",
    "a": "adjective",
    "adv": "adverb",
    "p": "particle",
    "pron": "pronoun",
    "num": "numeral",
    "bentuk terikat": "bound morpheme",
}
KBBI_REGISTER_MAP = {
    "kl": "klasik",
    "cak": "cakapan",
    "ark": "arkais",
    "ki": "kiasan",
    "kas": "kasar",
    "hor": "hormat",
}
KBBI_LEADING_MARKER_MAP = {
    "sing": "singkatan",
    "kp": "kependekan",
    "ukp": "ungkapan",
    "akr": "akronim",
    "ki": "kiasan",
}
_KBBI_HTML_RE = re.compile(r"</?(?:i|b|u|sub|sup|em|strong|ki)\b[^>]*>|<sub2</sub>")
_KBBI_POS_RE = re.compile(r"\[([^\[\]]+)\]")
_KBBI_ORIGIN_RE = re.compile(r"<([^<>]+)>")
_KBBI_DOMAIN_RE = re.compile(r"\{([^{}]+)\}")
_KBBI_REGISTER_RE = re.compile(r"\((kl|cak|ark|ki|kas|hor)\)", re.IGNORECASE)
_KBBI_LEADING_NUM_RE = re.compile(r"^\d+\.\s*")
_KBBI_LEADING_BTB_RE = re.compile(
    r"^\s*bentuk tidak baku:[^\n]*\n+(?=(?:\d+\.\s*)?[\[\{<])", re.IGNORECASE
)
_KBBI_LEADING_ROOT_RE = re.compile(r"^\s*([^\n\[\{<]+)\n+(?=(?:\d+\.\s*)?[\[\{<])")
_KBBI_LEADING_MARKER_RE = re.compile(r"^(sing|kp|ukp|akr|ki)(?=\s|$)", re.IGNORECASE)


def normalize_key(text: str) -> str:
    """Normalize a headword or phrase: NFC -> NFD strip Mn -> lowercase -> collapse spaces -> trim."""
    if not text:
        return ""
    nfc = unicodedata.normalize("NFC", text)
    nfd = unicodedata.normalize("NFD", nfc)
    stripped = "".join(ch for ch in nfd if unicodedata.category(ch) != "Mn")
    return " ".join(stripped.lower().split())


def _clean_text(text: str | None) -> str:
    if not text:
        return ""
    return " ".join(text.split())


def _dedup_strings(items: Iterable[str] | None) -> list[str]:
    if not items:
        return []
    seen: set[str] = set()
    out: list[str] = []
    for item in items:
        cleaned = _clean_text(str(item))
        if cleaned and cleaned not in seen:
            seen.add(cleaned)
            out.append(cleaned)
    return out


def _merge_sources(existing: str, new_source: str) -> str:
    parts = [p.strip() for p in existing.split(",") if p.strip()]
    if new_source not in parts:
        parts.append(new_source)
    return ",".join(parts)


def upsert_entry(
    conn: sqlite3.Connection,
    headword: str,
    lang: str,
    ipa: str | None,
    etymology: str | None,
    source: str,
) -> int:
    """Insert or merge a canonical entry keyed by (headword_norm, lang)."""
    headword_clean = _clean_text(headword)
    headword_norm = normalize_key(headword_clean)
    if not headword_norm:
        raise ValueError(f"Empty normalized headword for {headword!r}")

    ipa_clean = _clean_text(ipa) or None
    ety_clean = _clean_text(etymology) or None

    row = conn.execute(
        "SELECT id, ipa, etymology, source FROM entries WHERE headword_norm = ? AND lang = ? LIMIT 1",
        (headword_norm, lang),
    ).fetchone()

    if row is not None:
        entry_id, existing_ipa, existing_ety, existing_source = row
        merged_ipa = existing_ipa if (existing_ipa and existing_ipa.strip()) else ipa_clean
        merged_ety = existing_ety if (existing_ety and existing_ety.strip()) else ety_clean
        merged_source = _merge_sources(existing_source, source)
        if merged_ipa != existing_ipa or merged_ety != existing_ety or merged_source != existing_source:
            conn.execute(
                "UPDATE entries SET ipa = ?, etymology = ?, source = ? WHERE id = ?",
                (merged_ipa, merged_ety, merged_source, entry_id),
            )
        return int(entry_id)

    cur = conn.execute(
        "INSERT INTO entries (headword, headword_norm, lang, ipa, etymology, source) VALUES (?, ?, ?, ?, ?, ?)",
        (headword_clean, headword_norm, lang, ipa_clean, ety_clean, source),
    )
    return int(cur.lastrowid)


_NOISY_WIKT_TAGS = frozenset(
    {
        "countable",
        "uncountable",
        "transitive",
        "intransitive",
        "ambitransitive",
        "ditransitive",
        "comparable",
        "not-comparable",
        "canonical",
        "usually",
        "chiefly",
        "often",
        "plural",
        "singular",
        "present",
        "past",
        "participle",
        "reflexive",
        "ergative",
        "stative",
        "attributive",
        "predicative",
        "postpositive",
        "in-plural",
        "no-plural",
        "error-unknown-tag",
    }
)

_FORM_LABEL_COMPACT = {
    "participle, past": "past part.",
    "participle, present": "pres. part.",
    "present, singular, third-person": "3sg",
    "alternative, obsolete": "alt.",
    "alternative": "alt.",
    "misspelling": "missp.",
    "alternative, archaic": "archaic",
}

_COMPACT_SENSE_SOURCES = frozenset({"enwiktionary", "wordnet_bahasa", "wordnet_en_30"})


def add_sense(
    conn: sqlite3.Connection,
    entry_id: int,
    pos: str | None,
    target_lang: str,
    definition: str,
    examples: Iterable[str] | None = None,
    synonyms: Iterable[str] | None = None,
    antonyms: Iterable[str] | None = None,
    tags: Iterable[str] | None = None,
    headword_norm: str | None = None,
    source: str = "",
) -> int | None:
    """Insert a deduplicated sense for (entry_id, target_lang, definition)."""
    def_clean = _clean_text(definition)
    if not def_clean:
        return None

    hw_norm = headword_norm
    if hw_norm is None:
        hw_row = conn.execute(
            "SELECT headword_norm FROM entries WHERE id = ? LIMIT 1",
            (entry_id,),
        ).fetchone()
        hw_norm = hw_row[0] if hw_row is not None else ""

    if hw_norm and normalize_key(def_clean) == hw_norm:
        return None

    existing = conn.execute(
        "SELECT id FROM senses WHERE entry_id = ? AND target_lang = ? AND definition = ? LIMIT 1",
        (entry_id, target_lang, def_clean),
    ).fetchone()
    if existing is not None:
        return int(existing[0])

    next_order = conn.execute(
        "SELECT COALESCE(MAX(sense_order), 0) + 1 FROM senses WHERE entry_id = ?",
        (entry_id,),
    ).fetchone()[0]

    pos_clean = _clean_text(pos).lower() or None
    source_clean = _clean_text(source)
    examples_cap = (
        1
        if (
            source_clean in {"wordnet_bahasa", "wordnet_en_30"}
            or (source_clean == "enwiktionary" and target_lang == "en")
        )
        else 2
    )
    examples_list = _dedup_strings(examples)[:examples_cap]
    synonyms_list = _dedup_strings(synonyms)[:5]
    antonyms_list = _dedup_strings(antonyms)[:4]
    tags_raw = _dedup_strings(tags)
    if source_clean == "enwiktionary":
        tags_raw = [t for t in tags_raw if t.lower() not in _NOISY_WIKT_TAGS]
    tags_list = tags_raw[:3]
    stored_source = "" if source_clean in _COMPACT_SENSE_SOURCES else source_clean

    cur = conn.execute(
        """
        INSERT INTO senses (
            entry_id, sense_order, pos, target_lang, definition,
            examples_json, synonyms_json, antonyms_json, tags_json, source
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        """,
        (
            entry_id,
            int(next_order),
            pos_clean,
            target_lang,
            def_clean,
            json.dumps(examples_list, ensure_ascii=False) if examples_list else None,
            json.dumps(synonyms_list, ensure_ascii=False) if synonyms_list else None,
            json.dumps(antonyms_list, ensure_ascii=False) if antonyms_list else None,
            json.dumps(tags_list, ensure_ascii=False) if tags_list else None,
            stored_source,
        ),
    )
    return int(cur.lastrowid)


def add_form(
    conn: sqlite3.Connection,
    entry_id: int,
    form_text: str,
    form_label: str | None = None,
) -> None:
    form_norm = normalize_key(form_text)
    if not form_norm or form_norm == "-":
        return
    raw_label = _clean_text(form_label)
    if raw_label:
        label_clean = _FORM_LABEL_COMPACT.get(raw_label.lower(), raw_label)
        if len(label_clean) > 24:
            label_clean = label_clean[:24].rstrip()
    else:
        label_clean = None
    conn.execute(
        "INSERT OR IGNORE INTO forms (form_norm, entry_id, form_label) VALUES (?, ?, ?)",
        (form_norm, entry_id, label_clean),
    )


def add_phrase(
    conn: sqlite3.Connection,
    text_id: str,
    text_en: str,
    source: str,
) -> None:
    id_clean = _clean_text(text_id)
    en_clean = _clean_text(text_en)
    if not id_clean or not en_clean:
        return
    id_words = id_clean.split()
    en_words = en_clean.split()
    if len(id_words) > 5 or len(en_words) > 5:
        return
    if len(id_words) < 2 and len(en_words) < 2:
        return

    norm_id = normalize_key(id_clean)
    norm_en = normalize_key(en_clean)
    if not norm_id or not norm_en:
        return

    exists = conn.execute(
        "SELECT 1 FROM phrases WHERE norm_id = ? AND norm_en = ? LIMIT 1",
        (norm_id, norm_en),
    ).fetchone()
    if exists is not None:
        return
    conn.execute(
        "INSERT INTO phrases (text_id, text_en, norm_id, norm_en, source) VALUES (?, ?, ?, ?, ?)",
        (id_clean, en_clean, norm_id, norm_en, source),
    )


def _extract_ipa(obj: dict) -> str | None:
    for sound in obj.get("sounds") or []:
        if isinstance(sound, dict):
            ipa = _clean_text(sound.get("ipa"))
            if ipa:
                return ipa
    return None


def _extract_examples(
    sense: dict,
    *,
    skip_quotations: bool = False,
    max_len: int | None = None,
) -> list[str]:
    out: list[str] = []
    for ex in sense.get("examples") or []:
        if isinstance(ex, str):
            cleaned = _clean_text(ex)
        elif isinstance(ex, dict):
            if skip_quotations and _clean_text(ex.get("type")).lower() == "quotation":
                continue
            text = _clean_text(ex.get("text"))
            tr = _clean_text(ex.get("translation") or ex.get("english"))
            if text and tr:
                cleaned = f"{text} — {tr}"
            else:
                cleaned = text
        else:
            cleaned = ""
        if cleaned and (max_len is None or len(cleaned) <= max_len):
            out.append(cleaned)
    return out


def _extract_word_list(items: Iterable | None) -> list[str]:
    out: list[str] = []
    for item in items or []:
        if isinstance(item, str):
            val = _clean_text(item)
        elif isinstance(item, dict):
            val = _clean_text(item.get("word") or item.get("term"))
        else:
            val = ""
        if val:
            out.append(val)
    return out


def _extract_tags(sense: dict, entry_obj: dict | None = None) -> list[str]:
    tags: list[str] = []
    for src in (sense, entry_obj or {}):
        for key in ("tags", "topics"):
            for val in src.get(key) or []:
                if isinstance(val, str):
                    cleaned = _clean_text(val)
                    if cleaned:
                        tags.append(cleaned)
    return _dedup_strings(tags)


def _ingest_kaikki_forms(
    conn: sqlite3.Connection,
    entry_id: int,
    headword_norm: str,
    obj: dict,
    *,
    skip_multiword_for_single: bool = False,
) -> None:
    single_word = " " not in headword_norm
    for form_item in obj.get("forms") or []:
        if isinstance(form_item, dict):
            form_val = _clean_text(form_item.get("form"))
            tags = [str(t).strip() for t in (form_item.get("tags") or []) if str(t).strip()]
            # Skip Kaikki structural/table headers or self-references
            if not form_val or "table-tags" in tags or "inflection-template" in tags:
                continue
            form_norm = normalize_key(form_val)
            if not form_norm or form_norm == headword_norm:
                continue
            if skip_multiword_for_single and single_word and " " in form_norm:
                continue
            label = ", ".join(tags) if tags else None
            add_form(conn, entry_id, form_val, label)
        elif isinstance(form_item, str):
            form_val = _clean_text(form_item)
            form_norm = normalize_key(form_val)
            if not form_norm or form_norm == headword_norm:
                continue
            if skip_multiword_for_single and single_word and " " in form_norm:
                continue
            add_form(conn, entry_id, form_val, None)


def _iter_translations(obj: dict) -> Iterator[dict]:
    for tr in obj.get("translations") or []:
        if isinstance(tr, dict):
            yield tr
    for sense in obj.get("senses") or []:
        if isinstance(sense, dict):
            for tr in sense.get("translations") or []:
                if isinstance(tr, dict):
                    yield tr


def _is_en_translation(tr: dict) -> bool:
    code = _clean_text(tr.get("lang_code") or tr.get("code")).lower()
    name = _clean_text(tr.get("lang")).lower()
    return code in {"en", "eng"} or name in {"en", "english", "inggris", "bahasa inggris"}


def _is_id_translation(tr: dict) -> bool:
    code = _clean_text(tr.get("lang_code") or tr.get("code")).lower()
    name = _clean_text(tr.get("lang")).lower()
    return code in {"id", "ind"} or name in {"id", "indonesian", "indonesia", "bahasa indonesia"}


def _extract_gloss(sense: dict) -> str:
    glosses = sense.get("glosses") or sense.get("raw_glosses") or []
    cleaned = [_clean_text(str(g)) for g in glosses if _clean_text(str(g))]
    if not cleaned:
        return ""
    return cleaned[-1]


def ingest_idwiktionary(jsonl_iter: Iterable[str], conn: sqlite3.Connection) -> None:
    """Ingest Kaikki Indonesian Wiktionary JSONL lines."""
    for raw_line in jsonl_iter:
        line = raw_line.strip()
        if not line:
            continue
        try:
            obj = json.loads(line)
        except json.JSONDecodeError:
            continue

        word = _clean_text(obj.get("word"))
        if not word or not normalize_key(word):
            continue

        lang_code = _clean_text(obj.get("lang_code")).lower()
        lang_name = _clean_text(obj.get("lang")).lower()

        if lang_code == "id" or lang_name in {"bahasa indonesia", "indonesian", "indonesia"}:
            entry_lang = "id"
            sense_target_lang = "id"
        elif lang_code == "en" or lang_name in {"bahasa inggris", "english", "inggris"}:
            entry_lang = "en"
            sense_target_lang = "id"
        else:
            continue

        ipa = _extract_ipa(obj)
        etymology = _clean_text(obj.get("etymology_text")) or None
        pos = _clean_text(obj.get("pos")).lower() or None
        entry_id = upsert_entry(conn, word, entry_lang, ipa, etymology, "idwiktionary")
        headword_norm = normalize_key(word)

        entry_syns = _extract_word_list(obj.get("synonyms"))
        entry_ants = _extract_word_list(obj.get("antonyms"))

        for sense in obj.get("senses") or []:
            if not isinstance(sense, dict):
                continue
            gloss = _extract_gloss(sense)
            if not gloss:
                continue
            examples = _extract_examples(sense)
            syns = _extract_word_list(sense.get("synonyms")) + entry_syns
            ants = _extract_word_list(sense.get("antonyms")) + entry_ants
            tags = _extract_tags(sense, obj)
            add_sense(
                conn,
                entry_id,
                pos,
                sense_target_lang,
                gloss,
                examples=examples,
                synonyms=syns,
                antonyms=ants,
                tags=tags,
                headword_norm=headword_norm,
                source="idwiktionary",
            )

        for tr in _iter_translations(obj):
            tr_word = _clean_text(tr.get("word"))
            if not tr_word:
                continue
            if entry_lang == "id" and _is_en_translation(tr):
                add_sense(
                    conn, entry_id, pos, "en", tr_word, headword_norm=headword_norm, source="idwiktionary"
                )
                add_phrase(conn, word, tr_word, "idwiktionary")
            elif entry_lang == "en" and _is_id_translation(tr):
                add_sense(
                    conn, entry_id, pos, "id", tr_word, headword_norm=headword_norm, source="idwiktionary"
                )
                add_phrase(conn, tr_word, word, "idwiktionary")

        _ingest_kaikki_forms(conn, entry_id, headword_norm, obj)


def _has_modern_tag_or_topic(obj: dict) -> bool:
    for key in ("tags", "topics"):
        for val in obj.get(key) or []:
            if isinstance(val, str) and normalize_key(val).replace(" ", "-") in MODERN_TAGS_TOPICS:
                return True
    for sense in obj.get("senses") or []:
        if not isinstance(sense, dict):
            continue
        for key in ("tags", "topics"):
            for val in sense.get(key) or []:
                if isinstance(val, str) and normalize_key(val).replace(" ", "-") in MODERN_TAGS_TOPICS:
                    return True
    return False


def _extract_sense_form_of(sense: dict) -> list[tuple[str, str | None]]:
    tags = [
        str(t).strip()
        for t in (sense.get("tags") or [])
        if str(t).strip() and str(t).strip() not in {"form-of", "alt-of"}
    ]
    label = ", ".join(tags) if tags else None
    targets: list[tuple[str, str | None]] = []
    for key, fallback_label in (("form_of", "form-of"), ("alt_of", "alt-of")):
        for item in sense.get(key) or []:
            if isinstance(item, dict):
                target = _clean_text(item.get("word"))
            elif isinstance(item, str):
                target = _clean_text(item)
            else:
                target = ""
            if target:
                targets.append((target, label or fallback_label))
    return targets


def _is_clean_reverse_term(term: str) -> bool:
    if not term or len(term) > 48:
        return False
    words = term.split()
    if not (1 <= len(words) <= 4):
        return False
    if any(ch in "()[];/,:“”\"`" for ch in term):
        return False
    has_alpha = False
    for ch in term:
        if ch.isalpha():
            has_alpha = True
        elif ch not in " -'’":
            return False
    return has_alpha


def _extract_clean_short_en_candidate(
    gloss: str, pos: str | None, core_en_set: set[str]
) -> str | None:
    if not gloss or not _CLEAN_EN_GLOSS_RE.fullmatch(gloss):
        return None
    words = gloss.split()
    if not (1 <= len(words) <= 3):
        return None
    first = words[0].lower()
    if first in _STOP_GLOSS_PREFIXES:
        return None
    if first == "to":
        if pos == "verb" and len(words) == 2:
            cand = words[1]
        else:
            return None
    else:
        cand = gloss

    cand_norm = normalize_key(cand)
    if not cand_norm:
        return None
    if cand_norm in core_en_set or (" " not in cand_norm and len(cand_norm) <= 24):
        return cand
    return None


def _get_group_sense_count(
    conn: sqlite3.Connection,
    cache: dict[tuple[int, str, str], int],
    entry_id: int,
    pos: str | None,
    target_lang: str,
) -> int:
    key = (entry_id, pos or "", target_lang)
    if key in cache:
        return cache[key]
    if len(cache) > 200_000:
        cache.clear()
    cnt = int(
        conn.execute(
            "SELECT COUNT(*) FROM senses WHERE entry_id = ? AND COALESCE(pos, '') = ? AND target_lang = ?",
            key,
        ).fetchone()[0]
    )
    cache[key] = cnt
    return cnt


def _add_sense_capped(
    conn: sqlite3.Connection,
    cache: dict[tuple[int, str, str], int],
    entry_id: int,
    pos: str | None,
    target_lang: str,
    definition: str,
    *,
    examples: Iterable[str] | None = None,
    synonyms: Iterable[str] | None = None,
    antonyms: Iterable[str] | None = None,
    tags: Iterable[str] | None = None,
    headword_norm: str | None = None,
    source: str = "",
    cap: int = ENWIKT_MAX_GLOSSES_PER_GROUP,
) -> int | None:
    pos_clean = (pos or "").strip().lower()
    if _get_group_sense_count(conn, cache, entry_id, pos_clean, target_lang) >= cap:
        return None
    before_changes = conn.total_changes
    sense_id = add_sense(
        conn,
        entry_id,
        pos_clean or None,
        target_lang,
        definition,
        examples=examples,
        synonyms=synonyms,
        antonyms=antonyms,
        tags=tags,
        headword_norm=headword_norm,
        source=source,
    )
    if sense_id is not None and conn.total_changes > before_changes:
        key = (entry_id, pos_clean, target_lang)
        cache[key] = cache.get(key, 0) + 1
    return sense_id


def ingest_enwiktionary_stream(
    jsonl_iter: Iterable[str],
    core_en_set: set[str],
    conn: sqlite3.Connection,
) -> None:
    """Stream-ingest Kaikki English Wiktionary JSONL lines without materializing in memory."""
    group_counts: dict[tuple[int, str, str], int] = {}
    deferred_forms: list[tuple[str, str, str | None]] = []
    existing_en_norms = {
        row[0]
        for row in conn.execute("SELECT headword_norm FROM entries WHERE lang = 'en'")
    }
    retained = 0

    for raw_line in jsonl_iter:
        line = raw_line.strip()
        if not line:
            continue
        try:
            obj = json.loads(line)
        except json.JSONDecodeError:
            continue

        raw_lang = obj.get("lang_code")
        if not isinstance(raw_lang, str):
            continue
        lang_code = raw_lang.strip().lower()
        if lang_code not in {"id", "en"}:
            continue

        word = _clean_text(obj.get("word"))
        word_norm = normalize_key(word)
        if not word_norm:
            continue

        pos = _clean_text(obj.get("pos")).lower() or None

        if lang_code == "id":
            ipa = _extract_ipa(obj)
            etymology = _clean_text(obj.get("etymology_text")) or None
            if etymology and len(etymology) > 140:
                etymology = etymology[:139].rstrip() + "…"
            entry_syns = _extract_word_list(obj.get("synonyms"))[:6]
            entry_ants = _extract_word_list(obj.get("antonyms"))[:6]

            entry_id = upsert_entry(conn, word, "id", ipa, etymology, "enwiktionary")
            for sense in obj.get("senses") or []:
                if not isinstance(sense, dict):
                    continue
                gloss = _extract_gloss(sense)
                if not gloss:
                    continue
                added_id = _add_sense_capped(
                    conn,
                    group_counts,
                    entry_id,
                    pos,
                    "en",
                    gloss,
                    examples=_extract_examples(sense, skip_quotations=True, max_len=180)[
                        :ENWIKT_MAX_EXAMPLES_PER_SENSE
                    ],
                    synonyms=(_extract_word_list(sense.get("synonyms")) + entry_syns)[:6],
                    antonyms=(_extract_word_list(sense.get("antonyms")) + entry_ants)[:6],
                    tags=_extract_tags(sense, obj)[:5],
                    headword_norm=word_norm,
                    source="enwiktionary",
                )
                if added_id is not None:
                    cand = _extract_clean_short_en_candidate(gloss, pos, core_en_set)
                    if cand is not None:
                        cand_norm = normalize_key(cand)
                        if cand_norm != word_norm:
                            en_id = upsert_entry(conn, cand, "en", None, None, "enwiktionary")
                            existing_en_to_id = int(
                                conn.execute(
                                    "SELECT COUNT(*) FROM senses WHERE entry_id = ? AND target_lang = 'id'",
                                    (en_id,),
                                ).fetchone()[0]
                            )
                            if existing_en_to_id < 4:
                                _add_sense_capped(
                                    conn,
                                    group_counts,
                                    en_id,
                                    pos,
                                    "id",
                                    word,
                                    headword_norm=cand_norm,
                                    source="enwiktionary",
                                )

            for tr in _iter_translations(obj):
                tr_word = _clean_text(tr.get("word"))
                if tr_word and _is_en_translation(tr):
                    _add_sense_capped(
                        conn,
                        group_counts,
                        entry_id,
                        pos,
                        "en",
                        tr_word,
                        headword_norm=word_norm,
                        source="enwiktionary",
                    )
                    add_phrase(conn, word, tr_word, "enwiktionary")
                    if _is_clean_reverse_term(tr_word):
                        tr_norm = normalize_key(tr_word)
                        if tr_norm and tr_norm != word_norm:
                            en_tr_id = upsert_entry(conn, tr_word, "en", None, None, "enwiktionary")
                            _add_sense_capped(
                                conn,
                                group_counts,
                                en_tr_id,
                                pos,
                                "id",
                                word,
                                headword_norm=tr_norm,
                                source="enwiktionary",
                            )

            _ingest_kaikki_forms(
                conn, entry_id, word_norm, obj, skip_multiword_for_single=True
            )
            retained += 1
            if retained % 25000 == 0:
                conn.commit()
            continue

        # lang_code == "en"
        if pos in ENWIKT_SKIP_POS:
            continue

        id_translations = _dedup_strings(
            _clean_text(tr.get("word"))
            for tr in _iter_translations(obj)
            if _is_id_translation(tr) and _clean_text(tr.get("word"))
        )
        if pos == "name" and not id_translations:
            continue

        real_senses: list[tuple[dict, str]] = []
        redirect_targets: list[tuple[str, str | None]] = []
        for sense in obj.get("senses") or []:
            if not isinstance(sense, dict):
                continue
            gloss = _extract_gloss(sense)
            targets = _extract_sense_form_of(sense)
            if targets:
                redirect_targets.extend(targets)
            sense_tags = [str(t).strip() for t in (sense.get("tags") or [])]
            is_redirect = (
                bool(targets)
                or "form-of" in sense_tags
                or "alt-of" in sense_tags
                or (gloss.lower().startswith(_FORM_OF_PREFIXES) if gloss else False)
            )
            if not is_redirect and gloss:
                real_senses.append((sense, gloss))

        if not real_senses and not id_translations:
            for base_word, form_label in redirect_targets:
                base_norm = normalize_key(base_word)
                if base_norm and base_norm != word_norm:
                    deferred_forms.append((word, base_norm, form_label))
            continue

        # Curate monolingual-only EN entries so obscure chemicals/archaic stubs do not bloat DB size.
        ipa = _extract_ipa(obj)
        entry_syns = _extract_word_list(obj.get("synonyms"))[:6]
        if not id_translations and word_norm not in core_en_set and word_norm not in existing_en_norms:
            all_tags_lower: set[str] = set()
            has_example = False
            for sense, _ in real_senses:
                for t in _extract_tags(sense, obj):
                    all_tags_lower.add(t.lower())
                if not has_example and _extract_examples(sense, skip_quotations=True, max_len=140):
                    has_example = True
            wc = len(word_norm.split())
            has_modern = bool(all_tags_lower & ENWIKT_MODERN_KEEP_TAGS)
            is_archaic = bool(all_tags_lower & ENWIKT_NOISE_ARCHAIC_TAGS)
            forms_cnt = len(obj.get("forms") or [])
            keep_mono = (
                (has_modern and wc <= 3 and not ("vulgar" in all_tags_lower and wc >= 3))
                or (bool(ipa) and wc <= 2 and not is_archaic)
                or (pos in ENWIKT_CLOSED_POS and wc <= 2 and not is_archaic)
                or (
                    wc == 1
                    and word == word.lower()
                    and not is_archaic
                    and (
                        len(real_senses) >= 2
                        or forms_cnt >= 2
                        or has_example
                        or bool(entry_syns)
                    )
                )
            )
            if not keep_mono:
                for base_word, form_label in redirect_targets:
                    base_norm = normalize_key(base_word)
                    if base_norm and base_norm != word_norm:
                        deferred_forms.append((word, base_norm, form_label))
                continue

        # Passed retention filter: now extract expensive fields
        etymology = _clean_text(obj.get("etymology_text")) or None
        if etymology and len(etymology) > 140:
            etymology = etymology[:139].rstrip() + "…"
        entry_ants = _extract_word_list(obj.get("antonyms"))[:6]

        entry_id = upsert_entry(conn, word, "en", ipa, etymology, "enwiktionary")
        existing_en_norms.add(word_norm)
        for tr_word in id_translations:
            _add_sense_capped(
                conn,
                group_counts,
                entry_id,
                pos,
                "id",
                tr_word,
                headword_norm=word_norm,
                source="enwiktionary",
            )
            add_phrase(conn, tr_word, word, "enwiktionary")
            if _is_clean_reverse_term(tr_word):
                tr_norm = normalize_key(tr_word)
                if tr_norm and tr_norm != word_norm:
                    id_tr_id = upsert_entry(conn, tr_word, "id", None, None, "enwiktionary")
                    _add_sense_capped(
                        conn,
                        group_counts,
                        id_tr_id,
                        pos,
                        "en",
                        word,
                        headword_norm=tr_norm,
                        source="enwiktionary",
                    )

        mono_ex_cap = ENWIKT_MAX_EXAMPLES_PER_SENSE if id_translations else 1
        for sense, gloss in real_senses:
            _add_sense_capped(
                conn,
                group_counts,
                entry_id,
                pos,
                "en",
                gloss,
                examples=_extract_examples(sense, skip_quotations=True, max_len=140)[
                    :mono_ex_cap
                ],
                synonyms=(_extract_word_list(sense.get("synonyms")) + entry_syns)[:6],
                antonyms=(_extract_word_list(sense.get("antonyms")) + entry_ants)[:6],
                tags=_extract_tags(sense, obj)[:5],
                headword_norm=word_norm,
                source="enwiktionary",
            )

        for base_word, form_label in redirect_targets:
            base_norm = normalize_key(base_word)
            if base_norm and base_norm != word_norm:
                deferred_forms.append((word, base_norm, form_label))

        _ingest_kaikki_forms(
            conn, entry_id, word_norm, obj, skip_multiword_for_single=True
        )
        retained += 1
        if retained % 25000 == 0:
            conn.commit()

    if deferred_forms:
        base_id_cache: dict[str, int | None] = {}
        for form_word, base_norm, form_label in deferred_forms:
            if base_norm not in base_id_cache:
                if len(base_id_cache) > 200_000:
                    base_id_cache.clear()
                row = conn.execute(
                    "SELECT id FROM entries WHERE headword_norm = ? AND lang = 'en' LIMIT 1",
                    (base_norm,),
                ).fetchone()
                base_id_cache[base_norm] = int(row[0]) if row is not None else None
            base_entry_id = base_id_cache[base_norm]
            if base_entry_id is not None:
                add_form(conn, base_entry_id, form_word, form_label)


def _parse_wn_en_gloss(gloss_raw: str) -> tuple[str, list[str]]:
    examples = [_clean_text(m) for m in _WN_QUOTE_RE.findall(gloss_raw) if _clean_text(m)]
    def_part = _WN_QUOTE_RE.sub("", gloss_raw)
    # Remove trailing/orphan semicolons left behind by stripped quoted examples
    chunks = [chunk.strip(" ;") for chunk in def_part.split(";")]
    cleaned_chunks = [_clean_text(chunk) for chunk in chunks if _clean_text(chunk)]
    definition = "; ".join(cleaned_chunks) if cleaned_chunks else _clean_text(gloss_raw)
    return definition, _dedup_strings(examples)


def _parse_wn_en_data(wn_en_data_iters) -> dict[str, tuple[str | None, list[str], str, list[str]]]:
    synsets: dict[str, tuple[str | None, list[str], str, list[str]]] = {}
    if isinstance(wn_en_data_iters, dict):
        iter_list = list(wn_en_data_iters.values())
    else:
        iter_list = list(wn_en_data_iters or [])

    for line_iter in iter_list:
        for raw_line in line_iter:
            if not raw_line or raw_line.startswith(" ") or raw_line.startswith("#"):
                continue
            if "|" not in raw_line:
                continue
            left, gloss_raw = raw_line.split("|", 1)
            tokens = left.split()
            if len(tokens) < 5:
                continue
            offset = tokens[0]
            ss_type = tokens[2]
            mapped_ss = "a" if ss_type == "s" else ss_type
            synset_id = f"{offset}-{mapped_ss}"
            pos_name = WN_POS_MAP.get(ss_type)
            try:
                w_cnt = int(tokens[3], 16)
            except ValueError:
                continue

            lemmas: list[str] = []
            for k in range(w_cnt):
                idx = 4 + 2 * k
                if idx >= len(tokens):
                    break
                raw_word = tokens[idx].replace("_", " ")
                raw_word = _WN_ADJ_MARKER_RE.sub("", raw_word)
                cleaned = _clean_text(raw_word)
                if cleaned:
                    lemmas.append(cleaned)

            lemmas = _dedup_strings(lemmas)
            definition, examples = _parse_wn_en_gloss(gloss_raw)
            synsets[synset_id] = (pos_name, lemmas, definition, examples)
    return synsets


def ingest_wordnet_30_and_bahasa(
    wn_msa_iter: Iterable[str],
    wn_ind_def_iter: Iterable[str],
    wn_en_data_iters: Iterable[Iterable[str]] | dict[str, Iterable[str]],
    conn: sqlite3.Connection,
) -> None:
    """Join Princeton WordNet 3.0 synsets with Wordnet Bahasa and Indonesian definitions."""
    en_synsets = _parse_wn_en_data(wn_en_data_iters)

    ind_defs: dict[str, str] = {}
    for raw_line in wn_ind_def_iter:
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) < 3:
            continue
        synset_id = parts[0].strip()
        definition = _clean_text(parts[2])
        if synset_id and definition:
            ind_defs[synset_id] = definition

    id_synset_lemmas: dict[str, list[str]] = {}
    for raw_line in wn_msa_iter:
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) < 4:
            continue
        synset_id = parts[0].strip()
        lang_col = parts[1].strip()
        goodness = parts[2].strip()
        lemma = _clean_text(parts[3].replace("_", " "))
        # STRICT quality filter: keep only Indonesian/Both with High/Medium goodness
        if lang_col not in ("I", "B") or goodness not in ("Y", "O"):
            continue
        if not synset_id or not lemma:
            continue
        bucket = id_synset_lemmas.setdefault(synset_id, [])
        if lemma not in bucket:
            bucket.append(lemma)

    for synset_id, id_lemmas in id_synset_lemmas.items():
        en_info = en_synsets.get(synset_id)
        id_def = ind_defs.get(synset_id)
        pos_name = en_info[0] if en_info else None

        if en_info is not None:
            _, en_lemmas, en_def, en_examples = en_info
        else:
            en_lemmas = []
            en_def = ""
            en_examples = []

        for id_lemma in id_lemmas:
            id_norm = normalize_key(id_lemma)
            if not id_norm:
                continue
            siblings = [x for x in id_lemmas if normalize_key(x) != id_norm]
            entry_id = upsert_entry(conn, id_lemma, "id", None, None, "wordnet_bahasa")
            filtered_en = [x for x in en_lemmas if normalize_key(x) != id_norm]
            en_summary = ", ".join(filtered_en[:5])
            if en_summary:
                add_sense(
                    conn,
                    entry_id,
                    pos_name,
                    "en",
                    en_summary,
                    examples=en_examples,
                    synonyms=siblings,
                    headword_norm=id_norm,
                    source="wordnet_bahasa",
                )
            if en_def:
                add_sense(
                    conn,
                    entry_id,
                    pos_name,
                    "en",
                    en_def,
                    examples=en_examples,
                    synonyms=siblings,
                    headword_norm=id_norm,
                    source="wordnet_bahasa",
                )
            if id_def:
                add_sense(
                    conn,
                    entry_id,
                    pos_name,
                    "id",
                    id_def,
                    synonyms=siblings,
                    headword_norm=id_norm,
                    source="wordnet_bahasa",
                )

        if en_info is not None and en_lemmas:
            for en_lemma in en_lemmas:
                en_norm = normalize_key(en_lemma)
                if not en_norm:
                    continue
                en_siblings = [x for x in en_lemmas if normalize_key(x) != en_norm]
                en_entry_id = upsert_entry(conn, en_lemma, "en", None, None, "wordnet_en_30")
                filtered_id = [x for x in id_lemmas if normalize_key(x) != en_norm]
                id_summary = ", ".join(filtered_id[:6])
                if id_summary:
                    add_sense(
                        conn,
                        en_entry_id,
                        pos_name,
                        "id",
                        id_summary,
                        synonyms=en_siblings,
                        headword_norm=en_norm,
                        source="wordnet_bahasa",
                    )
                if id_def:
                    add_sense(
                        conn,
                        en_entry_id,
                        pos_name,
                        "id",
                        id_def,
                        synonyms=en_siblings,
                        headword_norm=en_norm,
                        source="wordnet_bahasa",
                    )
                if en_def:
                    add_sense(
                        conn,
                        en_entry_id,
                        pos_name,
                        "en",
                        en_def,
                        examples=en_examples,
                        synonyms=en_siblings,
                        headword_norm=en_norm,
                        source="wordnet_en_30",
                    )

            primary_en = en_lemmas[0]
            primary_id = id_lemmas[0]
            for id_lemma in id_lemmas:
                if 2 <= len(id_lemma.split()) <= 5 and len(primary_en.split()) <= 5:
                    add_phrase(conn, id_lemma, primary_en, "wordnet_bahasa")
            for en_lemma in en_lemmas:
                if 2 <= len(en_lemma.split()) <= 5 and len(primary_id.split()) <= 5:
                    add_phrase(conn, primary_id, en_lemma, "wordnet_bahasa")


def ingest_wordlists_and_roots(
    sastrawi_iter: Iterable[str],
    id_words_iter: Iterable[str],
    en_words_iter: Iterable[str],
    conn: sqlite3.Connection,
) -> None:
    """Populate spell_lexicon with Sastrawi roots (is_root=1), Wikidepia ID, and Outparse EN."""
    for raw_line in sastrawi_iter:
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        word_norm = normalize_key(line)
        if not word_norm:
            continue
        conn.execute(
            """
            INSERT INTO spell_lexicon (word_norm, lang, is_root)
            VALUES (?, 'id', 1)
            ON CONFLICT(word_norm, lang) DO UPDATE SET is_root = 1
            """,
            (word_norm,),
        )

    for raw_line in id_words_iter:
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        word_norm = normalize_key(line)
        if not word_norm:
            continue
        conn.execute(
            "INSERT OR IGNORE INTO spell_lexicon (word_norm, lang, is_root) VALUES (?, 'id', 0)",
            (word_norm,),
        )

    for raw_line in en_words_iter:
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        word_norm = normalize_key(line)
        if not word_norm:
            continue
        conn.execute(
            "INSERT OR IGNORE INTO spell_lexicon (word_norm, lang, is_root) VALUES (?, 'en', 1)",
            (word_norm,),
        )


def parse_kbbi_v6_makna(
    makna_list: list[str], contoh_list: list[str], kata: str
) -> list[dict]:
    """Parse KBBI v6 makna strings and contoh list into structured sense dicts."""
    kata_clean = _clean_text(kata)
    kata_norm = normalize_key(kata_clean)

    cleaned_examples: list[str] = []
    for ex in contoh_list or []:
        ex_str = str(ex)
        if kata_clean:
            ex_str = ex_str.replace("--", kata_clean).replace("~", kata_clean)
        ex_clean = _clean_text(ex_str)
        if ex_clean:
            cleaned_examples.append(ex_clean)
    cleaned_examples = _dedup_strings(cleaned_examples)

    parsed: list[dict] = []
    for raw_makna in makna_list or []:
        if not isinstance(raw_makna, str) or not raw_makna.strip():
            continue

        text = _KBBI_LEADING_BTB_RE.sub("", raw_makna)
        root_match = _KBBI_LEADING_ROOT_RE.match(text)
        if root_match is not None:
            first_line = root_match.group(1).strip()
            if (
                first_line.lower() not in KBBI_LEADING_MARKER_MAP
                and not _KBBI_LEADING_NUM_RE.match(first_line)
                and not re.search(r"[.;:]", first_line)
            ):
                text = text[root_match.end():]

        for raw_chunk in re.split(r"\n\n+", text):
            chunk = raw_chunk.strip()
            if not chunk:
                continue

            chunk = _KBBI_LEADING_NUM_RE.sub("", chunk).strip()
            chunk = _KBBI_HTML_RE.sub("", chunk)

            pos_label: str | None = None
            for tok in _KBBI_POS_RE.findall(chunk):
                mapped_pos = KBBI_POS_MAP.get(tok.strip().lower())
                if mapped_pos and pos_label is None:
                    pos_label = mapped_pos
            chunk = _KBBI_POS_RE.sub(" ", chunk)

            tags: list[str] = []
            for tok in _KBBI_ORIGIN_RE.findall(chunk):
                cleaned_tok = _clean_text(tok)
                if cleaned_tok:
                    tags.append(cleaned_tok)
            chunk = _KBBI_ORIGIN_RE.sub(" ", chunk)

            for tok in _KBBI_DOMAIN_RE.findall(chunk):
                cleaned_tok = _clean_text(tok)
                if cleaned_tok:
                    tags.append(cleaned_tok)
            chunk = _KBBI_DOMAIN_RE.sub(" ", chunk)

            for tok in _KBBI_REGISTER_RE.findall(chunk):
                mapped_reg = KBBI_REGISTER_MAP.get(tok.strip().lower())
                if mapped_reg:
                    tags.append(mapped_reg)
            chunk = _KBBI_REGISTER_RE.sub(" ", chunk)

            chunk = _clean_text(chunk)
            while True:
                m_lead = _KBBI_LEADING_MARKER_RE.match(chunk)
                if not m_lead:
                    break
                mapped_lead = KBBI_LEADING_MARKER_MAP[m_lead.group(1).lower()]
                tags.append(mapped_lead)
                chunk = _clean_text(chunk[m_lead.end():])

            definition = chunk.strip(" :;,").strip()
            if (
                not definition
                or len(definition) < 2
                or not any(ch.isalpha() for ch in definition)
                or (kata_norm and normalize_key(definition) == kata_norm)
            ):
                continue

            parsed.append(
                {
                    "pos": pos_label,
                    "definition": definition,
                    "tags": _dedup_strings(tags),
                    "examples": [],
                }
            )

    for idx, sense in enumerate(parsed):
        sense["examples"] = cleaned_examples[idx * 2 : (idx + 1) * 2]

    return parsed


def ingest_kbbi_v6(json_path_or_iter: Path | str | Iterable[dict], conn: sqlite3.Connection) -> None:
    """Ingest KBBI Edisi VI JSON records into entries, senses, forms, and spell_lexicon."""
    if isinstance(json_path_or_iter, (str, Path)):
        with open(json_path_or_iter, "rt", encoding="utf-8", errors="replace") as fh:
            records = json.load(fh)
    else:
        records = json_path_or_iter

    ingested = 0
    for obj in records:
        if not isinstance(obj, dict):
            continue
        kata = _clean_text(obj.get("kata"))
        kata_norm = normalize_key(kata)
        if not kata or not kata_norm:
            continue

        parsed_senses = parse_kbbi_v6_makna(
            obj.get("makna") or [],
            obj.get("contoh") or [],
            kata,
        )
        if not parsed_senses:
            continue

        ipa = _clean_text(obj.get("pelafalan")) or None
        etymology = _clean_text(obj.get("etimologi")) or None
        entry_id = upsert_entry(conn, kata, "id", ipa, etymology, "kbbi_v6")

        for sense_info in parsed_senses:
            add_sense(
                conn,
                entry_id,
                sense_info["pos"],
                "id",
                sense_info["definition"],
                examples=sense_info["examples"],
                tags=sense_info["tags"],
                headword_norm=kata_norm,
                source="kbbi_v6",
            )

        for form_key in ("turunan", "varian"):
            for raw_form in obj.get(form_key) or []:
                form_val = _clean_text(str(raw_form))
                form_norm = normalize_key(form_val)
                if not form_norm or form_norm == kata_norm:
                    continue
                add_form(conn, entry_id, form_val, form_key)

        if not kata_norm.startswith("-") and not kata_norm.endswith("-"):
            conn.execute(
                "INSERT OR IGNORE INTO spell_lexicon (word_norm, lang, is_root) VALUES (?, 'id', 0)",
                (kata_norm,),
            )
        for raw_gk in obj.get("gabungan_kata") or []:
            gk_norm = normalize_key(_clean_text(str(raw_gk)))
            if gk_norm and not gk_norm.startswith("-") and not gk_norm.endswith("-"):
                conn.execute(
                    "INSERT OR IGNORE INTO spell_lexicon (word_norm, lang, is_root) VALUES (?, 'id', 0)",
                    (gk_norm,),
                )

        ingested += 1
        if ingested % 25000 == 0:
            conn.commit()


def compute_counts(conn: sqlite3.Connection) -> dict[str, int]:
    entries_en = conn.execute("SELECT COUNT(*) FROM entries WHERE lang = 'en'").fetchone()[0]
    entries_id = conn.execute("SELECT COUNT(*) FROM entries WHERE lang = 'id'").fetchone()[0]
    senses_total = conn.execute("SELECT COUNT(*) FROM senses").fetchone()[0]
    senses_en = conn.execute("SELECT COUNT(*) FROM senses WHERE target_lang = 'en'").fetchone()[0]
    senses_id = conn.execute("SELECT COUNT(*) FROM senses WHERE target_lang = 'id'").fetchone()[0]
    senses_id_mono = conn.execute(
        """
        SELECT COUNT(*)
        FROM senses s
        JOIN entries e ON e.id = s.entry_id
        WHERE e.lang = 'id' AND s.target_lang = 'id'
        """
    ).fetchone()[0]
    senses_kbbi_v6 = conn.execute(
        "SELECT COUNT(*) FROM senses WHERE source = 'kbbi_v6'"
    ).fetchone()[0]
    forms_count = conn.execute("SELECT COUNT(*) FROM forms").fetchone()[0]
    phrases_count = conn.execute("SELECT COUNT(*) FROM phrases").fetchone()[0]
    spell_count = conn.execute("SELECT COUNT(*) FROM spell_lexicon").fetchone()[0]
    spell_roots = conn.execute(
        "SELECT COUNT(*) FROM spell_lexicon WHERE lang = 'id' AND is_root = 1"
    ).fetchone()[0]

    return {
        "entries_total": int(entries_en + entries_id),
        "entries_en": int(entries_en),
        "entries_id": int(entries_id),
        "senses_total": int(senses_total),
        "senses_en": int(senses_en),
        "senses_id": int(senses_id),
        "senses_id_mono": int(senses_id_mono),
        "senses_kbbi_v6": int(senses_kbbi_v6),
        "forms": int(forms_count),
        "phrases": int(phrases_count),
        "spell_lexicon": int(spell_count),
        "spell_lexicon_id_roots": int(spell_roots),
    }


def finalize_db(conn: sqlite3.Connection, schema_meta: dict) -> dict[str, int]:
    """Compact tail senses/etymology, prune orphans, rebuild & optimize FTS5, ANALYZE, and VACUUM."""
    conn.commit()
    # Keep all bilingual (target_lang='id') and Indonesian senses untouched; cap trailing EN->EN senses
    conn.execute(
        """
        DELETE FROM senses
        WHERE id IN (
            SELECT ranked.id
            FROM (
                SELECT s.id,
                       ROW_NUMBER() OVER (PARTITION BY s.entry_id ORDER BY s.sense_order ASC, s.id ASC) AS rn,
                       EXISTS (
                           SELECT 1 FROM senses sb
                           WHERE sb.entry_id = s.entry_id AND sb.target_lang = 'id'
                       ) AS has_id
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.lang = 'en' AND s.target_lang = 'en'
            ) ranked
            WHERE ranked.rn > CASE WHEN ranked.has_id THEN 2 ELSE 3 END
        )
        """
    )
    # Drop verbose etymologies on English-monolingual-only entries; cap remaining long etymologies
    conn.execute(
        """
        UPDATE entries
        SET etymology = NULL
        WHERE lang = 'en'
          AND etymology IS NOT NULL
          AND NOT EXISTS (
              SELECT 1 FROM senses s WHERE s.entry_id = entries.id AND s.target_lang = 'id'
          )
        """
    )
    conn.execute(
        """
        UPDATE entries
        SET etymology = rtrim(substr(etymology, 1, 139)) || '…'
        WHERE etymology IS NOT NULL AND length(etymology) > 140
        """
    )
    conn.execute(
        "DELETE FROM entries WHERE NOT EXISTS (SELECT 1 FROM senses s WHERE s.entry_id = entries.id)"
    )
    conn.execute(
        "DELETE FROM forms WHERE NOT EXISTS (SELECT 1 FROM entries e WHERE e.id = forms.entry_id)"
    )
    conn.commit()
    conn.execute("INSERT INTO entries_fts(entries_fts) VALUES('rebuild')")
    conn.execute("INSERT INTO entries_fts(entries_fts) VALUES('optimize')")
    conn.execute("INSERT INTO phrases_fts(phrases_fts) VALUES('rebuild')")
    conn.execute("INSERT INTO phrases_fts(phrases_fts) VALUES('optimize')")

    counts = compute_counts(conn)
    build_date = str(
        schema_meta.get("build_date")
        or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    )
    meta_rows = [
        ("schema_version", str(schema_meta.get("schema_version", "1"))),
        ("build_date", build_date),
        ("profile", str(schema_meta.get("profile", "fast"))),
        ("counts_json", json.dumps(counts, ensure_ascii=False)),
        ("licenses_summary", str(schema_meta.get("licenses_summary", ""))),
    ]
    conn.executemany(
        "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
        meta_rows,
    )
    conn.commit()
    conn.execute("ANALYZE")
    conn.execute("VACUUM")
    return counts


def ingest_community_packs(packs_dir: Path, conn: sqlite3.Connection) -> None:
    """Ingest curated bilingual community JSONL packs under community-packs/."""
    if not packs_dir.is_dir():
        return
    for pack_path in sorted(packs_dir.glob("*.jsonl")):
        with open(pack_path, "rt", encoding="utf-8", errors="replace") as fh:
            for raw_line in fh:
                line = raw_line.strip()
                if not line:
                    continue
                try:
                    obj = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if not isinstance(obj, dict):
                    continue

                headword = _clean_text(obj.get("headword"))
                headword_norm = normalize_key(headword)
                lang = _clean_text(obj.get("lang")).lower()
                if not headword_norm or lang not in {"en", "id"}:
                    continue

                target_lang = _clean_text(obj.get("target_lang")).lower()
                if target_lang not in {"en", "id"}:
                    target_lang = "id" if lang == "en" else "en"

                pos = _clean_text(obj.get("pos")).lower() or None
                ipa = _clean_text(obj.get("ipa")) or None
                definition = _clean_text(obj.get("definition"))
                id_gloss = _clean_text(obj.get("id_gloss"))
                examples = obj.get("examples") or []
                synonyms = obj.get("synonyms") or []
                antonyms = obj.get("antonyms") or []
                tags = obj.get("tags") or []

                entry_id = upsert_entry(
                    conn, headword, lang, ipa, None, "katabridge_modern"
                )
                if definition:
                    add_sense(
                        conn,
                        entry_id,
                        pos,
                        target_lang,
                        definition,
                        examples=examples,
                        synonyms=synonyms,
                        antonyms=antonyms,
                        tags=tags,
                        headword_norm=headword_norm,
                        source="katabridge_modern",
                    )
                if id_gloss:
                    add_sense(
                        conn,
                        entry_id,
                        pos,
                        "id",
                        id_gloss,
                        examples=examples,
                        tags=tags,
                        headword_norm=headword_norm,
                        source="katabridge_modern",
                    )


def _expected_total_from_headers(headers, status: int) -> int | None:
    if headers is None:
        return None
    content_range = str(headers.get("Content-Range") or "")
    match = _CONTENT_RANGE_TOTAL_RE.search(content_range)
    if match is not None:
        return int(match.group(1))
    if status == 200:
        raw_len = str(headers.get("Content-Length") or "").strip()
        if raw_len.isdigit():
            return int(raw_len)
    return None


def _download_with_resume(url: str, dest_path: Path) -> None:
    if dest_path.is_file() and dest_path.stat().st_size > 0:
        return
    dest_path.parent.mkdir(parents=True, exist_ok=True)
    part_path = dest_path.with_name(dest_path.name + ".part")

    force_fresh = False
    max_attempts = 24
    for attempt in range(max_attempts):
        existing_size = part_path.stat().st_size if part_path.exists() else 0
        headers = {"User-Agent": USER_AGENT}
        if existing_size > 0 and not force_fresh:
            headers["Range"] = f"bytes={existing_size}-"

        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=120) as resp:
                status = getattr(resp, "status", 200)
                expected_total = _expected_total_from_headers(
                    getattr(resp, "headers", None), status
                )
                mode = "ab" if (existing_size > 0 and status == 206 and not force_fresh) else "wb"
                with open(part_path, mode) as out_fh:
                    while True:
                        chunk = resp.read(CHUNK_SIZE)
                        if not chunk:
                            break
                        out_fh.write(chunk)
            current_size = part_path.stat().st_size if part_path.exists() else 0
            if expected_total is not None and current_size < expected_total:
                if attempt + 1 >= max_attempts:
                    raise RuntimeError(
                        f"Incomplete download for {url}: got {current_size} of {expected_total} bytes"
                    )
                force_fresh = False
                time.sleep(1)
                continue
            break
        except urllib.error.HTTPError as exc:
            if exc.code == 416 and not force_fresh:
                content_range = ""
                if exc.headers is not None:
                    content_range = str(exc.headers.get("Content-Range") or "")
                match = _CONTENT_RANGE_TOTAL_RE.search(content_range)
                if (
                    match is not None
                    and part_path.exists()
                    and part_path.stat().st_size == int(match.group(1))
                ):
                    break
                if part_path.exists():
                    part_path.unlink()
                force_fresh = True
                continue
            raise
        except (TimeoutError, http.client.HTTPException, urllib.error.URLError, OSError):
            if attempt + 1 >= max_attempts:
                raise
            force_fresh = False
            time.sleep(2)

    os.replace(part_path, dest_path)


def _load_sources(sources_path: Path, profile: str) -> list[dict]:
    registry = json.loads(sources_path.read_text(encoding="utf-8"))
    return [
        src for src in registry.get("sources", []) if profile in (src.get("profiles") or [])
    ]


def _resolve_source_files(
    sources: list[dict],
    raw_dir: Path,
    fixtures_dir: Path | None,
) -> dict[str, Path | list[Path]]:
    base_dir = fixtures_dir if fixtures_dir is not None else raw_dir
    resolved: dict[str, Path | list[Path]] = {}

    for src in sources:
        src_id = src["id"]
        if "files" in src:
            file_paths: list[Path] = []
            for file_spec in src["files"]:
                target = base_dir / file_spec["local_path"]
                if fixtures_dir is not None and not target.exists():
                    alt = fixtures_dir / file_spec["name"]
                    if alt.exists():
                        target = alt
                if fixtures_dir is None:
                    _download_with_resume(file_spec["url"], target)
                file_paths.append(target)
            resolved[src_id] = file_paths
        else:
            local_rel = src.get("local_path") or src["filename"]
            target = base_dir / local_rel
            if fixtures_dir is None and src.get("url"):
                _download_with_resume(src["url"], target)
            resolved[src_id] = target

    return resolved


def _open_text_auto(path: Path) -> Iterator[str]:
    if path.suffix == ".gz":
        with gzip.open(path, "rt", encoding="utf-8", errors="replace") as fh:
            for line in fh:
                yield line
    else:
        with open(path, "rt", encoding="utf-8", errors="replace") as fh:
            for line in fh:
                yield line


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        while True:
            chunk = fh.read(CHUNK_SIZE)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def _atomic_copy(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    tmp = dst.with_name(f"{dst.name}.{os.getpid()}.tmp")
    shutil.copy2(src, tmp)
    os.replace(tmp, dst)


def _atomic_write_text(dst: Path, content: str) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    tmp = dst.with_name(f"{dst.name}.{os.getpid()}.tmp")
    tmp.write_text(content, encoding="utf-8")
    os.replace(tmp, dst)


def run_build(args: argparse.Namespace) -> int:
    profile = args.profile
    raw_dir = Path(args.raw_dir)
    work_dir = Path(args.work_dir)
    out_path = Path(args.out)
    manifest_path = Path(args.manifest)
    sync_path = Path(args.sync_resource) if args.sync_resource else None
    fixtures_dir = Path(args.fixtures_dir) if args.fixtures_dir else None

    no_kbbi = bool(getattr(args, "no_kbbi", False))
    sources = _load_sources(DEFAULT_SOURCES_PATH, profile)
    if no_kbbi:
        sources = [src for src in sources if src.get("id") != "kbbi_v6"]
    resolved_files = _resolve_source_files(sources, raw_dir, fixtures_dir)

    work_dir.mkdir(parents=True, exist_ok=True)
    staging_db = work_dir / "build.db"
    if staging_db.exists():
        staging_db.unlink()

    schema_sql = DEFAULT_SCHEMA_PATH.read_text(encoding="utf-8")
    conn = sqlite3.connect(staging_db)
    try:
        conn.execute("PRAGMA journal_mode = MEMORY")
        conn.execute("PRAGMA synchronous = OFF")
        conn.execute("PRAGMA temp_store = MEMORY")
        conn.execute("PRAGMA cache_size = -65536")
        conn.executescript(schema_sql)

        # 1. Wordlists and Sastrawi roots first so we also have core_en_set
        en_words_path = resolved_files["outparse_en"]
        id_words_path = resolved_files["wikidepia_id"]
        sastrawi_path = resolved_files["sastrawi_roots"]

        core_en_set = {
            normalize_key(line)
            for line in _open_text_auto(en_words_path)
            if line.strip() and not line.lstrip().startswith("#")
        }
        core_en_set.discard("")

        ingest_wordlists_and_roots(
            _open_text_auto(sastrawi_path),
            _open_text_auto(id_words_path),
            _open_text_auto(en_words_path),
            conn,
        )
        conn.commit()

        # 2. KBBI v6 (runs FIRST so KBBI VI senses take lowest sense_order for target_lang='id')
        if not no_kbbi and "kbbi_v6" in resolved_files:
            kbbi_path = Path(resolved_files["kbbi_v6"])
            if kbbi_path.is_file():
                ingest_kbbi_v6(kbbi_path, conn)
                conn.commit()

        # 3. idwiktionary
        if "idwiktionary" in resolved_files:
            ingest_idwiktionary(_open_text_auto(resolved_files["idwiktionary"]), conn)
            conn.commit()

        # 3. Wordnet Bahasa + Indonesian definitions + Princeton WordNet 3.0
        wn_msa_path = resolved_files["wordnet_bahasa"]
        wn_ind_def_path = resolved_files["wordnet_id_def"]
        wn_en_paths = resolved_files["wordnet_en_30"]
        en_iters = [_open_text_auto(p) for p in wn_en_paths]
        ingest_wordnet_30_and_bahasa(
            _open_text_auto(wn_msa_path),
            _open_text_auto(wn_ind_def_path),
            en_iters,
            conn,
        )
        conn.commit()

        # 4. Optional full-profile streamed enwiktionary
        if "enwiktionary" in resolved_files:
            ingest_enwiktionary_stream(
                _open_text_auto(resolved_files["enwiktionary"]),
                core_en_set,
                conn,
            )
            conn.commit()

        # 5. Curated community packs (both fast & full profiles)
        packs_dir = Path(getattr(args, "packs_dir", WORKSPACE_ROOT / "community-packs"))
        ingest_community_packs(packs_dir, conn)
        conn.commit()

        build_date = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        licenses_summary = ", ".join(
            _dedup_strings(src.get("license", "") for src in sources)
        )
        counts = finalize_db(
            conn,
            {
                "schema_version": "1",
                "build_date": build_date,
                "profile": profile,
                "licenses_summary": licenses_summary,
            },
        )
        integrity = conn.execute("PRAGMA integrity_check").fetchone()[0]
        if str(integrity).lower() != "ok":
            raise RuntimeError(f"PRAGMA integrity_check failed: {integrity}")
    finally:
        conn.close()

    sha256 = _sha256_file(staging_db)
    db_size_bytes = staging_db.stat().st_size

    _atomic_copy(staging_db, out_path)
    if sync_path is not None:
        _atomic_copy(staging_db, sync_path)
    staging_db.unlink(missing_ok=True)

    manifest = {
        "schema_version": "1",
        "build_date": build_date,
        "profile": profile,
        "sha256": sha256,
        "db_size_bytes": db_size_bytes,
        "counts": counts,
        "licenses_summary": licenses_summary,
        "sources": [
            {
                "id": src["id"],
                "name": src.get("name", src["id"]),
                "license": src["license"],
                "url": src.get("url") or src.get("base_url"),
                "profiles": src["profiles"],
            }
            for src in sources
        ],
    }
    _atomic_write_text(manifest_path, json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")
    return 0


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Build KataBridge core SQLite database from open-source lexical datasets."
    )
    parser.add_argument(
        "--profile",
        choices=("fast", "full"),
        default="fast",
        help="Dataset profile ('fast' excludes 2.9GB enwiktionary; 'full' includes all 8 sources).",
    )
    parser.add_argument(
        "--raw-dir",
        default=str(WORKSPACE_ROOT / "inputs" / "raw"),
        help="Directory for downloaded raw datasets.",
    )
    parser.add_argument(
        "--work-dir",
        default=str(WORKSPACE_ROOT / "working" / "staging"),
        help="Staging directory for intermediate build.db.",
    )
    parser.add_argument(
        "--out",
        default=str(WORKSPACE_ROOT / "outputs" / "katabridge-core.db"),
        help="Output path for compiled katabridge-core.db.",
    )
    parser.add_argument(
        "--manifest",
        default=str(WORKSPACE_ROOT / "outputs" / "manifest.json"),
        help="Output path for manifest.json.",
    )
    parser.add_argument(
        "--sync-resource",
        default=str(WORKSPACE_ROOT / "src-tauri" / "resources" / "katabridge-core.db"),
        help="Resource sync path (empty string to skip).",
    )
    parser.add_argument(
        "--fixtures-dir",
        default=None,
        help="Optional local fixtures directory; skips network downloads when provided.",
    )
    parser.add_argument(
        "--packs-dir",
        default=str(WORKSPACE_ROOT / "community-packs"),
        help="Directory containing curated community *.jsonl vocabulary packs.",
    )
    parser.add_argument(
        "--no-kbbi",
        action="store_true",
        default=False,
        help="Exclude KBBI v6 reference corpus for an OSI/CC-BY-SA-only build.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_arg_parser()
    args = parser.parse_args(argv)
    return run_build(args)


if __name__ == "__main__":
    raise SystemExit(main())
