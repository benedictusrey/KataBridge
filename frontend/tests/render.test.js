import test from 'node:test';
import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
import { renderApp, renderSheet, renderToolbar } from '../src/render.js';
import { createDialogControllers } from '../src/dialogs.js';
import { createStore } from '../src/state.js';

function createDom() {
  const dom = new JSDOM('<!doctype html><html><body><div id="app"></div></body></html>');
  globalThis.document = dom.window.document;
  globalThis.window = dom.window;
  return dom;
}

function baseState(overrides = {}) {
  return {
    query: '',
    direction: 'auto',
    status: 'idle',
    response: null,
    activeEntry: null,
    errorMessage: '',
    selectedIndex: -1,
    sidebarTab: 'neighbors',
    historySortAlpha: false,
    history: [],
    bookmarks: [],
    customWords: [],
    settings: {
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
    },
    stats: null,
    compactMode: false,
    requestSeq: 0,
    toastMessage: '',
    ...overrides,
  };
}

test('test_renders_four_states_add_word_cta_and_escapes_html', () => {
  const dom = createDom();
  const sheetHost = dom.window.document.createElement('div');
  const actionsTriggered = [];
  const callbacks = {
    onSearch: (q) => actionsTriggered.push({ type: 'search', q }),
    onSelectEntry: (id, origin) => actionsTriggered.push({ type: 'entry', id, origin }),
    onAddMissingWord: (q) => actionsTriggered.push({ type: 'add-word', q }),
    onRetry: () => actionsTriggered.push({ type: 'retry' }),
    onToggleBookmark: () => actionsTriggered.push({ type: 'bookmark' }),
    onCopyPrimary: () => actionsTriggered.push({ type: 'copy' }),
    onEditCustomWord: (entry) => actionsTriggered.push({ type: 'edit', entry }),
  };

  // 1. Loading state
  renderSheet(sheetHost, baseState({ query: 'makan', status: 'loading' }), callbacks);
  assert.ok(sheetHost.querySelector('.sheet-skeleton'), 'loading state renders skeleton lines');

  // 2. Empty state with typo suggestions + 1-click Add '<word>' CTA
  renderSheet(
    sheetHost,
    baseState({
      query: 'makn',
      status: 'empty',
      response: {
        query: 'makn',
        query_norm: 'makn',
        resolved_direction: 'auto',
        resolved_root: null,
        exact_entry: null,
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: ['makan', 'makna'],
      },
    }),
    callbacks
  );
  assert.match(sheetHost.textContent, /makn/);
  const suggestionBtns = sheetHost.querySelectorAll('[data-suggestion]');
  assert.equal(suggestionBtns.length, 2);
  const addMissingBtn = sheetHost.querySelector('[data-action="add-missing-word"]');
  assert.ok(addMissingBtn, 'empty state must render Add word CTA');
  assert.match(addMissingBtn.textContent, /makn/);
  addMissingBtn.click();
  assert.deepEqual(actionsTriggered.at(-1), { type: 'add-word', q: 'makn' });

  // 3. Error state with Retry button
  renderSheet(
    sheetHost,
    baseState({
      query: 'makan',
      status: 'error',
      errorMessage: 'Database connection failed',
    }),
    callbacks
  );
  assert.match(sheetHost.textContent, /Database connection failed/);
  const retryBtn = sheetHost.querySelector('[data-action="retry-search"]');
  assert.ok(retryBtn, 'error state must render Retry button');
  retryBtn.click();
  assert.deepEqual(actionsTriggered.at(-1), { type: 'retry' });

  // 4. Full state with "Showing root: makan", Bahasa Indonesia senses, phrases, and XSS payload check
  const xssPayload = '<img src=x onerror=alert(1)>';
  renderSheet(
    sheetHost,
    baseState({
      query: 'memakan',
      status: 'ready',
      response: {
        query: 'memakan',
        query_norm: 'memakan',
        resolved_direction: 'id-en',
        resolved_root: 'makan',
        exact_entry: null,
        neighbors: [],
        phrases: [
          { text_id: 'makan siang', text_en: 'lunch', source: 'core' },
        ],
        contains: [
          { id: 10, headword: 'makanan', headword_norm: 'makanan', lang: 'id', origin: 'core', preview: 'food' },
        ],
        suggestions: [],
      },
      activeEntry: {
        id: 1,
        headword: `makan ${xssPayload}`,
        headword_norm: 'makan',
        lang: 'id',
        ipa: '/ma.kan/',
        etymology: 'From Proto-Malayic',
        source: 'wiktionary',
        origin: 'core',
        is_bookmarked: false,
        senses: [
          {
            pos: 'v',
            target_lang: 'en',
            definition: `to eat ${xssPayload}`,
            examples: [`Saya makan roti ${xssPayload}`],
            synonyms: ['santap'],
            antonyms: ['puasa'],
            tags: ['formal'],
            origin: 'core',
          },
          {
            pos: 'v',
            target_lang: 'id',
            definition: 'memasukkan makanan ke dalam mulut lalu mengunyah dan menelannya',
            examples: [],
            synonyms: [],
            antonyms: [],
            tags: [],
            origin: 'core',
          },
        ],
        forms: [{ form: 'memakan', label: 'active' }],
      },
    }),
    callbacks
  );

  assert.match(sheetHost.textContent, /Showing root:\s*makan/);
  assert.match(sheetHost.textContent, /Arti \(Bahasa Indonesia\)/);
  assert.match(sheetHost.textContent, /makan siang/);
  assert.match(sheetHost.textContent, /lunch/);

  // XSS safety: literal string preserved in textContent, zero injected <img> tags
  assert.equal(sheetHost.querySelector('img'), null, 'XSS payload must never create <img> DOM node');
  assert.ok(sheetHost.textContent.includes(xssPayload), 'literal payload preserved safely as text');
});

