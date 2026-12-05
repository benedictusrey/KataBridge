#!/usr/bin/env python3
"""Reproducible stdlib-only ETL pipeline for DictIDEN core SQLite database."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import sys
from typing import Iterable, Iterator
import unicodedata
import urllib.error
import urllib.request

PIPELINE_DIR = Path(__file__).resolve().parent
WORKSPACE_ROOT = PIPELINE_DIR.parent
DEFAULT_SOURCES_PATH = PIPELINE_DIR / "sources.json"
DEFAULT_SCHEMA_PATH = PIPELINE_DIR / "schema.sql"
USER_AGENT = "DictIDEN-ETL/1.0"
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
) -> int | None:
    """Insert a deduplicated sense for (entry_id, target_lang, definition)."""
    def_clean = _clean_text(definition)
    if not def_clean:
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
    examples_list = _dedup_strings(examples)
    synonyms_list = _dedup_strings(synonyms)
    antonyms_list = _dedup_strings(antonyms)
    tags_list = _dedup_strings(tags)

    cur = conn.execute(
        """
        INSERT INTO senses (
            entry_id, sense_order, pos, target_lang, definition,
            examples_json, synonyms_json, antonyms_json, tags_json
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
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
    exists = conn.execute(
        "SELECT 1 FROM forms WHERE form_norm = ? AND entry_id = ? LIMIT 1",
        (form_norm, entry_id),
    ).fetchone()
    if exists is not None:
        return
    label_clean = _clean_text(form_label) or None
    conn.execute(
        "INSERT INTO forms (form_norm, entry_id, form_label) VALUES (?, ?, ?)",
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


def _extract_examples(sense: dict) -> list[str]:
    out: list[str] = []
    for ex in sense.get("examples") or []:
        if isinstance(ex, str):
            cleaned = _clean_text(ex)
            if cleaned:
                out.append(cleaned)
        elif isinstance(ex, dict):
            text = _clean_text(ex.get("text"))
            tr = _clean_text(ex.get("translation") or ex.get("english"))
            if text and tr:
                out.append(f"{text} — {tr}")
            elif text:
                out.append(text)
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


def _ingest_kaikki_forms(conn: sqlite3.Connection, entry_id: int, headword_norm: str, obj: dict) -> None:
    for form_item in obj.get("forms") or []:
        if isinstance(form_item, dict):
            form_val = _clean_text(form_item.get("form"))
            tags = [str(t).strip() for t in (form_item.get("tags") or []) if str(t).strip()]
            # Skip Kaikki structural/table headers or self-references
            if not form_val or "table-tags" in tags or "inflection-template" in tags:
                continue
            if normalize_key(form_val) == headword_norm:
                continue
            label = ", ".join(tags) if tags else None
            add_form(conn, entry_id, form_val, label)
        elif isinstance(form_item, str):
            form_val = _clean_text(form_item)
            if form_val and normalize_key(form_val) != headword_norm:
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
            )

        for tr in _iter_translations(obj):
            tr_word = _clean_text(tr.get("word"))
            if not tr_word:
                continue
            if entry_lang == "id" and _is_en_translation(tr):
                add_sense(conn, entry_id, pos, "en", tr_word)
                add_phrase(conn, word, tr_word, "idwiktionary")
            elif entry_lang == "en" and _is_id_translation(tr):
                add_sense(conn, entry_id, pos, "id", tr_word)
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


def ingest_enwiktionary_stream(
    jsonl_iter: Iterable[str],
    core_en_set: set[str],
    conn: sqlite3.Connection,
) -> None:
    """Stream-ingest Kaikki English Wiktionary JSONL lines without materializing in memory."""
    for raw_line in jsonl_iter:
        line = raw_line.strip()
        if not line:
            continue
        try:
            obj = json.loads(line)
        except json.JSONDecodeError:
            continue

        word = _clean_text(obj.get("word"))
        word_norm = normalize_key(word)
        if not word_norm:
            continue

        lang_code = _clean_text(obj.get("lang_code")).lower()
        if lang_code not in {"id", "en"}:
            continue

        ipa = _extract_ipa(obj)
        etymology = _clean_text(obj.get("etymology_text")) or None
        pos = _clean_text(obj.get("pos")).lower() or None
        entry_syns = _extract_word_list(obj.get("synonyms"))
        entry_ants = _extract_word_list(obj.get("antonyms"))

        if lang_code == "id":
            entry_id = upsert_entry(conn, word, "id", ipa, etymology, "enwiktionary")
            for sense in obj.get("senses") or []:
                if not isinstance(sense, dict):
                    continue
                gloss = _extract_gloss(sense)
                if not gloss:
                    continue
                add_sense(
                    conn,
                    entry_id,
                    pos,
                    "en",
                    gloss,
                    examples=_extract_examples(sense),
                    synonyms=_extract_word_list(sense.get("synonyms")) + entry_syns,
                    antonyms=_extract_word_list(sense.get("antonyms")) + entry_ants,
                    tags=_extract_tags(sense, obj),
                )
            for tr in _iter_translations(obj):
                tr_word = _clean_text(tr.get("word"))
                if tr_word and _is_en_translation(tr):
                    add_sense(conn, entry_id, pos, "en", tr_word)
                    add_phrase(conn, word, tr_word, "enwiktionary")
            _ingest_kaikki_forms(conn, entry_id, word_norm, obj)
            continue

        # lang_code == "en"
        id_translations = [
            _clean_text(tr.get("word"))
            for tr in _iter_translations(obj)
            if _is_id_translation(tr) and _clean_text(tr.get("word"))
        ]
        if not (id_translations or word_norm in core_en_set or _has_modern_tag_or_topic(obj)):
            continue

        entry_id = upsert_entry(conn, word, "en", ipa, etymology, "enwiktionary")
        for tr_word in _dedup_strings(id_translations):
            add_sense(conn, entry_id, pos, "id", tr_word)
            add_phrase(conn, tr_word, word, "enwiktionary")

        for sense in obj.get("senses") or []:
            if not isinstance(sense, dict):
                continue
            gloss = _extract_gloss(sense)
            if not gloss:
                continue
            add_sense(
                conn,
                entry_id,
                pos,
                "en",
                gloss,
                examples=_extract_examples(sense),
                synonyms=_extract_word_list(sense.get("synonyms")) + entry_syns,
                antonyms=_extract_word_list(sense.get("antonyms")) + entry_ants,
                tags=_extract_tags(sense, obj),
            )
        _ingest_kaikki_forms(conn, entry_id, word_norm, obj)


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
            en_summary = ", ".join(en_lemmas[:5])
            if en_summary and en_def:
                en_target_def = f"{en_summary} — {en_def}"
            else:
                en_target_def = en_def or en_summary
        else:
            en_lemmas = []
            en_def = ""
            en_examples = []
            en_target_def = ""

        for id_lemma in id_lemmas:
            id_norm = normalize_key(id_lemma)
            if not id_norm:
                continue
            siblings = [x for x in id_lemmas if normalize_key(x) != id_norm]
            entry_id = upsert_entry(conn, id_lemma, "id", None, None, "wordnet_bahasa")
            if en_target_def:
                add_sense(
                    conn,
                    entry_id,
                    pos_name,
                    "en",
                    en_target_def,
                    examples=en_examples,
                    synonyms=siblings,
                )
            if id_def:
                add_sense(
                    conn,
                    entry_id,
                    pos_name,
                    "id",
                    id_def,
                    synonyms=siblings,
                )

        if en_info is not None and en_lemmas:
            id_summary = ", ".join(id_lemmas[:6])
            id_target_def = f"{id_summary} — {id_def}" if id_def else id_summary
            for en_lemma in en_lemmas:
                en_norm = normalize_key(en_lemma)
                if not en_norm:
                    continue
                en_siblings = [x for x in en_lemmas if normalize_key(x) != en_norm]
                en_entry_id = upsert_entry(conn, en_lemma, "en", None, None, "wordnet_en_30")
                if id_target_def:
                    add_sense(
                        conn,
                        en_entry_id,
                        pos_name,
                        "id",
                        id_target_def,
                        synonyms=en_siblings,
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
        "forms": int(forms_count),
        "phrases": int(phrases_count),
        "spell_lexicon": int(spell_count),
        "spell_lexicon_id_roots": int(spell_roots),
    }


def finalize_db(conn: sqlite3.Connection, schema_meta: dict) -> dict[str, int]:
    """Rebuild FTS5 indexes, write meta keys, ANALYZE, and VACUUM."""
    conn.commit()
    conn.execute("INSERT INTO entries_fts(entries_fts) VALUES('rebuild')")
    conn.execute("INSERT INTO phrases_fts(phrases_fts) VALUES('rebuild')")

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


def _download_with_resume(url: str, dest_path: Path) -> None:
    if dest_path.is_file() and dest_path.stat().st_size > 0:
        return
    dest_path.parent.mkdir(parents=True, exist_ok=True)
    part_path = dest_path.with_name(dest_path.name + ".part")

    existing_size = part_path.stat().st_size if part_path.exists() else 0
    headers = {"User-Agent": USER_AGENT}
    if existing_size > 0:
        headers["Range"] = f"bytes={existing_size}-"

    req = urllib.request.Request(url, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=120) as resp:
            status = getattr(resp, "status", 200)
            mode = "ab" if (existing_size > 0 and status == 206) else "wb"
            with open(part_path, mode) as out_fh:
                while True:
                    chunk = resp.read(CHUNK_SIZE)
                    if not chunk:
                        break
                    out_fh.write(chunk)
    except urllib.error.HTTPError as exc:
        if exc.code == 416 and part_path.exists() and part_path.stat().st_size > 0:
            pass
        else:
            raise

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
            target = base_dir / src["local_path"]
            if fixtures_dir is None:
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

    sources = _load_sources(DEFAULT_SOURCES_PATH, profile)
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

        with open(en_words_path, "rt", encoding="utf-8", errors="replace") as fh:
            core_en_set = {
                normalize_key(line)
                for line in fh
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

        # 2. idwiktionary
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
            with gzip.open(
                resolved_files["enwiktionary"], "rt", encoding="utf-8", errors="replace"
            ) as gz_fh:
                ingest_enwiktionary_stream(gz_fh, core_en_set, conn)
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
        description="Build DictIDEN core SQLite database from open-source lexical datasets."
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
        default=str(WORKSPACE_ROOT / "outputs" / "dictiden-core.db"),
        help="Output path for compiled dictiden-core.db.",
    )
    parser.add_argument(
        "--manifest",
        default=str(WORKSPACE_ROOT / "outputs" / "manifest.json"),
        help="Output path for manifest.json.",
    )
    parser.add_argument(
        "--sync-resource",
        default=str(WORKSPACE_ROOT / "src-tauri" / "resources" / "dictiden-core.db"),
        help="Resource sync path (empty string to skip).",
    )
    parser.add_argument(
        "--fixtures-dir",
        default=None,
        help="Optional local fixtures directory; skips network downloads when provided.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_arg_parser()
    args = parser.parse_args(argv)
    return run_build(args)


if __name__ == "__main__":
    raise SystemExit(main())
