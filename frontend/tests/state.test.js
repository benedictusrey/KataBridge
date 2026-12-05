import test from 'node:test';
import assert from 'node:assert/strict';
import { createStore } from '../src/state.js';
import { createMockApi } from '../src/api.js';

function createDeferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makeFakeApi(overrides = {}) {
  let settings = {
    theme: 'system',
    direction: 'auto',
    compact_mode: false,
    always_on_top: false,
    opacity: 1.0,
    clipboard_monitor: false,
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
  let history = [
    { query: 'makan', query_norm: 'makan', lang: 'id-en', searched_at: 1000 },
  ];
  let bookmarks = [];
  let customWords = [];

  return {
    isTauri: false,
    async searchDictionary(query, direction, recordHistory) {
      if (recordHistory) {
        history = [{ query, query_norm: query.toLowerCase(), lang: direction, searched_at: Date.now() }, ...history];
      }
      return {
        query,
        query_norm: query.toLowerCase(),
        resolved_direction: direction === 'auto' ? 'id-en' : direction,
        resolved_root: null,
        exact_entry: {
          id: 1,
          headword: query,
          headword_norm: query.toLowerCase(),
          lang: 'id',
          ipa: null,
          etymology: null,
          source: 'wiktionary',
          origin: 'core',
          is_bookmarked: false,
          senses: [
            {
              pos: 'verb',
              target_lang: 'en',
              definition: 'to eat',
              examples: [],
              synonyms: [],
              antonyms: [],
              tags: [],
              origin: 'core',
            },
          ],
          forms: [],
        },
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: [],
      };
    },
    async getEntry() {
      return null;
    },
    async getSettings() {
      return { ...settings };
    },
    async updateSettings(next) {
      settings = { ...settings, ...next };
      return { ...settings };
    },
    async setCompactMode(enabled) {
      settings.compact_mode = enabled;
      return enabled;
    },
    async setClipboardMonitor(enabled) {
      settings.clipboard_monitor = enabled;
      return enabled;
    },
    async hideToTray() {},
    async listHistory(sortAlpha) {
      const copy = [...history];
      if (sortAlpha) {
        copy.sort((a, b) => a.query_norm.localeCompare(b.query_norm));
      }
      return copy;
    },
    async clearHistory() {
      history = [];
    },
    async toggleBookmark(headword, lang) {
      const idx = bookmarks.findIndex((b) => b.headword_norm === headword.toLowerCase() && b.lang === lang);
      if (idx >= 0) {
        bookmarks.splice(idx, 1);
        return false;
      }
      bookmarks = [
        { headword, headword_norm: headword.toLowerCase(), lang, created_at: Date.now() },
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
      const id = customWords.length + 1;
      customWords.push({ ...input, id, headword_norm: input.headword.toLowerCase(), updated_at: Date.now() });
      return id;
    },
    async deleteCustomWord(id) {
      customWords = customWords.filter((w) => w.id !== id);
    },
    async exportCustomWords() {
      return { count: customWords.length, path: 'outputs/exports/katabridge-custom-words.jsonl' };
    },
    async importVocabPack() {
      return { inserted: 0, skipped_empty: 0, source_label: 'pack:mock.jsonl' };
    },
    async getDictionaryStats() {
      return {
        entries_total: 100,
        entries_en: 50,
        entries_id: 50,
        senses_total: 150,
        senses_id_mono: 20,
        forms: 30,
        phrases: 10,
        spell_lexicon: 100,
        build_date: '2026-12-05',
        profile: 'full',
        licenses_summary: 'MIT / CC-BY-SA 4.0',
        user_entries: customWords.length,
        imported_entries: 0,
        imported_phrases: 0,
        active_core_path: 'outputs/katabridge-core.db',
        data_dir: 'data',
      };
    },
    async checkDatasetUpdate() {
      return { update_available: false, current_build_date: '2026-12-05', latest: null, message: 'Up to date' };
    },
    async applyDatasetUpdate() {
      return 'abc';
    },
    ...overrides,
  };
}

test('test_stale_search_response_ignored', async () => {
  const firstDeferred = createDeferred();
  const secondDeferred = createDeferred();
  let callCount = 0;

  const api = makeFakeApi({
    searchDictionary(query) {
      callCount += 1;
      if (query === 'm') {
        return firstDeferred.promise;
      }
      if (query === 'makan') {
        return secondDeferred.promise;
      }
      throw new Error(`Unexpected query: ${query}`);
    },
  });

  const store = createStore(api);

  // Fire search 1 ("m") which stays pending
  const p1 = store.runSearch('m', { recordHistory: false, immediate: true });
  assert.equal(store.getState().requestSeq, 1);
  assert.equal(store.getState().status, 'loading');

  // Fire search 2 ("makan") before search 1 settles
  const p2 = store.runSearch('makan', { recordHistory: false, immediate: true });
  assert.equal(store.getState().requestSeq, 2);

  // Resolve search 2 first
  secondDeferred.resolve({
    query: 'makan',
    query_norm: 'makan',
    resolved_direction: 'id-en',
    resolved_root: null,
    exact_entry: {
      id: 42,
      headword: 'makan',
      headword_norm: 'makan',
      lang: 'id',
      ipa: '/ma.kan/',
      etymology: null,
      source: 'wiktionary',
      origin: 'core',
      is_bookmarked: false,
      senses: [
        {
          pos: 'verb',
          target_lang: 'en',
          definition: 'to eat',
          examples: ['Saya makan nasi.'],
          synonyms: ['santap'],
          antonyms: [],
          tags: [],
          origin: 'core',
        },
      ],
      forms: [],
    },
    neighbors: [],
    phrases: [],
    contains: [],
    suggestions: [],
  });
  await p2;

  assert.equal(store.getState().status, 'ready');
  assert.equal(store.getState().activeEntry.headword, 'makan');
  assert.equal(store.getState().response.query, 'makan');

  // Now resolve stale search 1 ("m") — must be completely ignored!
  firstDeferred.resolve({
    query: 'm',
    query_norm: 'm',
    resolved_direction: 'en-id',
    resolved_root: null,
    exact_entry: {
      id: 999,
      headword: 'm',
      headword_norm: 'm',
      lang: 'en',
      ipa: null,
      etymology: null,
      source: 'wiktionary',
      origin: 'core',
      is_bookmarked: false,
      senses: [],
      forms: [],
    },
    neighbors: [],
    phrases: [],
    contains: [],
    suggestions: [],
  });
  await p1;

  assert.equal(callCount, 2);
  assert.equal(store.getState().requestSeq, 2);
  assert.equal(store.getState().query, 'makan');
  assert.equal(store.getState().activeEntry.headword, 'makan');
  assert.equal(store.getState().response.query, 'makan');
});

test('test_direction_switch_and_compact_toggle_updates_store', async () => {
  let compactCalls = [];
  const searchDirections = [];

  const api = makeFakeApi({
    async setCompactMode(enabled) {
      compactCalls.push(enabled);
      return enabled;
    },
    async searchDictionary(query, direction) {
      searchDirections.push({ query, direction });
      return {
        query,
        query_norm: query,
        resolved_direction: direction,
        resolved_root: null,
        exact_entry: null,
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: [],
      };
    },
  });

  const store = createStore(api);
  await store.init();
  assert.equal(store.getState().direction, 'auto');
  assert.equal(store.getState().compactMode, false);

  await store.runSearch('makan', { recordHistory: false, immediate: true });
  await store.setDirection('id-en');
  assert.equal(store.getState().direction, 'id-en');
  assert.equal(searchDirections.at(-1).direction, 'id-en');

  await store.toggleCompact();
  assert.equal(store.getState().compactMode, true);
  assert.equal(store.getState().settings.compact_mode, true);
  assert.deepEqual(compactCalls, [true]);

  await store.toggleCompact(false);
  assert.equal(store.getState().compactMode, false);
  assert.deepEqual(compactCalls, [true, false]);
});

test('test_history_and_bookmark_actions_refresh_lists', async () => {
  const api = makeFakeApi();
  const store = createStore(api);
  await store.init();

  assert.equal(store.getState().history.length, 1);
  assert.equal(store.getState().bookmarks.length, 0);

  await store.runSearch('daring', { recordHistory: true, immediate: true });
  assert.equal(store.getState().history[0].query, 'daring');

  const added = await store.toggleBookmark('daring', 'id');
  assert.equal(added, true);
  assert.equal(store.getState().bookmarks.length, 1);
  assert.equal(store.getState().bookmarks[0].headword, 'daring');
  assert.equal(store.getState().activeEntry.is_bookmarked, true);

  const removed = await store.toggleBookmark('daring', 'id');
  assert.equal(removed, false);
  assert.equal(store.getState().bookmarks.length, 0);
  assert.equal(store.getState().activeEntry.is_bookmarked, false);

  await store.clearHistory();
  assert.equal(store.getState().history.length, 0);
});

test('test_diacritic_bookmark_updates_active_entry', async () => {
  const normalize = (s) =>
    s
      .normalize('NFD')
      .replace(/\p{Diacritic}/gu, '')
      .trim()
      .toLowerCase();

  let bookmarks = [];
  const api = makeFakeApi({
    async searchDictionary(query, direction) {
      return {
        query,
        query_norm: normalize(query),
        resolved_direction: direction === 'auto' ? 'en-id' : direction,
        resolved_root: null,
        exact_entry: {
          id: 77,
          headword: 'à la',
          headword_norm: 'a la',
          lang: 'en',
          ipa: null,
          etymology: null,
          source: 'wiktionary',
          origin: 'core',
          is_bookmarked: false,
          senses: [
            {
              pos: 'prep',
              target_lang: 'id',
              definition: 'ala; menurut gaya',
              examples: [],
              synonyms: [],
              antonyms: [],
              tags: [],
              origin: 'core',
            },
          ],
          forms: [],
        },
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: [],
      };
    },
    async toggleBookmark(headword, lang) {
      const norm = normalize(headword);
      const idx = bookmarks.findIndex((b) => b.headword_norm === norm && b.lang === lang);
      if (idx >= 0) {
        bookmarks.splice(idx, 1);
        return false;
      }
      bookmarks = [{ headword, headword_norm: norm, lang, created_at: Date.now() }];
      return true;
    },
    async listBookmarks() {
      return [...bookmarks];
    },
  });

  const store = createStore(api);
  await store.runSearch('À la', { recordHistory: false });
  assert.equal(store.getState().activeEntry.is_bookmarked, false);

  // Toggling with uppercase/diacritic variant 'À LA' must still match activeEntry.headword_norm === 'a la'
  const added = await store.toggleBookmark('À LA', 'en');
  assert.equal(added, true);
  assert.equal(store.getState().activeEntry.is_bookmarked, true);
});

test('test_cycle_direction_and_switch_and_search_updates_store', async () => {
  const calls = [];
  const api = makeFakeApi({
    async searchDictionary(query, direction, recordHistory) {
      calls.push({ query, direction, recordHistory });
      return {
        query,
        query_norm: query.toLowerCase(),
        resolved_direction: direction === 'auto' ? 'id-en' : direction,
        resolved_root: null,
        exact_entry: null,
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: [],
        alternate_lang_match: null,
      };
    },
  });

  const store = createStore(api);
  await store.init();
  assert.equal(store.getState().direction, 'auto');

  await store.cycleDirection();
  assert.equal(store.getState().direction, 'en-id');

  await store.cycleDirection();
  assert.equal(store.getState().direction, 'id-en');

  await store.cycleDirection();
  assert.equal(store.getState().direction, 'auto');

  await store.switchAndSearch('id-en', 'makan');
  assert.equal(store.getState().direction, 'id-en');
  assert.equal(store.getState().query, 'makan');
  assert.deepEqual(calls.at(-1), { query: 'makan', direction: 'id-en', recordHistory: true });
});

test('test_mock_api_supports_modern_entries_and_alternate_lang_match', async () => {
  const api = createMockApi();
  assert.equal((await api.getSettings()).clipboard_monitor, true, 'clipboard monitor must be enabled by default');
  for (const term of ['anytime', 'daring', 'gabut']) {
    const res = await api.searchDictionary(term, 'auto', false);
    assert.ok(res.exact_entry, `mockApi must include ${term}`);
    assert.equal(res.alternate_lang_match, null);
  }

  const mismatchId = await api.searchDictionary('makan', 'en-id', false);
  assert.equal(mismatchId.exact_entry, null);
  assert.equal(mismatchId.alternate_lang_match, 'id');

  const mismatchEn = await api.searchDictionary('anytime', 'id-en', false);
  assert.equal(mismatchEn.exact_entry, null);
  assert.equal(mismatchEn.alternate_lang_match, 'en');
});