test('test_compact_mode_renders_condensed_sheet_and_toggles', () => {
  const dom = createDom();
  const root = dom.window.document.getElementById('app');
  let compactToggles = 0;

  const entry = {
    id: 2,
    headword: 'gabut',
    headword_norm: 'gabut',
    lang: 'id',
    ipa: '/ɡa.but/',
    etymology: 'Slang blend of gaji buta',
    source: 'wiktionary',
    origin: 'core',
    is_bookmarked: true,
    senses: [
      { pos: 'adj', target_lang: 'en', definition: 'bored with nothing to do', examples: ['Ex 1'], synonyms: [], antonyms: [], tags: ['slang'], origin: 'core' },
      { pos: 'adj', target_lang: 'en', definition: 'idle; unoccupied', examples: ['Ex 2'], synonyms: [], antonyms: [], tags: ['colloquial'], origin: 'core' },
      { pos: 'adj', target_lang: 'en', definition: 'aimless', examples: [], synonyms: [], antonyms: [], tags: [], origin: 'core' },
      { pos: 'adj', target_lang: 'en', definition: 'fourth sense hidden in compact mode', examples: [], synonyms: [], antonyms: [], tags: [], origin: 'core' },
      { pos: 'adj', target_lang: 'id', definition: 'tidak ada kerjaan', examples: [], synonyms: [], antonyms: [], tags: [], origin: 'core' },
    ],
    forms: [{ form: 'kegabutan', label: 'noun' }],
  };

  const state = baseState({
    query: 'gabut',
    status: 'ready',
    compactMode: true,
    response: {
      query: 'gabut',
      query_norm: 'gabut',
      resolved_direction: 'id-en',
      resolved_root: null,
      exact_entry: entry,
      neighbors: [
        { id: 1, headword: 'gabus', headword_norm: 'gabus', lang: 'id', origin: 'core', preview: 'cork' },
        { id: 2, headword: 'gabut', headword_norm: 'gabut', lang: 'id', origin: 'core', preview: 'bored' },
      ],
      phrases: [
        { text_id: 'lagi gabut', text_en: 'feeling bored / idle', source: 'core' },
      ],
      contains: [
        { id: 3, headword: 'kegabutan', headword_norm: 'kegabutan', lang: 'id', origin: 'core', preview: 'boredom' },
      ],
      suggestions: [],
    },
    activeEntry: entry,
  });

  renderApp(root, state, {
    onToggleCompact: () => {
      compactToggles += 1;
    },
  });

  assert.equal(root.dataset.compact, 'true');
  const renderedSenses = root.querySelectorAll('.sense-item');
  assert.ok(renderedSenses.length <= 3, `compact mode must show max 3 primary senses, got ${renderedSenses.length}`);
  assert.ok(!root.textContent.includes('fourth sense hidden in compact mode'));
  assert.match(root.textContent, /tidak ada kerjaan/, 'compact mode shows Bahasa Indonesia snippet');
  assert.match(root.textContent, /lagi gabut/, 'compact mode shows matched phrases');

  const compactBtn = root.querySelector('[data-action="toggle-compact"]');
  assert.ok(compactBtn, 'compact toggle button exists');
  compactBtn.click();
  assert.equal(compactToggles, 1);
});

