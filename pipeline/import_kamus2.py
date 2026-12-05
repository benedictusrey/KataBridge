#!/usr/bin/env python3
"""Clean-room Kamus2 UCL NRV2E_8 decoder and sanitizer."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from pathlib import Path
import struct
import sys
import unicodedata

MAX_DECOMPRESS_BYTES = 16 * 1024 * 1024
KAMUS2_MAGIC_EN_ID = 0x412661FC
KAMUS2_MAGIC_PR = 0x41265CEE

POS_MAP = {
    "kb.": "noun",
    "kkt.": "transitive verb",
    "kki.": "intransitive verb",
    "kk.": "adverb",
    "ks.": "adjective",
    "kg.": "pronoun",
    "kseru.": "interjection",
    "kdt.": "conjunction",
    "kp.": "preposition",
}

POS_TOKENS = ("kseru.", "kkt.", "kki.", "kdt.", "kb.", "kk.", "ks.", "kg.", "kp.")

ACCENT_EXTRA_MAP = str.maketrans(
    {
        "ø": "o",
        "Ø": "o",
        "ð": "d",
        "Ð": "d",
        "þ": "th",
        "Þ": "th",
        "ß": "ss",
        "æ": "ae",
        "Æ": "ae",
        "œ": "oe",
        "Œ": "oe",
    }
)


@dataclass(frozen=True)
class ParsedSense:
    pos: str | None
    definition: str


@dataclass(frozen=True)
class SanitizedEntry:
    headword: str
    headword_norm: str
    senses: list[ParsedSense]


@dataclass
class ImportStats:
    raw_count: int = 0
    kept_count: int = 0
    dropped_self_ref: int = 0
    dropped_empty: int = 0
    merged_dups: int = 0


def ucl_nrv2e_8_decompress(src: bytes, max_out: int) -> bytes:
    """Decompress a single UCL NRV2E_8 compressed stream, capped at 16 MiB."""
    cap = min(max_out, MAX_DECOMPRESS_BYTES)
    src_len = len(src)
    dst = bytearray()
    ip = 0
    bb = 0
    bc = 0
    last_m_off = 1

    def getbit() -> int:
        nonlocal ip, bb, bc
        if bc == 0:
            if ip >= src_len:
                raise ValueError("ucl nrv2e: unexpected end of input")
            bb = src[ip]
            ip += 1
            bc = 8
        bc -= 1
        bit = (bb >> 7) & 1
        bb = (bb << 1) & 0xFF
        return bit

    while True:
        while getbit() == 1:
            if ip >= src_len:
                raise ValueError("ucl nrv2e: unexpected end of input in literal")
            if len(dst) >= cap:
                raise ValueError("ucl nrv2e: output exceeds max_out")
            dst.append(src[ip])
            ip += 1

        m_off = 1
        while True:
            m_off = m_off * 2 + getbit()
            if m_off > 0x01000002:
                raise ValueError("ucl nrv2e: match offset overflow")
            if getbit() == 1:
                break
            m_off = (m_off - 1) * 2 + getbit()
            if m_off > 0x01000002:
                raise ValueError("ucl nrv2e: match offset overflow")

        if m_off == 2:
            m_off = last_m_off
            m_len = getbit()
        else:
            if ip >= src_len:
                raise ValueError("ucl nrv2e: unexpected end of input in offset")
            m_off = (m_off - 3) * 256 + src[ip]
            ip += 1
            if m_off == 0xFFFFFFFF:
                break
            m_len = (m_off ^ 1) & 1
            m_off = (m_off >> 1) + 1
            last_m_off = m_off

        if m_len != 0:
            m_len = 1 + getbit()
        elif getbit() != 0:
            m_len = 3 + getbit()
        else:
            m_len = 1
            while True:
                m_len = m_len * 2 + getbit()
                if m_len > cap:
                    raise ValueError("ucl nrv2e: match length exceeds max_out")
                if getbit() == 1:
                    break
            m_len += 3

        if m_off > 0x500:
            m_len += 1
        m_len += 1

        dst_len = len(dst)
        if m_off <= 0 or m_off > dst_len:
            raise ValueError("ucl nrv2e: match offset out of bounds")
        if dst_len + m_len > cap:
            raise ValueError("ucl nrv2e: output exceeds max_out")
        for _ in range(m_len):
            dst.append(dst[-m_off])

    return bytes(dst)


def _decode_section(section: bytes) -> bytes:
    if len(section) < 4:
        raise ValueError("kamus2: section shorter than 4 bytes")
    (total_uncompressed_len,) = struct.unpack_from("<I", section, 0)
    if total_uncompressed_len > MAX_DECOMPRESS_BYTES:
        raise ValueError(
            f"kamus2: section uncompressed length {total_uncompressed_len} exceeds 16 MiB cap"
        )
    pos = 4
    sec_len = len(section)
    if pos == sec_len and total_uncompressed_len > 0:
        raise ValueError("kamus2: section has no compressed chunks")

    chunks: list[bytes] = []
    out_len = 0
    while pos < sec_len:
        if pos + 4 > sec_len:
            raise ValueError("kamus2: truncated chunk header")
        (chunk_len,) = struct.unpack_from("<I", section, pos)
        pos += 4
        if chunk_len == 0:
            raise ValueError("kamus2: zero-length compressed chunk")
        if pos + chunk_len > sec_len:
            raise ValueError("kamus2: compressed chunk extends past section end")
        remaining = total_uncompressed_len - out_len
        if remaining < 0:
            raise ValueError("kamus2: decompressed output exceeded header length")
        decompressed = ucl_nrv2e_8_decompress(section[pos : pos + chunk_len], remaining)
        chunks.append(decompressed)
        out_len += len(decompressed)
        pos += chunk_len

    if out_len != total_uncompressed_len:
        raise ValueError(
            f"kamus2: decompressed length mismatch: expected {total_uncompressed_len}, got {out_len}"
        )
    return b"".join(chunks)


def _decode_latin1_repaired_utf8(raw: bytes) -> str:
    out: list[str] = []
    i = 0
    n = len(raw)
    while i < n:
        b = raw[i]
        if b < 0x80:
            out.append(chr(b))
            i += 1
            continue
        if 0xC2 <= b <= 0xDF:
            seq_len = 2
        elif 0xE0 <= b <= 0xEF:
            seq_len = 3
        elif 0xF0 <= b <= 0xF4:
            seq_len = 4
        else:
            seq_len = 0

        if seq_len > 0 and i + seq_len <= n:
            try:
                out.append(raw[i : i + seq_len].decode("utf-8", errors="strict"))
                i += seq_len
                continue
            except UnicodeDecodeError:
                pass
        out.append(chr(b))
        i += 1
    return "".join(out)


def decode_kamus2_dat(data: bytes) -> list[tuple[str, str]]:
    """Decode a Kamus2 .dat file into raw (headword, definition) line pairs."""
    if len(data) < 16:
        raise ValueError("kamus2: file shorter than 16-byte footer")
    part1_len, part2_len, reserved, magic = struct.unpack_from("<4I", data, len(data) - 16)
    if reserved != 0:
        raise ValueError(f"kamus2: non-zero reserved field {reserved}")
    if magic not in (KAMUS2_MAGIC_EN_ID, KAMUS2_MAGIC_PR):
        raise ValueError(f"kamus2: invalid magic 0x{magic:08x}")
    if part1_len < 4 or part2_len < 4:
        raise ValueError("kamus2: section length smaller than 4-byte header")
    if part1_len + part2_len + 16 > len(data):
        raise ValueError("kamus2: section lengths exceed file size")

    part1_bytes = _decode_section(data[:part1_len])
    part2_bytes = _decode_section(data[part1_len : part1_len + part2_len])

    lines1 = [_decode_latin1_repaired_utf8(line) for line in part1_bytes.split(b"\r\n")]
    lines2 = [_decode_latin1_repaired_utf8(line) for line in part2_bytes.split(b"\r\n")]
    if len(lines1) != len(lines2):
        raise ValueError(
            f"kamus2: line count mismatch between part1 ({len(lines1)}) and part2 ({len(lines2)})"
        )
    return list(zip(lines1, lines2))


def _repair_latin1_artifacts(s: str) -> str:
    out: list[str] = []
    run = bytearray()

    def flush() -> None:
        if run:
            repaired = _decode_latin1_repaired_utf8(bytes(run)).replace("\u00A0", " ")
            out.append(repaired)
            run.clear()

    for ch in s:
        code = ord(ch)
        if code <= 0xFF:
            run.append(code)
        else:
            flush()
            out.append(ch)
    flush()
    return "".join(out)


def normalize_kamus2_key(s: str) -> str:
    repaired = _repair_latin1_artifacts(s)
    translated = repaired.translate(ACCENT_EXTRA_MAP)
    decomposed = unicodedata.normalize("NFD", translated)
    stripped = "".join(ch for ch in decomposed if unicodedata.category(ch) != "Mn")
    return " ".join(stripped.lower().split())


def expand_kamus2_pos(token: str) -> str | None:
    return POS_MAP.get(token.strip().lower())


def _match_pos_prefix(s: str) -> tuple[str, int] | None:
    low = s.lower()
    for tok in POS_TOKENS:
        if low.startswith(tok):
            rest = s[len(tok) :]
            if not rest or rest[0].isspace():
                ws_len = len(rest) - len(rest.lstrip())
                return POS_MAP[tok], len(tok) + ws_len
    return None


def _match_sense_number_prefix(s: str) -> int | None:
    d_len = 0
    while d_len < len(s) and d_len < 2 and "0" <= s[d_len] <= "9":
        d_len += 1
    if d_len == 0:
        return None
    num = int(s[:d_len])
    if num == 0:
        return None
    after = s[d_len:]
    if after.startswith(".") or after.startswith(")"):
        after_punct = after[1:]
        if after_punct and after_punct[0].isspace():
            ws_len = len(after_punct) - len(after_punct.lstrip())
            return d_len + 1 + ws_len
        return None
    if num <= 25 and after and after[0].isspace():
        trimmed = after.lstrip()
        if trimmed and (trimmed[0].isalpha() or trimmed[0] == "("):
            ws_len = len(after) - len(trimmed)
            return d_len + ws_len
    return None


def _split_definition_senses(definition: str) -> list[ParsedSense]:
    senses: list[ParsedSense] = []
    current_pos: str | None = None
    buf: list[str] = []
    i = 0
    n = len(definition)
    at_word_start = True
    at_sense_boundary = True

    def flush(strip_sep: bool) -> None:
        text = "".join(buf).strip()
        if strip_sep:
            text = text.rstrip(".;").strip()
        if text:
            senses.append(ParsedSense(pos=current_pos, definition=text))
        buf.clear()

    while i < n:
        rest = definition[i:]
        if at_word_start:
            pos_match = _match_pos_prefix(rest)
            if pos_match is not None:
                expanded, consumed = pos_match
                flush(strip_sep=True)
                current_pos = expanded
                i += consumed
                at_word_start = True
                at_sense_boundary = True
                continue
            if at_sense_boundary:
                num_consumed = _match_sense_number_prefix(rest)
                if num_consumed is not None:
                    flush(strip_sep=True)
                    i += num_consumed
                    at_word_start = True
                    at_sense_boundary = True
                    continue

        ch = definition[i]
        buf.append(ch)
        i += 1
        if ch.isspace():
            trimmed = "".join(buf).rstrip()
            at_sense_boundary = trimmed.endswith(".") or trimmed.endswith(";")
            at_word_start = True
        else:
            at_word_start = False
            at_sense_boundary = False

    flush(strip_sep=False)
    return senses


def sanitize_kamus2_pairs(
    pairs: list[tuple[str, str]],
    lang: str = "en",
) -> tuple[list[SanitizedEntry], ImportStats]:
    _ = lang
    stats = ImportStats(raw_count=len(pairs))
    entries: list[SanitizedEntry] = []
    index_by_key: dict[str, int] = {}

    for raw_headword, raw_def in pairs:
        headword = _repair_latin1_artifacts(raw_headword).strip()
        definition = _repair_latin1_artifacts(raw_def).strip()

        if not headword or not definition:
            stats.dropped_empty += 1
            continue
        if headword.isascii() and definition.isascii():
            if headword.lower() == definition.lower():
                stats.dropped_self_ref += 1
                continue
        else:
            # Match Rust eq_ignore_ascii_case semantics
            if len(headword) == len(definition) and all(
                (a.lower() == b.lower() if a.isascii() and b.isascii() else a == b)
                for a, b in zip(headword, definition)
            ):
                stats.dropped_self_ref += 1
                continue

        senses = _split_definition_senses(definition)
        if not senses:
            stats.dropped_empty += 1
            continue

        dedup_key = headword.lower()
        existing_idx = index_by_key.get(dedup_key)
        if existing_idx is not None:
            stats.merged_dups += 1
            existing = entries[existing_idx]
            for sense in senses:
                if sense not in existing.senses:
                    existing.senses.append(sense)
        else:
            index_by_key[dedup_key] = len(entries)
            entries.append(
                SanitizedEntry(
                    headword=headword,
                    headword_norm=normalize_kamus2_key(headword),
                    senses=senses,
                )
            )

    stats.kept_count = len(entries)
    return entries, stats


def parse_kamus2_user_file(text: str) -> list[tuple[str, str]]:
    out: list[tuple[str, str]] = []
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") or line.startswith(";"):
            continue
        if "=" in line:
            left, right = line.split("=", 1)
            word = left.strip()
            translation = right.strip()
            if word and translation:
                out.append((word, translation))
    return out


def verify_kamus2_dir(kamus2_dir: Path) -> int:
    targets = [
        ("DataEn.dat", "en"),
        ("DataId.dat", "id"),
        ("DataPr.dat", "pr"),
    ]
    exit_code = 0
    for filename, lang in targets:
        path = kamus2_dir / filename
        if not path.is_file():
            print(f"{filename}: MISSING ({path})", file=sys.stderr)
            exit_code = 1
            continue
        raw_bytes = path.read_bytes()
        pairs = decode_kamus2_dat(raw_bytes)
        entries, stats = sanitize_kamus2_pairs(pairs, lang)
        total_senses = sum(len(e.senses) for e in entries)
        print(
            f"{filename}: raw={stats.raw_count} kept={stats.kept_count} "
            f"dropped_self_ref={stats.dropped_self_ref} dropped_empty={stats.dropped_empty} "
            f"merged_dups={stats.merged_dups} senses={total_senses}"
        )
    return exit_code


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Clean-room Kamus2 .dat decoder and sanitizer")
    parser.add_argument(
        "--verify",
        type=Path,
        metavar="KAMUS2_DIR",
        help="Read-only verification of DataEn.dat, DataId.dat, and DataPr.dat",
    )
    args = parser.parse_args(argv)
    if args.verify is not None:
        return verify_kamus2_dir(args.verify)
    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
