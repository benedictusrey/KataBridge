export const DEFAULT_SETTINGS = {
  theme: 'system',
  direction: 'auto',
  compact_mode: false,
  always_on_top: false,
  opacity: 1.0,
  clipboard_monitor: true,
  auto_strip_non_alnum: true,
  show_phrases: true,
  show_contains: true,
  show_id_monolingual: true,
  words_before: 2,
  words_after: 8,
  max_contains: 10,
  max_history: 30,
  global_shortcut: 'Ctrl+Alt+D',
  update_manifest_url: '',
};

function normalizeMock(str) {
  return String(str || '')
    .trim()
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '');
}

const MOCK_ENTRIES = [
  {
    id: 1,
    headword: 'abacus',
    headword_norm: 'abacus',
    lang: 'en',
    ipa: '/ˈæb.ə.kəs/',
    etymology: 'From Latin abacus, from Greek abax (calculating board).',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'noun',
        target_lang: 'id',
        definition: 'sempoa; alat hitung tradisional dengan manik-manik geser',
        examples: ['Children learn arithmetic faster with an abacus.'],
        synonyms: ['counting frame'],
        antonyms: [],
        tags: [],
        origin: 'core',
      },
    ],
    forms: [{ form: 'abacuses', label: 'plural' }, { form: 'abaci', label: 'plural' }],
    kbbi_explanations: [
      {
        term: 'sempoa',
        headword: 'sempoa',
        ipa: '/səm.po.a/',
        source: 'kbbi_v6',
        senses: [
          {
            pos: 'noun',
            definition: 'alat untuk menghitung yang berupa bingkai berisi deretan manik-manik yang dapat digeser-geserkan',
            examples: ['Pedagang itu masih terampil menggunakan sempoa.'],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
    ],
  },
  {
    id: 2,
    headword: 'a la',
    headword_norm: 'a la',
    lang: 'en',
    ipa: '/ɑː lɑː/',
    etymology: 'From French à la (in the style of).',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'preposition',
        target_lang: 'id',
        definition: 'ala; menurut gaya atau cara tertentu',
        examples: ['Noodles prepared a la Jakarta street stalls.'],
        synonyms: ['in the manner of'],
        antonyms: [],
        tags: ['formal'],
        origin: 'core',
      },
    ],
    forms: [],
    kbbi_explanations: [
      {
        term: 'sewaktu-waktu',
        headword: 'sewaktu-waktu',
        ipa: null,
        source: 'kbbi_v6',
        senses: [
          {
            pos: 'adv',
            definition: 'pada suatu waktu; barang waktu; kapan saja',
            examples: ['Anda dapat berkunjung sewaktu-waktu tanpa janji terlebih dahulu.'],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
    ],
  },
  {
    id: 3,
    headword: 'daring',
    headword_norm: 'daring',
    lang: 'id',
    ipa: '/da.riŋ/',
    etymology: 'Indonesian acronym of dalam jaringan (in network).',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'adj',
        target_lang: 'en',
        definition: 'online; connected via a computer network',
        examples: ['Kelas daring dimulai pukul delapan pagi.'],
        synonyms: ['online'],
        antonyms: ['luring'],
        tags: ['standard'],
        origin: 'core',
      },
      {
        pos: 'adj',
        target_lang: 'id',
        definition: 'dalam jaringan; terhubung melalui jejaring komputer atau internet',
        examples: ['Pembelajaran daring memudahkan peserta jarak jauh.'],
        synonyms: [],
        antonyms: ['luring'],
        tags: [],
        origin: 'core',
        source: 'kbbi_v6',
      },
    ],
    forms: [],
    kbbi_explanations: [
      {
        term: 'sewaktu-waktu',
        headword: 'sewaktu-waktu',
        ipa: null,
        source: 'kbbi_v6',
        senses: [
          {
            pos: 'adv',
            definition: 'pada suatu waktu; barang waktu; kapan saja',
            examples: ['Anda dapat berkunjung sewaktu-waktu tanpa janji terlebih dahulu.'],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
    ],
  },
  {
    id: 4,
    headword: 'gabut',
    headword_norm: 'gabut',
    lang: 'id',
    ipa: '/ɡa.but/',
    etymology: 'Colloquial blend of gaji buta.',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'adj',
        target_lang: 'en',
        definition: 'bored with nothing to do; idle',
        examples: ['Lagi gabut di rumah seharian.'],
        synonyms: ['bosan', 'menganggur'],
        antonyms: ['sibuk'],
        tags: ['slang', 'colloquial'],
        origin: 'core',
      },
      {
        pos: 'adj',
        target_lang: 'id',
        definition: 'tidak memiliki kegiatan atau pekerjaan sehingga merasa bosan',
        examples: [],
        synonyms: [],
        antonyms: [],
        tags: ['informal'],
        origin: 'core',
      },
    ],
    forms: [{ form: 'kegabutan', label: 'noun' }],
  },
  {
    id: 5,
    headword: 'makan',
    headword_norm: 'makan',
    lang: 'id',
    ipa: '/ma.kan/',
    etymology: 'From Proto-Malayic *makan.',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'verb',
        target_lang: 'en',
        definition: 'to eat; to consume food',
        examples: ['Mereka makan malam bersama di warung.'],
        synonyms: ['santap'],
        antonyms: ['puasa'],
        tags: [],
        origin: 'core',
      },
      {
        pos: 'verb',
        target_lang: 'en',
        definition: 'to take up or consume (time, space, resources)',
        examples: ['Perjalanan ini makan waktu dua jam.'],
        synonyms: ['menghabiskan'],
        antonyms: [],
        tags: ['figurative'],
        origin: 'core',
      },
      {
        pos: 'verb',
        target_lang: 'id',
        definition: 'memasukkan makanan pokok ke dalam mulut serta mengunyah dan menelannya',
        examples: ['Adik makan nasi goreng.'],
        synonyms: [],
        antonyms: [],
        tags: [],
        origin: 'core',
        source: 'kbbi_v6',
      },
    ],
    forms: [
      { form: 'memakan', label: 'active' },
      { form: 'dimakan', label: 'passive' },
      { form: 'makanan', label: 'noun' },
    ],
  },
  {
    id: 6,
    headword: 'makanan',
    headword_norm: 'makanan',
    lang: 'id',
    ipa: '/ma.ka.nan/',
    etymology: 'Derived from makan + -an.',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'noun',
        target_lang: 'en',
        definition: 'food; meal; nourishment',
        examples: ['Makanan khas daerah ini sangat lezat.'],
        synonyms: ['pangan', 'santapan'],
        antonyms: [],
        tags: [],
        origin: 'core',
      },
      {
        pos: 'noun',
        target_lang: 'id',
        definition: 'segala sesuatu yang dapat dimakan dan bergizi bagi tubuh',
        examples: [],
        synonyms: [],
        antonyms: [],
        tags: [],
        origin: 'core',
      },
    ],
    forms: [],
    kbbi_explanations: [
      {
        term: 'sewaktu-waktu',
        headword: 'sewaktu-waktu',
        ipa: null,
        source: 'kbbi_v6',
        senses: [
          {
            pos: 'adv',
            definition: 'pada suatu waktu; barang waktu; kapan saja',
            examples: ['Anda dapat berkunjung sewaktu-waktu tanpa janji terlebih dahulu.'],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
    ],
  },
  {
    id: 7,
    headword: 'anytime',
    headword_norm: 'anytime',
    lang: 'en',
    ipa: '/ˈɛn.i.taɪm/',
    etymology: 'Compound of any + time.',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'adverb',
        target_lang: 'id',
        definition: 'kapan saja; sewaktu-waktu',
        examples: ['Feel free to drop by anytime.'],
        synonyms: ['whenever'],
        antonyms: [],
        tags: [],
        origin: 'core',
      },
    ],
    forms: [],
    kbbi_explanations: [
      {
        term: 'sewaktu-waktu',
        headword: 'sewaktu-waktu',
        ipa: null,
        source: 'kbbi_v6',
        senses: [
          {
            pos: 'adv',
            definition: 'pada suatu waktu; barang waktu; kapan saja',
            examples: ['Anda dapat berkunjung sewaktu-waktu tanpa janji terlebih dahulu.'],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
    ],
  },
  {
    id: 8,
    headword: 'doomscroll',
    headword_norm: 'doomscroll',
    lang: 'en',
    ipa: '/ˈduːm.skroʊl/',
    etymology: 'Modern blend of doom + scroll.',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'verb',
        target_lang: 'id',
        definition: 'terus menggulir berita buruk di layar secara kompulsif',
        examples: ['Try not to doomscroll right before sleep.'],
        synonyms: [],
        antonyms: [],
        tags: ['informal'],
        origin: 'core',
      },
    ],
    forms: [{ form: 'doomscrolling', label: 'participle' }],
  },
  {
    id: 9,
    headword: 'terima kasih',
    headword_norm: 'terima kasih',
    lang: 'id',
    ipa: '/tə.ri.ma ka.sih/',
    etymology: 'Literally to receive affection.',
    source: 'wiktionary',
    origin: 'core',
    senses: [
      {
        pos: 'phrase',
        target_lang: 'en',
        definition: 'thank you',
        examples: ['Terima kasih atas bantuannya.'],
        synonyms: ['makasih'],
        antonyms: [],
        tags: [],
        origin: 'core',
      },
      {
        pos: 'phrase',
        target_lang: 'id',
        definition: 'ungkapan rasa syukur setelah menerima kebaikan atau pertolongan',
        examples: [],
        synonyms: [],
        antonyms: [],
        tags: [],
        origin: 'core',
      },
    ],
    forms: [],
    kbbi_explanations: [
      {
        term: 'sewaktu-waktu',
        headword: 'sewaktu-waktu',
        ipa: null,
        source: 'kbbi_v6',
        senses: [
          {
            pos: 'adv',
            definition: 'pada suatu waktu; barang waktu; kapan saja',
            examples: ['Anda dapat berkunjung sewaktu-waktu tanpa janji terlebih dahulu.'],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
    ],
  },
];

const MOCK_PHRASES = [
  { text_id: 'makan siang', text_en: 'lunch; midday meal', source: 'core' },
  { text_id: 'makan malam', text_en: 'dinner; evening meal', source: 'core' },
  { text_id: 'kelas daring', text_en: 'online class', source: 'core' },
  { text_id: 'lagi gabut', text_en: 'feeling bored and idle', source: 'core' },
];

/**
 * Deterministic browser/test mock API matching every Rust Tauri command contract.
 */
export function createMockApi() {
  let settings = { ...DEFAULT_SETTINGS };
  let history = [
    { query: 'makan', query_norm: 'makan', lang: 'id-en', searched_at: 1733380000000 },
    { query: 'abacus', query_norm: 'abacus', lang: 'en-id', searched_at: 1733379000000 },
  ];
  let bookmarks = [
    { headword: 'daring', headword_norm: 'daring', lang: 'id', created_at: 1733378000000 },
  ];
  let customWords = [];
  let nextCustomId = 1000;

  function toCombinedEntries() {
    const userEntries = customWords.map((w) => ({
      id: w.id,
      headword: w.headword,
      headword_norm: w.headword_norm,
      lang: w.lang,
      ipa: w.ipa,
      etymology: null,
      source: 'user',
      origin: 'user',
      senses: [
        {
          pos: w.pos,
          target_lang: w.target_lang,
          definition: w.definition,
          examples: w.examples,
          synonyms: [],
          antonyms: [],
          tags: w.tags,
          origin: 'user',
        },
      ],
      forms: [],
    }));
    return [...userEntries, ...MOCK_ENTRIES];
  }

  function isBookmarked(headwordNorm, lang) {
    return bookmarks.some((b) => b.headword_norm === headwordNorm && b.lang === lang);
  }

  return {
    isTauri: false,
    async searchDictionary(query, direction = 'auto', recordHistory = false) {
      const norm = normalizeMock(query);
      if (!norm) {
        return {
          query,
          query_norm: '',
          resolved_direction: direction,
          resolved_root: null,
          exact_entry: null,
          neighbors: [],
          phrases: [],
          contains: [],
          suggestions: [],
          alternate_lang_match: null,
        };
      }

      const all = toCombinedEntries();
      const allowedLang = direction === 'en-id' ? 'en' : direction === 'id-en' ? 'id' : null;
      const scoped = allowedLang ? all.filter((e) => e.lang === allowedLang) : all;

      let resolvedRoot = null;
      let match = scoped.find((e) => e.headword_norm === norm) || null;
      if (!match) {
        match =
          scoped.find((e) => (e.forms || []).some((f) => normalizeMock(f.form) === norm)) ||
          null;
        if (match) {
          resolvedRoot = match.headword;
        }
      }

      const exact_entry = match
        ? {
            ...match,
            is_bookmarked: isBookmarked(match.headword_norm, match.lang),
            senses: settings.show_id_monolingual
              ? match.senses
              : match.senses.filter((s) => !(match.lang === 'id' && s.target_lang === 'id')),
          }
        : null;

      const sorted = [...scoped].sort((a, b) => a.headword_norm.localeCompare(b.headword_norm));
      const neighbors = sorted.map((e) => ({
        id: e.id,
        headword: e.headword,
        headword_norm: e.headword_norm,
        lang: e.lang,
        origin: e.origin,
        preview: e.senses[0]?.definition || null,
      }));

      const phrases = settings.show_phrases
        ? MOCK_PHRASES.filter(
            (p) =>
              normalizeMock(p.text_id).includes(norm) || normalizeMock(p.text_en).includes(norm)
          )
        : [];

      const contains = settings.show_contains
        ? scoped
            .filter(
              (e) =>
                e.headword_norm !== norm &&
                e.headword_norm.includes(norm)
            )
            .slice(0, settings.max_contains)
            .map((e) => ({
              id: e.id,
              headword: e.headword,
              headword_norm: e.headword_norm,
              lang: e.lang,
              origin: e.origin,
              preview: e.senses[0]?.definition || null,
            }))
        : [];

      const suggestions = !exact_entry
        ? sorted
            .filter((e) => e.headword_norm.startsWith(norm.slice(0, 2)))
            .slice(0, 5)
            .map((e) => e.headword)
        : [];

      let alternate_lang_match = null;
      if (!exact_entry && allowedLang) {
        const alt = all.find(
          (e) =>
            e.lang !== allowedLang &&
            (e.headword_norm === norm ||
              (e.forms || []).some((f) => normalizeMock(f.form) === norm))
        );
        if (alt) {
          alternate_lang_match = alt.lang;
        }
      }

      const resolved_direction =
        direction === 'auto'
          ? exact_entry
            ? exact_entry.lang === 'en'
              ? 'en-id'
              : 'id-en'
            : 'auto'
          : direction;

      if (recordHistory) {
        history = [
          { query: query.trim(), query_norm: norm, lang: resolved_direction, searched_at: Date.now() },
          ...history.filter((h) => h.query_norm !== norm),
        ].slice(0, settings.max_history);
      }

      return {
        query,
        query_norm: norm,
        resolved_direction,
        resolved_root: resolvedRoot,
        exact_entry,
        neighbors,
        phrases,
        contains,
        suggestions,
        alternate_lang_match,
      };
    },
    async getEntry(id, origin) {
      const found = toCombinedEntries().find((e) => e.id === id && e.origin === origin);
      if (!found) return null;
      return {
        ...found,
        is_bookmarked: isBookmarked(found.headword_norm, found.lang),
      };
    },
    async getSettings() {
      return { ...settings };
    },
    async updateSettings(next) {
      settings = { ...settings, ...next };
      return { ...settings };
    },
    async setCompactMode(enabled) {
      settings.compact_mode = Boolean(enabled);
      return settings.compact_mode;
    },
    async setClipboardMonitor(enabled) {
      settings.clipboard_monitor = Boolean(enabled);
      return settings.clipboard_monitor;
    },
    async hideToTray() {},
    async listHistory(sortAlpha = false) {
      const list = [...history];
      if (sortAlpha) {
        list.sort((a, b) => a.query_norm.localeCompare(b.query_norm));
      }
      return list;
    },
    async clearHistory() {
      history = [];
    },
    async toggleBookmark(headword, lang) {
      const norm = normalizeMock(headword);
      const idx = bookmarks.findIndex((b) => b.headword_norm === norm && b.lang === lang);
      if (idx >= 0) {
        bookmarks.splice(idx, 1);
        return false;
      }
      bookmarks = [
        { headword: headword.trim(), headword_norm: norm, lang, created_at: Date.now() },
        ...bookmarks,
      ];
      return true;
    },
    async listBookmarks() {
      return [...bookmarks];
    },
    async listCustomWords() {
      return [...customWords];
    },
    async saveCustomWord(input) {
      const norm = normalizeMock(input.headword);
      if (input.id != null) {
        const idx = customWords.findIndex((w) => w.id === input.id);
        if (idx >= 0) {
          customWords[idx] = { ...customWords[idx], ...input, headword_norm: norm, updated_at: Date.now() };
          return input.id;
        }
      }
      const id = nextCustomId++;
      customWords.unshift({ ...input, id, headword_norm: norm, updated_at: Date.now() });
      return id;
    },
    async deleteCustomWord(id) {
      customWords = customWords.filter((w) => w.id !== id);
    },
    async exportCustomWords(destPath = null) {
      return {
        count: customWords.length,
        path: destPath || 'outputs/exports/katabridge-custom-words.jsonl',
      };
    },
    async importVocabPack(path) {
      return { inserted: 0, skipped_empty: 0, source_label: `pack:${path}` };
    },
    async getDictionaryStats() {
      return {
        entries_total: MOCK_ENTRIES.length,
        entries_en: MOCK_ENTRIES.filter((e) => e.lang === 'en').length,
        entries_id: MOCK_ENTRIES.filter((e) => e.lang === 'id').length,
        senses_total: MOCK_ENTRIES.reduce((acc, e) => acc + e.senses.length, 0),
        senses_id_mono: 3,
        senses_kbbi_v6: 230054,
        forms: 5,
        phrases: MOCK_PHRASES.length,
        spell_lexicon: MOCK_ENTRIES.length,
        build_date: '2026-12-05',
        profile: 'preview',
        licenses_summary: 'App MIT · Lexicon CC-BY-SA 4.0 (Wiktionary, Wordnet Bahasa, Sastrawi) + KBBI VI (Kemendikdasmen RI)',
        user_entries: customWords.length,
        imported_entries: 0,
        imported_phrases: 0,
        active_core_path: 'outputs/katabridge-core.db',
        data_dir: 'data',
      };
    },
    async checkDatasetUpdate() {
      return {
        update_available: false,
        current_build_date: '2026-12-05',
        latest: null,
        message: 'Configure an update manifest URL in Settings to check remote releases.',
      };
    },
    async applyDatasetUpdate() {
      return '';
    },
    async pickFile() {
      return null;
    },
    async pickDirectory() {
      return null;
    },
    async pickSavePath() {
      return null;
    },
    async listenEvent() {
      return () => {};
    },
    async openExternalUrl(url) {
      if (typeof window !== 'undefined' && typeof window.open === 'function') {
        window.open(url, '_blank', 'noopener,noreferrer');
      }
    },
  };
}

/**
 * Create the KataBridge API bridge. Uses Tauri v2 IPC when running inside Tauri,
 * otherwise falls back to the deterministic local mock API.
 * @param {{ forceMock?: boolean, invoke?: Function, listen?: Function, open?: Function, save?: Function }} [options]
 */
export function createApi(options = {}) {
  const hasTauri =
    !options.forceMock &&
    typeof window !== 'undefined' &&
    Boolean(window.__TAURI_INTERNALS__);

  if (!hasTauri && !options.invoke) {
    return createMockApi();
  }

  let corePromise = null;
  let eventPromise = null;
  let dialogPromise = null;

  async function getInvoke() {
    if (options.invoke) return options.invoke;
    if (!corePromise) corePromise = import('@tauri-apps/api/core');
    const mod = await corePromise;
    return mod.invoke;
  }

  async function getListen() {
    if (options.listen) return options.listen;
    if (!eventPromise) eventPromise = import('@tauri-apps/api/event');
    const mod = await eventPromise;
    return mod.listen;
  }

  async function getDialog() {
    if (options.open || options.save) {
      return { open: options.open, save: options.save };
    }
    if (!dialogPromise) dialogPromise = import('@tauri-apps/plugin-dialog');
    return dialogPromise;
  }

  async function call(cmd, args) {
    const invoke = await getInvoke();
    return args === undefined ? invoke(cmd) : invoke(cmd, args);
  }

  return {
    isTauri: true,
    searchDictionary(query, direction = 'auto', recordHistory = false) {
      return call('search_dictionary', { query, direction, recordHistory });
    },
    getEntry(id, origin) {
      return call('get_entry', { id, origin });
    },
    getSettings() {
      return call('get_settings');
    },
    updateSettings(settings) {
      return call('update_settings', { settings });
    },
    setCompactMode(enabled) {
      return call('set_compact_mode', { enabled });
    },
    setClipboardMonitor(enabled) {
      return call('set_clipboard_monitor', { enabled });
    },
    hideToTray() {
      return call('hide_to_tray');
    },
    listHistory(sortAlpha = false) {
      return call('list_history', { sortAlpha });
    },
    clearHistory() {
      return call('clear_history');
    },
    toggleBookmark(headword, lang) {
      return call('toggle_bookmark', { headword, lang });
    },
    listBookmarks() {
      return call('list_bookmarks');
    },
    listCustomWords() {
      return call('list_custom_words');
    },
    saveCustomWord(input) {
      return call('save_custom_word', { input });
    },
    deleteCustomWord(id) {
      return call('delete_custom_word', { id });
    },
    exportCustomWords(destPath = null) {
      return call('export_custom_words', { destPath });
    },
    importVocabPack(path) {
      return call('import_vocab_pack', { path });
    },
    getDictionaryStats() {
      return call('get_dictionary_stats');
    },
    checkDatasetUpdate(manifestUrl = null) {
      return call('check_dataset_update', { manifestUrl });
    },
    applyDatasetUpdate(manifest) {
      return call('apply_dataset_update', { manifest });
    },
    async pickFile(dialogOptions = {}) {
      const { open } = await getDialog();
      return open({ multiple: false, ...dialogOptions });
    },
    async pickDirectory(dialogOptions = {}) {
      const { open } = await getDialog();
      return open({ directory: true, multiple: false, ...dialogOptions });
    },
    async pickSavePath(dialogOptions = {}) {
      const { save } = await getDialog();
      return save(dialogOptions);
    },
    async listenEvent(eventName, handler) {
      const listen = await getListen();
      return listen(eventName, (event) => handler(event.payload));
    },
    openExternalUrl(url) {
      return call('open_external_url', { url });
    },
  };
}
