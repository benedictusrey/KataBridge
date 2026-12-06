import gzip
import hashlib
import json
import sqlite3
import sys
import unittest
from pathlib import Path

WORKSPACE_ROOT = Path(__file__).resolve().parents[2]
PIPELINE_DIR = WORKSPACE_ROOT / "pipeline"
SCHEMA_PATH = PIPELINE_DIR / "schema.sql"
TEST_TMP_ROOT = WORKSPACE_ROOT / "working" / "test-tmp"

if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

import build_dataset  # noqa: E402


class TestPipeline(unittest.TestCase):
    def setUp(self) -> None:
        TEST_TMP_ROOT.mkdir(parents=True, exist_ok=True)
        self.case_dir = TEST_TMP_ROOT / self._testMethodName
        self._cleanup_dir(self.case_dir)
        self.case_dir.mkdir(parents=True, exist_ok=True)

    def tearDown(self) -> None:
        self._cleanup_dir(self.case_dir)

    @staticmethod
    def _cleanup_dir(path: Path) -> None:
        if not path.exists():
            return
        for child in sorted(path.rglob("*"), reverse=True):
            if child.is_file() or child.is_symlink():
                child.unlink()
            elif child.is_dir():
                child.rmdir()
        path.rmdir()

    def _new_db(self, name: str = "test.db") -> sqlite3.Connection:
        db_path = self.case_dir / name
        conn = sqlite3.connect(db_path)
        conn.executescript(SCHEMA_PATH.read_text(encoding="utf-8"))
        return conn

    def test_normalize_key_folds_diacritics_and_spaces(self) -> None:
        self.assertEqual(build_dataset.normalize_key("  À  la\t"), "a la")
        self.assertEqual(build_dataset.normalize_key("Cafe\u0301   Nusantara\n"), "cafe nusantara")
        self.assertEqual(build_dataset.normalize_key("Makan"), "makan")

    def test_merges_idwiktionary_enwiktionary_and_wn_ind_def(self) -> None:
        conn = self._new_db()
        try:
            idwikt_lines = [
                json.dumps(
                    {
                        "word": "makan",
                        "lang_code": "id",
                        "lang": "Bahasa Indonesia",
                        "pos": "verb",
                        "etymology_text": "From Malay makan.",
                        "sounds": [{"ipa": "/ˈma.kan/"}],
                        "forms": [{"form": "memakan", "tags": ["active"]}],
                        "senses": [
                            {
                                "glosses": ["memasukkan sesuatu ke dalam mulut"],
                                "examples": [{"text": "Saya makan nasi."}],
                                "synonyms": [{"word": "santap"}],
                                "antonyms": [],
                                "tags": [],
                            }
                        ],
                        "translations": [{"lang_code": "en", "word": "eat"}],
                    }
                )
            ]
            enwikt_lines = [
                json.dumps(
                    {
                        "word": "makan",
                        "lang_code": "id",
                        "pos": "verb",
                        "senses": [
                            {
                                "glosses": ["to eat; to consume food"],
                                "examples": [
                                    {
                                        "text": "Saya makan nasi goreng.",
                                        "translation": "I eat fried rice.",
                                    }
                                ],
                            }
                        ],
                    }
                ),
                json.dumps(
                    {
                        "word": "gabut",
                        "lang_code": "id",
                        "pos": "adj",
                        "sounds": [{"ipa": "[ˈɡabʊt̪̚]"}],
                        "senses": [
                            {
                                "glosses": ["bored due to having nothing to do"],
                                "tags": ["colloquial", "slang"],
                                "synonyms": [{"word": "gaji buta"}],
                            }
                        ],
                    }
                ),
                json.dumps(
                    {
                        "word": "doomscroll",
                        "lang_code": "en",
                        "pos": "verb",
                        "sounds": [{"ipa": "/ˈdumˌskɹoʊl/"}],
                        "senses": [
                            {
                                "glosses": ["to continuously scroll through bad news"],
                                "tags": ["neologism", "Internet"],
                            }
                        ],
                    }
                ),
            ]
            wn_msa_lines = ["01168468-v\tI\tY\tmakan\n"]
            wn_ind_def_lines = ["01168468-v\tind:def\tmemasukkan makanan ke mulut\n"]

            build_dataset.ingest_idwiktionary(idwikt_lines, conn)
            build_dataset.ingest_enwiktionary_stream(enwikt_lines, {"doomscroll"}, conn)
            build_dataset.ingest_wordnet_30_and_bahasa(
                wn_msa_lines, wn_ind_def_lines, [], conn
            )

            rows = conn.execute(
                "SELECT id, headword, ipa, etymology FROM entries WHERE headword_norm = 'makan' AND lang = 'id'"
            ).fetchall()
            self.assertEqual(len(rows), 1)
            entry_id, _, ipa, etymology = rows[0]
            self.assertEqual(ipa, "/ˈma.kan/")
            self.assertIn("Malay", etymology)

            senses = conn.execute(
                "SELECT target_lang, definition FROM senses WHERE entry_id = ?",
                (entry_id,),
            ).fetchall()
            target_langs = {row[0] for row in senses}
            self.assertEqual(target_langs, {"en", "id"})
            defs = [row[1] for row in senses]
            self.assertTrue(any("memasukkan sesuatu ke dalam mulut" in d for d in defs))
            self.assertTrue(any("to eat; to consume food" in d for d in defs))
            self.assertTrue(any("memasukkan makanan ke mulut" in d for d in defs))

            forms = conn.execute(
                "SELECT form_norm FROM forms WHERE entry_id = ?", (entry_id,)
            ).fetchall()
            self.assertIn(("memakan",), forms)

            gabut_tags = conn.execute(
                """
                SELECT s.tags_json
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'gabut' AND e.lang = 'id'
                """
            ).fetchall()
            self.assertTrue(gabut_tags)
            tags = json.loads(gabut_tags[0][0])
            self.assertIn("colloquial", tags)
        finally:
            conn.close()

    def test_wordnet_30_alignment_and_quality_filter(self) -> None:
        conn = self._new_db()
        try:
            wn_en_adj = [
                "  1 Copyright notice\n",
                '00001740 00 a 01 able 0 005 ! 00002098 00 | (usually followed by \'to\') having the necessary means or skill; "able to swim"\n',
            ]
            wn_ind_def = ["00001740-a\tind:def\tmempunyai kesanggupan atau keahlian\n"]
            wn_msa = [
                "00001740-a\tI\tY\tmampu\n",
                "00001740-a\tB\tO\tsanggup\n",
                "00001740-a\tM\tY\tboleh_malay_only\n",
                "00001740-a\tI\tL\tlow_quality_lemma\n",
                "00001740-a\tI\tX\tbad_lemma\n",
            ]

            build_dataset.ingest_wordnet_30_and_bahasa(
                wn_msa, wn_ind_def, [wn_en_adj], conn
            )

            id_entries = {
                row[0]
                for row in conn.execute(
                    "SELECT headword_norm FROM entries WHERE lang = 'id'"
                ).fetchall()
            }
            self.assertIn("mampu", id_entries)
            self.assertIn("sanggup", id_entries)
            self.assertNotIn("boleh_malay_only", id_entries)
            self.assertNotIn("low_quality_lemma", id_entries)
            self.assertNotIn("bad_lemma", id_entries)

            mampu_senses = conn.execute(
                """
                SELECT s.target_lang, s.definition, s.synonyms_json
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'mampu' AND e.lang = 'id'
                """
            ).fetchall()
            self.assertIn("en", {s[0] for s in mampu_senses})
            self.assertIn("id", {s[0] for s in mampu_senses})
            self.assertTrue(any("able" in s[1].lower() for s in mampu_senses if s[0] == "en"))
            self.assertTrue(
                any("mempunyai kesanggupan" in s[1] for s in mampu_senses if s[0] == "id")
            )

            en_senses = conn.execute(
                """
                SELECT s.target_lang, s.definition
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'able' AND e.lang = 'en'
                """
            ).fetchall()
            self.assertIn("id", {s[0] for s in en_senses})
            self.assertTrue(any("mampu" in s[1] for s in en_senses if s[0] == "id"))
            self.assertTrue(all("—" not in s[1] for s in mampu_senses))
            self.assertTrue(all("—" not in s[1] for s in en_senses))
        finally:
            conn.close()

    def test_skips_self_referential_senses(self) -> None:
        conn = self._new_db()
        try:
            anzio_id = build_dataset.upsert_entry(conn, "Anzio", "en", None, None, "test")
            res_self = build_dataset.add_sense(conn, anzio_id, "noun", "id", "Anzio")
            res_diacritic = build_dataset.add_sense(conn, anzio_id, "noun", "id", "Anzió")
            res_real = build_dataset.add_sense(
                conn, anzio_id, "noun", "en", "Anzio (port city in Italy)"
            )
            self.assertIsNone(res_self)
            self.assertIsNone(res_diacritic)
            self.assertIsNotNone(res_real)

            wn_en_noun = [
                "08800000 00 n 01 aorta 0 000 | the large trunk artery\n",
            ]
            wn_msa = ["08800000-n\tI\tY\taorta\n"]
            wn_ind_def = ["08800000-n\tind:def\tpembuluh nadi utama\n"]
            build_dataset.ingest_wordnet_30_and_bahasa(
                wn_msa, wn_ind_def, [wn_en_noun], conn
            )

            aorta_en_senses = conn.execute(
                """
                SELECT s.target_lang, s.definition
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'aorta' AND e.lang = 'en'
                """
            ).fetchall()
            self.assertFalse(
                any(build_dataset.normalize_key(d) == "aorta" for _, d in aorta_en_senses)
            )
            self.assertTrue(
                any("pembuluh nadi utama" in d for tl, d in aorta_en_senses if tl == "id")
            )
        finally:
            conn.close()

    def test_enwiktionary_keeps_everyday_and_slang_not_in_outparse_and_links_form_of(self) -> None:
        conn = self._new_db()
        try:
            enwikt_lines = [
                json.dumps(
                    {
                        "word": "went",
                        "lang_code": "en",
                        "pos": "verb",
                        "senses": [
                            {
                                "glosses": ["simple past of go"],
                                "form_of": [{"word": "go"}],
                                "tags": ["form-of", "past"],
                            }
                        ],
                    }
                ),
                json.dumps(
                    {
                        "word": "go",
                        "lang_code": "en",
                        "pos": "verb",
                        "senses": [{"glosses": ["to move from one place to another"]}],
                        "translations": [{"lang_code": "id", "word": "pergi"}],
                    }
                ),
                json.dumps(
                    {
                        "word": "anytime",
                        "lang_code": "en",
                        "pos": "adv",
                        "senses": [{"glosses": ["at any time"]}],
                    }
                ),
                json.dumps(
                    {
                        "word": "hello",
                        "lang_code": "en",
                        "pos": "intj",
                        "senses": [{"glosses": ["a greeting"]}],
                        "translations": [{"lang_code": "id", "word": "halo"}],
                    }
                ),
                json.dumps(
                    {
                        "word": "because",
                        "lang_code": "en",
                        "pos": "conj",
                        "senses": [{"glosses": ["for the reason that"]}],
                    }
                ),
                json.dumps(
                    {
                        "word": "doomscroll",
                        "lang_code": "en",
                        "pos": "verb",
                        "senses": [
                            {
                                "glosses": [f"meaning {i}"],
                                "examples": [
                                    {"text": f"ex {i}a"},
                                    {"text": f"ex {i}b"},
                                    {"text": f"ex {i}c"},
                                ],
                            }
                            for i in range(10)
                        ],
                    }
                ),
                json.dumps(
                    {
                        "word": "Zaphod",
                        "lang_code": "en",
                        "pos": "name",
                        "senses": [{"glosses": ["A fictional name"]}],
                    }
                ),
                json.dumps(
                    {
                        "word": "#",
                        "lang_code": "en",
                        "pos": "symbol",
                        "senses": [{"glosses": ["number sign"]}],
                    }
                ),
                json.dumps(
                    {
                        "word": "gabut",
                        "lang_code": "id",
                        "pos": "adj",
                        "senses": [{"glosses": ["bored"]}],
                    }
                ),
            ]
            # Empty core_en_set: everyday + slang EN words must still be retained!
            build_dataset.ingest_enwiktionary_stream(enwikt_lines, set(), conn)

            en_words = {
                row[0]
                for row in conn.execute(
                    "SELECT headword_norm FROM entries WHERE lang = 'en'"
                ).fetchall()
            }
            for expected in ("anytime", "hello", "because", "doomscroll", "go"):
                self.assertIn(expected, en_words)
            self.assertNotIn("went", en_words)
            self.assertNotIn("zaphod", en_words)
            self.assertNotIn("#", en_words)

            # went -> go form link
            form_rows = conn.execute(
                """
                SELECT e.headword_norm, f.form_label
                FROM forms f
                JOIN entries e ON e.id = f.entry_id
                WHERE f.form_norm = 'went'
                """
            ).fetchall()
            self.assertTrue(any(hw == "go" for hw, _ in form_rows))

            # Gloss cap (<= 8) & example cap (<= 2)
            doom_senses = conn.execute(
                """
                SELECT s.definition, s.examples_json
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'doomscroll' AND e.lang = 'en' AND s.target_lang = 'en'
                """
            ).fetchall()
            self.assertEqual(len(doom_senses), 8)
            for _, ex_json in doom_senses:
                self.assertLessEqual(len(json.loads(ex_json)), 2)

            # Reverse-enriched Indonesian translation 'halo' -> 'hello'
            halo_en = conn.execute(
                """
                SELECT s.definition
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'halo' AND e.lang = 'id' AND s.target_lang = 'en'
                """
            ).fetchall()
            self.assertTrue(any(d == "hello" for (d,) in halo_en))

            # Reverse-enriched short clean EN gloss 'bored' -> 'gabut'
            bored_id = conn.execute(
                """
                SELECT s.definition
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'bored' AND e.lang = 'en' AND s.target_lang = 'id'
                """
            ).fetchall()
            self.assertTrue(any(d == "gabut" for (d,) in bored_id))
        finally:
            conn.close()

    def test_ingests_community_packs_jsonl(self) -> None:
        packs_dir = WORKSPACE_ROOT / "community-packs"
        pack_file = packs_dir / "modern-id-en-slang.jsonl"
        self.assertTrue(pack_file.is_file(), "community-packs/modern-id-en-slang.jsonl must exist")
        non_empty_lines = [
            ln for ln in pack_file.read_text(encoding="utf-8").splitlines() if ln.strip()
        ]
        self.assertGreaterEqual(len(non_empty_lines), 140)

        conn = self._new_db()
        try:
            build_dataset.ingest_community_packs(packs_dir, conn)
            for word, lang in (
                ("daring", "id"),
                ("gabut", "id"),
                ("baper", "id"),
                ("nggak", "id"),
                ("gue", "id"),
                ("doomscroll", "en"),
                ("deepfake", "en"),
                ("anytime", "en"),
                ("burnout", "en"),
            ):
                row = conn.execute(
                    "SELECT id FROM entries WHERE headword_norm = ? AND lang = ?",
                    (word, lang),
                ).fetchone()
                self.assertIsNotNone(row, f"Missing {word!r} ({lang}) from community pack")
                senses = conn.execute(
                    "SELECT target_lang FROM senses WHERE entry_id = ?", (row[0],)
                ).fetchall()
                target_langs = {s[0] for s in senses}
                if lang == "id":
                    self.assertEqual(target_langs, {"en", "id"}, f"{word} missing EN or ID sense")
                else:
                    self.assertIn("id", target_langs, f"{word} missing ID sense")
        finally:
            conn.close()

    def test_download_with_resume_416_handling(self) -> None:
        from email.message import Message
        from io import BytesIO
        from unittest import mock
        import urllib.error

        dest_ok = self.case_dir / "ok.txt"
        part_ok = self.case_dir / "ok.txt.part"
        part_ok.write_bytes(b"12345")
        hdr_ok = Message()
        hdr_ok["Content-Range"] = "bytes */5"
        err_ok = urllib.error.HTTPError("http://example/ok", 416, "Range Not Satisfiable", hdr_ok, None)
        with mock.patch("urllib.request.urlopen", side_effect=err_ok):
            build_dataset._download_with_resume("http://example/ok", dest_ok)
        self.assertEqual(dest_ok.read_bytes(), b"12345")

        dest_bad = self.case_dir / "bad.txt"
        part_bad = self.case_dir / "bad.txt.part"
        part_bad.write_bytes(b"123456789012345")
        hdr_bad = Message()
        hdr_bad["Content-Range"] = "bytes */7"
        err_bad = urllib.error.HTTPError("http://example/bad", 416, "Range Not Satisfiable", hdr_bad, None)

        class _FakeResp:
            status = 200

            def __init__(self, payload: bytes) -> None:
                self._bio = BytesIO(payload)

            def read(self, n: int = -1) -> bytes:
                return self._bio.read(n)

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

        with mock.patch(
            "urllib.request.urlopen", side_effect=[err_bad, _FakeResp(b"fresh77")]
        ):
            build_dataset._download_with_resume("http://example/bad", dest_bad)
        self.assertEqual(dest_bad.read_bytes(), b"fresh77")

    def test_download_with_resume_retries_truncated_stream(self) -> None:
        from email.message import Message
        from io import BytesIO
        from unittest import mock

        dest = self.case_dir / "big.bin"

        class _FakeResp:
            def __init__(self, status: int, payload: bytes, headers: Message) -> None:
                self.status = status
                self._bio = BytesIO(payload)
                self.headers = headers

            def read(self, n: int = -1) -> bytes:
                return self._bio.read(n)

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

        h1 = Message()
        h1["Content-Length"] = "10"
        h2 = Message()
        h2["Content-Range"] = "bytes 4-9/10"

        with mock.patch(
            "urllib.request.urlopen",
            side_effect=[
                _FakeResp(200, b"abcd", h1),
                _FakeResp(206, b"efghij", h2),
            ],
        ):
            build_dataset._download_with_resume("http://example/big", dest)
        self.assertEqual(dest.read_bytes(), b"abcdefghij")


    def test_sastrawi_roots_marked_is_root_1(self) -> None:
        conn = self._new_db()
        try:
            sastrawi_lines = ["mengapa\n", "ajar\n"]
            id_words_lines = ["mengapa\n", "berjalan\n"]
            en_words_lines = ["computer\n"]

            build_dataset.ingest_wordlists_and_roots(
                sastrawi_lines, id_words_lines, en_words_lines, conn
            )

            rows = dict(
                (
                    (word, lang),
                    is_root,
                )
                for word, lang, is_root in conn.execute(
                    "SELECT word_norm, lang, is_root FROM spell_lexicon"
                ).fetchall()
            )
            self.assertEqual(rows[("mengapa", "id")], 1)
            self.assertEqual(rows[("ajar", "id")], 1)
            self.assertEqual(rows[("berjalan", "id")], 0)
            self.assertEqual(rows[("computer", "en")], 1)
        finally:
            conn.close()

    def test_fts5_index_and_manifest_generated(self) -> None:
        fixtures_dir = self.case_dir / "fixtures"
        work_dir = self.case_dir / "staging"
        out_db = self.case_dir / "outputs" / "katabridge-core.db"
        out_manifest = self.case_dir / "outputs" / "manifest.json"
        sync_db = self.case_dir / "resources" / "katabridge-core.db"

        fixtures_dir.mkdir(parents=True, exist_ok=True)
        (fixtures_dir / "en-wordnet-3_0").mkdir(parents=True, exist_ok=True)

        with gzip.open(fixtures_dir / "id-extract.jsonl.gz", "wt", encoding="utf-8") as fh:
            fh.write(
                json.dumps(
                    {
                        "word": "makan",
                        "lang_code": "id",
                        "pos": "verb",
                        "sounds": [{"ipa": "/ˈma.kan/"}],
                        "forms": [{"form": "memakan"}],
                        "senses": [{"glosses": ["memasukkan sesuatu ke dalam mulut"]}],
                        "translations": [{"lang_code": "en", "word": "eat"}],
                    }
                )
                + "\n"
            )
            fh.write(
                json.dumps(
                    {
                        "word": "makan siang",
                        "lang_code": "id",
                        "pos": "noun",
                        "senses": [{"glosses": ["makanan yang dimakan pada tengah hari"]}],
                        "translations": [{"lang_code": "en", "word": "lunch"}],
                    }
                )
                + "\n"
            )

        (fixtures_dir / "wn-msa-all.tab").write_text(
            "00001740-a\tI\tY\tmampu\n", encoding="utf-8"
        )
        (fixtures_dir / "wn-ind-def.tab").write_text(
            "00001740-a\tind:def\tmempunyai kesanggupan\n", encoding="utf-8"
        )
        (fixtures_dir / "en-wordnet-3_0" / "data.adj").write_text(
            '00001740 00 a 01 able 0 000 | having the necessary means; "able to swim"\n',
            encoding="utf-8",
        )
        for empty_name in ("data.noun", "data.verb", "data.adv"):
            (fixtures_dir / "en-wordnet-3_0" / empty_name).write_text("", encoding="utf-8")
        (fixtures_dir / "kata-dasar.txt").write_text("makan\nmengapa\n", encoding="utf-8")
        (fixtures_dir / "wordlist.txt").write_text("makan\nberjalan\n", encoding="utf-8")
        (fixtures_dir / "words.txt").write_text("able\neat\n", encoding="utf-8")

        exit_code = build_dataset.main(
            [
                "--profile",
                "fast",
                "--fixtures-dir",
                str(fixtures_dir),
                "--work-dir",
                str(work_dir),
                "--out",
                str(out_db),
                "--manifest",
                str(out_manifest),
                "--sync-resource",
                str(sync_db),
            ]
        )
        self.assertEqual(exit_code, 0)
        self.assertTrue(out_db.is_file())
        self.assertTrue(out_manifest.is_file())
        self.assertTrue(sync_db.is_file())

        expected_sha = hashlib.sha256(out_db.read_bytes()).hexdigest()
        sync_sha = hashlib.sha256(sync_db.read_bytes()).hexdigest()
        self.assertEqual(expected_sha, sync_sha)

        manifest = json.loads(out_manifest.read_text(encoding="utf-8"))
        self.assertEqual(manifest["profile"], "fast")
        self.assertEqual(manifest["schema_version"], "1")
        self.assertEqual(manifest["sha256"], expected_sha)
        self.assertGreater(manifest["counts"]["entries_id"], 0)
        self.assertGreater(manifest["counts"]["entries_en"], 0)
        self.assertGreater(manifest["counts"]["senses_id_mono"], 0)
        self.assertGreater(manifest["counts"]["forms"], 0)
        self.assertGreater(manifest["counts"]["spell_lexicon"], 0)
        self.assertGreater(len(manifest["sources"]), 0)

        conn = sqlite3.connect(out_db)
        try:
            integrity = conn.execute("PRAGMA integrity_check").fetchone()[0]
            self.assertEqual(integrity, "ok")

            fts_hits = conn.execute(
                "SELECT headword FROM entries_fts WHERE entries_fts MATCH 'makan'"
            ).fetchall()
            self.assertTrue(any(row[0] == "makan" for row in fts_hits))

            phrase_hits = conn.execute(
                "SELECT text_id, text_en FROM phrases_fts WHERE phrases_fts MATCH 'lunch'"
            ).fetchall()
            self.assertTrue(any(row[0] == "makan siang" and row[1] == "lunch" for row in phrase_hits))

            meta_map = dict(conn.execute("SELECT key, value FROM meta").fetchall())
            self.assertEqual(meta_map["schema_version"], "1")
            self.assertEqual(meta_map["profile"], "fast")
            self.assertIn("counts_json", meta_map)
            self.assertIn("licenses_summary", meta_map)
        finally:
            conn.close()

    def test_kbbi_v6_parser_extracts_pos_tags_examples_and_skips_tag_only(self) -> None:
        # 1. cinta: 4 numbered senses + (kl) register + trailing punctuation cleanup
        cinta_senses = build_dataset.parse_kbbi_v6_makna(
            [
                "1. [a]  suka sekali; sayang benar: ; \n\n"
                "2. [a]  kasih sekali; terpikat (antara laki-laki dan perempuan): \n\n"
                "3. [a]  ingin sekali; berharap sekali; rindu: \n\n"
                "4. [a]  (kl)  susah hati (khawatir); risau:"
            ],
            [
                "orang tuaku -- kepada kami semua",
                "-- kepada sesama makhluk",
                "dia memanjakan perempuan itu karena sangat -- kpdnya",
            ],
            "cinta",
        )
        self.assertEqual(len(cinta_senses), 4)
        self.assertEqual(cinta_senses[0]["pos"], "adjective")
        self.assertEqual(cinta_senses[0]["definition"], "suka sekali; sayang benar")
        self.assertEqual(
            cinta_senses[0]["examples"],
            [
                "orang tuaku cinta kepada kami semua",
                "cinta kepada sesama makhluk",
            ],
        )
        self.assertIn("klasik", cinta_senses[3]["tags"])
        self.assertEqual(cinta_senses[3]["definition"], "susah hati (khawatir); risau")

        # 2. tifosi: [n] <It> {Olr}
        tifosi_senses = build_dataset.parse_kbbi_v6_makna(
            ["[n]  <It>  {Olr}  sebutan untuk pendukung fanatik klub olahraga"],
            [],
            "tifosi",
        )
        self.assertEqual(len(tifosi_senses), 1)
        self.assertEqual(tifosi_senses[0]["pos"], "noun")
        self.assertIn("It", tifosi_senses[0]["tags"])
        self.assertIn("Olr", tifosi_senses[0]["tags"])
        self.assertEqual(
            tifosi_senses[0]["definition"],
            "sebutan untuk pendukung fanatik klub olahraga",
        )

        # 3. a fortiori: ukp <Lt> + -- example replacement
        af_senses = build_dataset.parse_kbbi_v6_makna(
            ["ukp \n<Lt>  lebih-lebih lagi:"],
            [
                "ia berpendapat, --, bahwa konsep hierarki peraturan perundang-undangan hanya menjelaskan segi formal justifikasi"
            ],
            "a fortiori",
        )
        self.assertEqual(len(af_senses), 1)
        self.assertIn("ungkapan", af_senses[0]["tags"])
        self.assertIn("Lt", af_senses[0]["tags"])
        self.assertEqual(af_senses[0]["definition"], "lebih-lebih lagi")
        self.assertEqual(
            af_senses[0]["examples"],
            [
                "ia berpendapat, a fortiori, bahwa konsep hierarki peraturan perundang-undangan hanya menjelaskan segi formal justifikasi"
            ],
        )

        # 4. broken tag-only record "a": must yield 0 senses
        a_senses = build_dataset.parse_kbbi_v6_makna(
            ["[n] [n] a[n] [n] {Mus} [n] [n] [n]"],
            [],
            "a",
        )
        self.assertEqual(a_senses, [])

    def test_kbbi_v6_senses_prioritized_and_tagged_source(self) -> None:
        fixtures_dir = self.case_dir / "fixtures"
        work_dir = self.case_dir / "staging"
        out_db = self.case_dir / "outputs" / "katabridge-core.db"
        out_manifest = self.case_dir / "outputs" / "manifest.json"
        sync_db = self.case_dir / "resources" / "katabridge-core.db"

        fixtures_dir.mkdir(parents=True, exist_ok=True)
        (fixtures_dir / "en-wordnet-3_0").mkdir(parents=True, exist_ok=True)

        kbbi_records = [
            {
                "kata": "cinta",
                "lema": ["cin.ta"],
                "makna": [
                    "1. [a]  suka sekali; sayang benar:\n\n2. [a]  (kl)  susah hati (khawatir); risau:"
                ],
                "contoh": ["orang tuaku -- kepada kami semua"],
                "turunan": ["mencintai", "tercinta"],
                "varian": ["tjinta"],
                "gabungan_kata": ["cinta sejati"],
            },
            {
                "kata": "a",
                "lema": ["a"],
                "makna": ["[n] [n] a[n] [n] {Mus} [n] [n] [n]"],
                "varian": ["a"],
            },
        ]
        (fixtures_dir / "kbbi_v6_data.json").write_text(
            json.dumps(kbbi_records, ensure_ascii=False), encoding="utf-8"
        )

        with gzip.open(fixtures_dir / "id-extract.jsonl.gz", "wt", encoding="utf-8") as fh:
            fh.write(
                json.dumps(
                    {
                        "word": "cinta",
                        "lang_code": "id",
                        "pos": "noun",
                        "senses": [{"glosses": ["perasaan kasih sayang (wiktionary)"]}],
                        "translations": [{"lang_code": "en", "word": "love"}],
                    }
                )
                + "\n"
            )

        (fixtures_dir / "wn-msa-all.tab").write_text("", encoding="utf-8")
        (fixtures_dir / "wn-ind-def.tab").write_text("", encoding="utf-8")
        for empty_name in ("data.noun", "data.verb", "data.adj", "data.adv"):
            (fixtures_dir / "en-wordnet-3_0" / empty_name).write_text("", encoding="utf-8")
        (fixtures_dir / "kata-dasar.txt").write_text("cinta\n", encoding="utf-8")
        (fixtures_dir / "wordlist.txt").write_text("cinta\n", encoding="utf-8")
        (fixtures_dir / "words.txt").write_text("love\n", encoding="utf-8")

        exit_code = build_dataset.main(
            [
                "--profile",
                "fast",
                "--fixtures-dir",
                str(fixtures_dir),
                "--work-dir",
                str(work_dir),
                "--out",
                str(out_db),
                "--manifest",
                str(out_manifest),
                "--sync-resource",
                str(sync_db),
                "--packs-dir",
                str(self.case_dir / "no-packs"),
            ]
        )
        self.assertEqual(exit_code, 0)

        manifest = json.loads(out_manifest.read_text(encoding="utf-8"))
        self.assertEqual(manifest["counts"]["senses_kbbi_v6"], 2)

        conn = sqlite3.connect(out_db)
        try:
            cinta_senses = conn.execute(
                """
                SELECT s.sense_order, s.target_lang, s.source, s.definition
                FROM senses s
                JOIN entries e ON e.id = s.entry_id
                WHERE e.headword_norm = 'cinta' AND e.lang = 'id'
                ORDER BY s.sense_order ASC
                """
            ).fetchall()
            self.assertGreaterEqual(len(cinta_senses), 3)
            self.assertEqual(cinta_senses[0][2], "kbbi_v6")
            self.assertEqual(cinta_senses[1][2], "kbbi_v6")
            # idwiktionary ID sense must come after KBBI VI senses
            wikt_id = [r for r in cinta_senses if r[1] == "id" and r[2] == "idwiktionary"]
            self.assertEqual(len(wikt_id), 1)
            self.assertGreater(wikt_id[0][0], cinta_senses[1][0])

            # turunan & varian registered in forms
            form_rows = dict(
                conn.execute(
                    """
                    SELECT f.form_norm, f.form_label
                    FROM forms f
                    JOIN entries e ON e.id = f.entry_id
                    WHERE e.headword_norm = 'cinta' AND e.lang = 'id'
                    """
                ).fetchall()
            )
            self.assertEqual(form_rows.get("mencintai"), "turunan")
            self.assertEqual(form_rows.get("tercinta"), "turunan")
            self.assertEqual(form_rows.get("tjinta"), "varian")

            # Broken tag-only entry "a" should not exist
            a_entry = conn.execute(
                "SELECT id FROM entries WHERE headword_norm = 'a' AND lang = 'id'"
            ).fetchone()
            self.assertIsNone(a_entry)
        finally:
            conn.close()

    def test_enwiktionary_prunes_obscure_monolingual_noise_keeps_living_vocab(self) -> None:
        conn = self._new_db()
        try:
            enwikt_lines = [
                # Obscure chemical stub: no id_translations, not in core_en_set, no IPA, 1 sense -> pruned
                json.dumps(
                    {
                        "word": "arzoxifene",
                        "lang_code": "en",
                        "pos": "noun",
                        "senses": [{"glosses": ["A particular selective estrogen receptor modulator."]}],
                    }
                ),
                # Multiword archaic proverb without translation -> pruned
                json.dumps(
                    {
                        "word": "as a dog returns to his vomit",
                        "lang_code": "en",
                        "pos": "phrase",
                        "senses": [{"glosses": ["People repeat their foolishness."]}],
                    }
                ),
                # Modern slang 2-word phrase without IPA/translation -> KEPT via slang tag
                json.dumps(
                    {
                        "word": "no cap",
                        "lang_code": "en",
                        "pos": "adv",
                        "senses": [{"glosses": ["no lie; for real"], "tags": ["slang"]}],
                    }
                ),
                # Single-sense word with IPA and not archaic -> KEPT via IPA
                json.dumps(
                    {
                        "word": "fomo",
                        "lang_code": "en",
                        "pos": "noun",
                        "sounds": [{"ipa": "/ˈfoʊmoʊ/"}],
                        "senses": [{"glosses": ["fear of missing out"]}],
                    }
                ),
                # Word present in outparse core_en_set even without IPA/slang -> KEPT
                json.dumps(
                    {
                        "word": "algorithm",
                        "lang_code": "en",
                        "pos": "noun",
                        "senses": [{"glosses": ["a step-by-step procedure"]}],
                    }
                ),
            ]
            build_dataset.ingest_enwiktionary_stream(enwikt_lines, {"algorithm"}, conn)
            words = {
                r[0]
                for r in conn.execute("SELECT headword_norm FROM entries WHERE lang = 'en'").fetchall()
            }
            self.assertNotIn("arzoxifene", words)
            self.assertNotIn("as a dog returns to his vomit", words)
            self.assertIn("no cap", words)
            self.assertIn("fomo", words)
            self.assertIn("algorithm", words)
        finally:
            conn.close()

    def test_compaction_optimizations_preserve_kbbi_and_bilingual_quality(self) -> None:
        conn = self._new_db()
        try:
            page_size = conn.execute("PRAGMA page_size").fetchone()[0]
            self.assertEqual(page_size, 16384)

            forms_sql = conn.execute(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'forms'"
            ).fetchone()[0]
            self.assertIn("WITHOUT ROWID", forms_sql.upper())
            idx_forms_norm = conn.execute(
                "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_forms_norm'"
            ).fetchone()
            self.assertIsNone(idx_forms_norm)

            en_bi_id = build_dataset.upsert_entry(
                conn, "run", "en", None, "From Old English rinnan.", "enwiktionary"
            )
            build_dataset.add_sense(
                conn,
                en_bi_id,
                "verb",
                "id",
                "berlari",
                examples=["ex1", "ex2", "ex3"],
                synonyms=["s1", "s2", "s3", "s4", "s5", "s6", "s7"],
                antonyms=["a1", "a2", "a3", "a4", "a5"],
                tags=["countable", "transitive", "informal", "sport", "common", "extra"],
                source="enwiktionary",
            )
            for i in range(1, 6):
                build_dataset.add_sense(
                    conn,
                    en_bi_id,
                    "verb",
                    "en",
                    f"English sense {i}",
                    examples=[f"ex{i}_1", f"ex{i}_2"],
                    source="enwiktionary",
                )
            build_dataset.add_form(conn, en_bi_id, "running", "participle, present")
            build_dataset.add_form(conn, en_bi_id, "running", "duplicate ignored")

            en_mono_id = build_dataset.upsert_entry(
                conn, "widget", "en", None, "Uncertain 19th-century origin.", "enwiktionary"
            )
            for i in range(1, 6):
                build_dataset.add_sense(
                    conn,
                    en_mono_id,
                    "noun",
                    "en",
                    f"Gadget meaning {i}",
                    source="enwiktionary",
                )

            id_entry = build_dataset.upsert_entry(
                conn, "makan", "id", None, "Dari bahasa Melayu.", "kbbi_v6"
            )
            for i in range(1, 6):
                build_dataset.add_sense(
                    conn,
                    id_entry,
                    "verba",
                    "id",
                    f"Arti KBBI {i}",
                    examples=["contoh 1", "contoh 2", "contoh 3"],
                    source="kbbi_v6",
                )

            build_dataset.finalize_db(conn, {"profile": "full", "schema_version": "1"})

            bi_id_row = conn.execute(
                "SELECT synonyms_json, antonyms_json, tags_json, examples_json, source FROM senses WHERE entry_id = ? AND target_lang = 'id'",
                (en_bi_id,),
            ).fetchone()
            self.assertEqual(len(json.loads(bi_id_row[0])), 5)
            self.assertEqual(len(json.loads(bi_id_row[1])), 4)
            tags = json.loads(bi_id_row[2])
            self.assertEqual(tags, ["informal", "sport", "common"])
            self.assertEqual(len(json.loads(bi_id_row[3])), 2)
            self.assertEqual(bi_id_row[4], "")

            bi_en_count = conn.execute(
                "SELECT COUNT(*) FROM senses WHERE entry_id = ? AND target_lang = 'en'",
                (en_bi_id,),
            ).fetchone()[0]
            self.assertEqual(bi_en_count, 2)

            mono_en_count = conn.execute(
                "SELECT COUNT(*) FROM senses WHERE entry_id = ? AND target_lang = 'en'",
                (en_mono_id,),
            ).fetchone()[0]
            self.assertEqual(mono_en_count, 3)

            bi_ety = conn.execute("SELECT etymology FROM entries WHERE id = ?", (en_bi_id,)).fetchone()[0]
            mono_ety = conn.execute("SELECT etymology FROM entries WHERE id = ?", (en_mono_id,)).fetchone()[0]
            self.assertEqual(bi_ety, "From Old English rinnan.")
            self.assertIsNone(mono_ety)

            form_label = conn.execute(
                "SELECT form_label FROM forms WHERE entry_id = ? AND form_norm = 'running'",
                (en_bi_id,),
            ).fetchone()[0]
            self.assertEqual(form_label, "pres. part.")

            kbbi_rows = conn.execute(
                "SELECT examples_json, source FROM senses WHERE entry_id = ? ORDER BY sense_order ASC",
                (id_entry,),
            ).fetchall()
            self.assertEqual(len(kbbi_rows), 5)
            self.assertTrue(all(r[1] == "kbbi_v6" for r in kbbi_rows))
            self.assertEqual(len(json.loads(kbbi_rows[0][0])), 2)
        finally:
            conn.close()


if __name__ == "__main__":
    unittest.main()