test('test_render_toolbar_preserves_focused_input_value', () => {
  const dom = createDom();
  const toolbar = dom.window.document.createElement('header');
  dom.window.document.body.appendChild(toolbar);

  renderToolbar(toolbar, baseState({ query: 'm' }), {});
  const input = toolbar.querySelector('#search-input');
  assert.ok(input);

  // User focuses the input and continues typing while an earlier debounced search settles with 'm'
  input.focus();
  assert.equal(dom.window.document.activeElement, input);
  input.value = 'makan';

  renderToolbar(toolbar, baseState({ query: 'm' }), {});
  assert.equal(input.value, 'makan', 'focused search input must not be overwritten by older query state');

  // When blurred, syncing state.query updates the input value
  input.blur();
  renderToolbar(toolbar, baseState({ query: 'daring' }), {});
  assert.equal(input.value, 'daring');
});

test('test_dialogs_guard_open_showModal_and_clamp_settings', async () => {
  const dom = new JSDOM(
    '<!doctype html><html><body><div id="app"></div>' +
      '<dialog id="dialog-custom-word"></dialog>' +
      '<dialog id="dialog-settings"></dialog>' +
      '<dialog id="dialog-data"></dialog>' +
      '</body></html>'
  );
  globalThis.document = dom.window.document;
  globalThis.window = dom.window;

  let showModalCalls = 0;
  for (const dlg of dom.window.document.querySelectorAll('dialog')) {
    dlg.showModal = function showModal() {
      if (this.open) {
        const err = new Error('Failed to execute showModal on HTMLDialogElement: The dialog is already open.');
        err.name = 'InvalidStateError';
        throw err;
      }
      showModalCalls += 1;
      this.open = true;
    };
    dlg.close = function close() {
      this.open = false;
    };
  }

  let lastSavedSettings = null;
  const fakeApi = {
    isTauri: false,
    async getSettings() {
      return {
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
    },
    async updateSettings(next) {
      lastSavedSettings = { ...next };
      return lastSavedSettings;
    },
    async listHistory() { return []; },
    async listBookmarks() { return []; },
    async listCustomWords() {
      return [
        {
          id: 7,
          headword: 'sandiwara',
          headword_norm: 'sandiwara',
          lang: 'id',
          ipa: null,
          pos: 'noun',
          target_lang: 'en',
          definition: 'stage play',
          examples: [],
          tags: [],
          updated_at: 1000,
        },
      ];
    },
    async getDictionaryStats() { return null; },
  };

  const store = createStore(fakeApi);
  await store.init();
  const dialogs = createDialogControllers(fakeApi, store);

  // Open custom word dialog, then click Edit inside the already-open dialog
  dialogs.openCustomWordDialog();
  const customDlg = dom.window.document.getElementById('dialog-custom-word');
  assert.equal(customDlg.open, true);
  assert.equal(showModalCalls, 1);

  const editBtn = [...customDlg.querySelectorAll('button')].find((b) => b.textContent === 'Edit');
  assert.ok(editBtn, 'Edit button exists inside custom words list');
  editBtn.click();
  assert.equal(customDlg.open, true);
  assert.equal(showModalCalls, 1, 'showModal must not be called again while dialog is already open');
  assert.equal(customDlg.querySelector('#cw-headword').value, 'sandiwara');
  customDlg.close();

  // Open settings dialog and save out-of-range / negative values
  dialogs.openSettingsDialog();
  const settingsDlg = dom.window.document.getElementById('dialog-settings');
  assert.equal(settingsDlg.open, true);
  settingsDlg.querySelector('#set-opacity').value = '0.1';
  settingsDlg.querySelector('#set-words-before').value = '-5';
  settingsDlg.querySelector('#set-words-after').value = '999';
  settingsDlg.querySelector('#set-max-contains').value = '-2';
  settingsDlg.querySelector('#set-max-history').value = '500';

  const saveBtn = [...settingsDlg.querySelectorAll('button')].find((b) => b.textContent === 'Save settings');
  assert.ok(saveBtn);
  saveBtn.click();
  await new Promise((r) => setTimeout(r, 0));

  assert.ok(lastSavedSettings, 'updateSettings must have been called');
  assert.equal(lastSavedSettings.opacity, 0.5);
  assert.equal(lastSavedSettings.words_before, 0);
  assert.equal(lastSavedSettings.words_after, 50);
  assert.equal(lastSavedSettings.max_contains, 0);
  assert.equal(lastSavedSettings.max_history, 200);
});
