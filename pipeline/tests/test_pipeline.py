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
        finally:
            conn.close()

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
        out_db = self.case_dir / "outputs" / "dictiden-core.db"
        out_manifest = self.case_dir / "outputs" / "manifest.json"
        sync_db = self.case_dir / "resources" / "dictiden-core.db"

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


if __name__ == "__main__":
    unittest.main()
