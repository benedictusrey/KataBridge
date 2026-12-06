import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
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

test('test_empty_state_renders_alternate_lang_switch_and_suggestions', () => {
  const dom = createDom();
  const sheetHost = dom.window.document.createElement('div');
  const triggered = [];
  const callbacks = {
    onSearch: (q) => triggered.push({ type: 'search', q }),
    onAddMissingWord: (q) => triggered.push({ type: 'add', q }),
    onSwitchAndSearch: (dir, q) => triggered.push({ type: 'switch', dir, q }),
  };

  renderSheet(
    sheetHost,
    baseState({
      query: 'makan',
      direction: 'en-id',
      status: 'empty',
      response: {
        query: 'makan',
        query_norm: 'makan',
        resolved_direction: 'en-id',
        resolved_root: null,
        exact_entry: null,
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: ['make'],
        alternate_lang_match: 'id',
      },
    }),
    callbacks
  );

  const switchBtn = sheetHost.querySelector('[data-action="switch-lang-search"]');
  assert.ok(switchBtn, 'empty state must render alternate-language switch CTA');
  assert.ok(switchBtn.classList.contains('btn--primary'), 'switch CTA must be primary when present');
  assert.match(switchBtn.textContent, /Indonesian/);
  assert.match(switchBtn.textContent, /makan/);

  const addBtn = sheetHost.querySelector('[data-action="add-missing-word"]');
  assert.ok(addBtn, 'Add custom word CTA must still exist');
  assert.equal(addBtn.classList.contains('btn--primary'), false, 'Add CTA must be secondary when switch CTA or suggestions exist');

  const sugBtn = sheetHost.querySelector('[data-suggestion="make"]');
  assert.ok(sugBtn, 'suggestion chip must render');
  sugBtn.click();
  assert.deepEqual(triggered.at(-1), { type: 'search', q: 'make' });

  switchBtn.click();
  assert.deepEqual(triggered.at(-1), { type: 'switch', dir: 'id-en', q: 'makan' });

  // Also test en alternate match
  renderSheet(
    sheetHost,
    baseState({
      query: 'anytime',
      direction: 'id-en',
      status: 'empty',
      response: {
        query: 'anytime',
        query_norm: 'anytime',
        resolved_direction: 'id-en',
        resolved_root: null,
        exact_entry: null,
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: [],
        alternate_lang_match: 'en',
      },
    }),
    callbacks
  );
  const switchEnBtn = sheetHost.querySelector('[data-action="switch-lang-search"]');
  assert.ok(switchEnBtn);
  assert.match(switchEnBtn.textContent, /English/);
  switchEnBtn.click();
  assert.deepEqual(triggered.at(-1), { type: 'switch', dir: 'en-id', q: 'anytime' });
});

test('test_compact_toolbar_has_dir_cycle_button_and_hidden_attr_respected', async () => {
  const baseCss = readFileSync(
    fileURLToPath(new URL('../styles/base.css', import.meta.url)),
    'utf8'
  );
  const appCss = readFileSync(
    fileURLToPath(new URL('../styles/app.css', import.meta.url)),
    'utf8'
  );
  assert.match(baseCss, /\[hidden\]\s*\{[^}]*display:\s*none\s*!important/i, 'base.css must force [hidden] { display: none !important }');
  assert.match(appCss, /\[data-compact="true"\]\s+\.dir-cycle-btn\s*\{[^}]*display:\s*inline-flex/i, 'app.css must display .dir-cycle-btn in compact mode');

  const dom = new JSDOM(
    `<!doctype html><html><head><style>${baseCss}\n${appCss}</style></head><body><div id="app"></div>` +
      '<dialog id="dialog-custom-word"></dialog>' +
      '<dialog id="dialog-settings"></dialog>' +
      '<dialog id="dialog-data"></dialog>' +
      '</body></html>'
  );
  globalThis.document = dom.window.document;
  globalThis.window = dom.window;

  for (const dlg of dom.window.document.querySelectorAll('dialog')) {
    dlg.showModal = function showModal() { this.open = true; };
    dlg.close = function close() { this.open = false; };
  }

  let cycles = 0;
  let themeToggles = 0;
  const toolbar = dom.window.document.createElement('header');
  toolbar.id = 'toolbar';
  dom.window.document.getElementById('app').appendChild(toolbar);

  renderToolbar(toolbar, baseState({ direction: 'auto', compactMode: true }), {
    onCycleDirection: () => { cycles += 1; },
    onToggleTheme: () => { themeToggles += 1; },
  });

  const cycleBtn = toolbar.querySelector('.dir-cycle-btn[data-action="cycle-direction"]');
  assert.ok(cycleBtn, 'compact toolbar must include .dir-cycle-btn');
  assert.equal(cycleBtn.textContent, 'Auto');
  cycleBtn.click();
  assert.equal(cycles, 1);

  renderToolbar(toolbar, baseState({ direction: 'en-id', compactMode: true }), {});
  assert.equal(cycleBtn.textContent, 'En-Id');
  renderToolbar(toolbar, baseState({ direction: 'id-en', compactMode: true }), {});
  assert.equal(cycleBtn.textContent, 'Id-En');

  const themeBtn = toolbar.querySelector('[data-action="toggle-theme"]');
  assert.ok(themeBtn, 'toolbar must include theme toggle button');
  themeBtn.click();
  assert.equal(themeToggles, 1);

  // Verify [hidden] on Apply update inside Data dialog stays hidden with CSS computed style
  const fakeApi = {
    isTauri: false,
    async getSettings() { return baseState().settings; },
    async listHistory() { return []; },
    async listBookmarks() { return []; },
    async listCustomWords() { return []; },
    async getDictionaryStats() {
      return {
        entries_total: 10,
        entries_en: 5,
        entries_id: 5,
        senses_total: 12,
        senses_id_mono: 4,
        forms: 2,
        phrases: 1,
        spell_lexicon: 10,
        build_date: '2026-12-05',
        profile: 'full',
        edition: 'full',
        licenses_summary: 'MIT',
        user_entries: 0,
        imported_entries: 0,
        imported_phrases: 0,
        active_core_path: 'outputs/katabridge-core.db',
        data_dir: 'data',
      };
    },
  };
  const store = createStore(fakeApi);
  await store.init();
  const dialogs = createDialogControllers(fakeApi, store);
  await dialogs.openDataDialog();

  const dataDlg = dom.window.document.getElementById('dialog-data');
  const applyBtn = [...dataDlg.querySelectorAll('button')].find((b) => b.textContent === 'Apply update');
  assert.ok(applyBtn, 'Apply update button exists in data dialog');
  assert.equal(applyBtn.hidden, true);
  assert.equal(dom.window.getComputedStyle(applyBtn).display, 'none', 'Apply update with hidden=true must compute to display: none');
  assert.match(dataDlg.textContent, /full/, 'data dialog cleanly renders stats edition');
});

test('test_zero_kamus_strings_in_frontend', () => {
  const frontendRoot = fileURLToPath(new URL('..', import.meta.url));
  const files = [];
  function walk(dir) {
    for (const entry of readdirSync(dir)) {
      if (entry === 'node_modules' || entry === 'dist') continue;
      const full = join(dir, entry);
      if (statSync(full).isDirectory()) walk(full);
      else if (/\.(js|html|css)$/i.test(entry)) files.push(full);
    }
  }
  walk(frontendRoot);

  for (const file of files) {
    if (file.endsWith('render.test.js')) continue;
    const content = readFileSync(file, 'utf8');
    assert.equal(/kamus/i.test(content), false, `Found forbidden "kamus" reference in ${file}`);
  }
});

test('test_en_entry_renders_kbbi_v6_plate_and_separates_english_defs', () => {
  const dom = createDom();
  const sheetHost = dom.window.document.createElement('section');
  const searched = [];
  const xssSnippet = '<img src=x onerror=alert(1)>';

  const enEntry = {
    id: 42,
    headword: 'anytime',
    headword_norm: 'anytime',
    lang: 'en',
    ipa: '/ˈɛn.i.taɪm/',
    etymology: 'From any + time.',
    source: 'enwiktionary',
    origin: 'core',
    is_bookmarked: false,
    senses: [
      {
        pos: 'adv',
        target_lang: 'id',
        definition: 'kapan saja; sewaktu-waktu',
        examples: ['Drop by anytime.'],
        synonyms: ['whenever'],
        antonyms: [],
        tags: [],
        origin: 'core',
        source: 'enwiktionary',
      },
      {
        pos: 'adv',
        target_lang: 'en',
        definition: 'at any time; whenever',
        examples: ['Call me anytime you need help.'],
        synonyms: [],
        antonyms: [],
        tags: [],
        origin: 'core',
        source: 'enwiktionary',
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
            definition: `pada suatu waktu; kapan saja ${xssSnippet}`,
            examples: ['Sewaktu-waktu dapat berubah.'],
            tags: ['cak'],
            source: 'kbbi_v6',
          },
          {
            pos: 'adv',
            definition: 'arti kedua KBBI VI',
            examples: [],
            tags: [],
            source: 'kbbi_v6',
          },
          {
            pos: 'adv',
            definition: 'arti ketiga tersembunyi di compact mode',
            examples: [],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
      {
        term: 'kapan',
        headword: 'kapan',
        ipa: null,
        source: 'kbbi_v6',
        senses: [
          {
            pos: 'pron',
            definition: 'kata tanya untuk menanyakan waktu',
            examples: [],
            tags: [],
            source: 'kbbi_v6',
          },
        ],
      },
    ],
  };

  renderSheet(
    sheetHost,
    baseState({
      query: 'anytime',
      status: 'ready',
      response: {
        query: 'anytime',
        query_norm: 'anytime',
        resolved_direction: 'en-id',
        resolved_root: null,
        exact_entry: enEntry,
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: [],
      },
      activeEntry: enEntry,
    }),
    { onSearch: (term) => searched.push(term) }
  );

  const kbbiPlate = sheetHost.querySelector('.kbbi-plate');
  assert.ok(kbbiPlate, 'EN entry renders .kbbi-plate when kbbi_explanations are present');
  assert.match(kbbiPlate.textContent, /Penjelasan Bahasa Indonesia \(KBBI VI\)/);
  assert.ok(kbbiPlate.querySelector('.kbbi-badge')?.textContent === 'KBBI VI');
  assert.equal(sheetHost.querySelector('img'), null, 'XSS inside KBBI VI definition must not render <img>');
  assert.ok(kbbiPlate.textContent.includes(xssSnippet), 'XSS string escaped safely as text');

  const kbbiButtons = kbbiPlate.querySelectorAll('.kbbi-term-btn');
  assert.equal(kbbiButtons.length, 2, 'full mode shows all hydrated KBBI groups');
  kbbiButtons[0].click();
  assert.deepEqual(searched, ['sewaktu-waktu'], 'clicking KBBI term button triggers search');

  const enSection = sheetHost.querySelector('.en-defs-section');
  assert.ok(enSection, 'English monolingual definitions are separated into .en-defs-section');
  assert.match(enSection.textContent, /English definitions/);
  assert.match(enSection.textContent, /at any time; whenever/);

  // Primary translations appear before .kbbi-plate, which appears before .en-defs-section
  const htmlOrder = sheetHost.innerHTML;
  assert.ok(
    htmlOrder.indexOf('kapan saja; sewaktu-waktu') < htmlOrder.indexOf('kbbi-plate') &&
      htmlOrder.indexOf('kbbi-plate') < htmlOrder.indexOf('en-defs-section'),
    'sheet order: ID translations -> KBBI VI plate -> English definitions'
  );

  // Compact mode caps KBBI plate to 1 term, 2 senses, and hides .en-defs-section
  renderSheet(
    sheetHost,
    baseState({
      query: 'anytime',
      status: 'ready',
      compactMode: true,
      response: {
        query: 'anytime',
        query_norm: 'anytime',
        resolved_direction: 'en-id',
        resolved_root: null,
        exact_entry: enEntry,
        neighbors: [],
        phrases: [],
        contains: [],
        suggestions: [],
      },
      activeEntry: enEntry,
    }),
    {}
  );
  assert.equal(sheetHost.querySelectorAll('.kbbi-group').length, 1, 'compact mode shows 1 KBBI group');
  assert.equal(
    sheetHost.querySelectorAll('.kbbi-sense-list .mono-sense-item').length,
    2,
    'compact mode caps KBBI senses to 2'
  );
  assert.equal(sheetHost.querySelector('.en-defs-section'), null, 'compact mode hides English defs when KBBI VI plate is shown');

  // Expanding compact-more populates full KBBI groups and English definitions on demand
  const details = sheetHost.querySelector('details.compact-more');
  assert.ok(details, 'compact mode includes progressive disclosure details');
  details.open = true;
  details.dispatchEvent(new dom.window.Event('toggle'));
  assert.ok(details.querySelector('.en-defs-section'), 'expanded compact-more reveals English definitions');
  assert.ok(details.textContent.includes('arti ketiga tersembunyi di compact mode'), 'expanded compact-more reveals remaining KBBI senses');
});

test('test_humanized_sources_css_hygiene_and_compact_idle_statusbar', () => {
  const tokensCss = readFileSync(fileURLToPath(new URL('../styles/tokens.css', import.meta.url)), 'utf8');
  const appCss = readFileSync(fileURLToPath(new URL('../styles/app.css', import.meta.url)), 'utf8');

  assert.match(tokensCss, /\[data-mode="dark"\][\s\S]*color-scheme:\s*dark/i);
  assert.match(appCss, /::-webkit-search-cancel-button/, 'app.css suppresses native search cancel icon');

  const dom = new JSDOM(
    `<!doctype html><html><head><style>${tokensCss}\n${appCss}</style></head><body><div id="app"></div></body></html>`
  );
  globalThis.document = dom.window.document;
  globalThis.window = dom.window;
  const root = dom.window.document.getElementById('app');

  const searched = [];
  let compactToggles = 0;

  // 1. Humanized source label (no snake_case identifiers in Full Mode sheet)
  renderApp(
    root,
    baseState({
      status: 'ready',
      query: 'as',
      activeEntry: {
        id: 1,
        headword: 'as',
        headword_norm: 'as',
        lang: 'en',
        ipa: '/əz/',
        source: 'wordnet_en_30,enwiktionary,kbbi_v6',
        origin: 'core',
        is_bookmarked: false,
        senses: [{ pos: 'adv', target_lang: 'id', definition: 'sebagai', examples: [], synonyms: [], antonyms: [], tags: [], origin: 'core' }],
        forms: [],
      },
      response: { query: 'as', query_norm: 'as', resolved_direction: 'en-id', neighbors: [], phrases: [], contains: [], suggestions: [] },
    }),
    {}
  );
  const srcText = root.querySelector('.sheet-source')?.textContent || '';
  assert.equal(srcText, 'WordNet, Wiktionary, KBBI VI');
  assert.ok(!root.textContent.includes('wordnet_en_30'));

  // 2. Compact idle mode shows Recent/Saved quick chips, keeps theme toggle visible, and renders status toast + Full mode CTA
  renderApp(
    root,
    baseState({
      status: 'idle',
      compactMode: true,
      history: [{ query: 'algorithm', query_norm: 'algorithm', lang: 'en-id', searched_at: 1 }],
      bookmarks: [{ headword: 'daring', headword_norm: 'daring', lang: 'id', created_at: 2 }],
      toastMessage: 'Copied primary translation',
    }),
    {
      onSearch: (q) => searched.push(q),
      onToggleCompact: () => { compactToggles += 1; },
    }
  );

  assert.match(root.textContent, /Recent/);
  assert.match(root.textContent, /Saved/);
  const themeBtn = root.querySelector('[data-action="toggle-theme"]');
  assert.notEqual(dom.window.getComputedStyle(themeBtn).display, 'none', 'theme toggle remains visible in compact mode');
  const statusbar = root.querySelector('#statusbar');
  assert.notEqual(dom.window.getComputedStyle(statusbar).display, 'none', 'compact statusbar remains visible for toast & quick exit');
  assert.match(statusbar.textContent, /Copied primary translation/);

  const algoChip = [...root.querySelectorAll('.compact-quick-block .word-link')].find((b) => b.textContent === 'algorithm');
  assert.ok(algoChip);
  algoChip.click();
  assert.deepEqual(searched, ['algorithm']);

  const expandBtn = statusbar.querySelector('[data-action="expand-from-status"]');
  assert.ok(expandBtn);
  expandBtn.click();
  assert.equal(compactToggles, 1);
});

test('test_brand_icon_about_dialog_and_enhanced_settings_reset', async () => {
  const dom = new JSDOM(
    '<!doctype html><html><body><div id="app"></div>' +
      '<dialog id="dialog-custom-word"></dialog>' +
      '<dialog id="dialog-settings"></dialog>' +
      '<dialog id="dialog-data"></dialog>' +
      '<dialog id="dialog-about"></dialog>' +
      '</body></html>'
  );
  globalThis.document = dom.window.document;
  globalThis.window = dom.window;

  for (const dlg of dom.window.document.querySelectorAll('dialog')) {
    dlg.showModal = function showModal() { this.open = true; };
    dlg.close = function close() { this.open = false; };
  }

  let aboutOpened = 0;
  const root = dom.window.document.getElementById('app');
  renderApp(root, baseState({ compactMode: false }), {
    onOpenAbout: () => { aboutOpened += 1; },
  });

  const brandIcon = root.querySelector('.brand-mark .wordmark-icon');
  assert.ok(brandIcon, 'toolbar renders KataBridge brand icon');
  assert.match(brandIcon.getAttribute('src') || '', /icon\.png/);

  const aboutBtn = root.querySelector('[data-action="open-about"]');
  assert.ok(aboutBtn, 'toolbar includes About KataBridge icon button');
  aboutBtn.click();
  assert.equal(aboutOpened, 1);

  const externalOpened = [];
  const fakeApi = {
    isTauri: false,
    async getSettings() { return { theme: 'dark', clipboard_monitor: false, opacity: 0.75 }; },
    async updateSettings(next) { return next; },
    async listHistory() { return []; },
    async listBookmarks() { return []; },
    async listCustomWords() { return []; },
    async openExternalUrl(url) { externalOpened.push(url); },
    async getDictionaryStats() {
      return { entries_total: 489099, entries_en: 247611, entries_id: 241488, senses_kbbi_v6: 230054, phrases: 34022, forms: 432118, profile: 'full' };
    },
  };
  const store = createStore(fakeApi);
  await store.init();
  const dialogs = createDialogControllers(fakeApi, store);

  await dialogs.openAboutDialog();
  const aboutDlg = dom.window.document.getElementById('dialog-about');
  assert.equal(aboutDlg.open, true);
  assert.match(aboutDlg.textContent, /About KataBridge/);
  assert.match(aboutDlg.textContent, /v1\.1\.0/);
  assert.equal(/definisi/i.test(aboutDlg.textContent), false);
  assert.match(aboutDlg.textContent, /github\.com\/benedictusrey/);
  assert.match(aboutDlg.textContent, /MIT License/);
  assert.match(aboutDlg.textContent, /Tauri v2/);
  assert.match(aboutDlg.textContent, /1040×700/);
  assert.match(aboutDlg.textContent, /500×400/);
  assert.match(aboutDlg.textContent, /489,099/);
  assert.ok(aboutDlg.querySelector('.about-icon'), 'About dialog renders KataBridge icon');
  const ghLink = aboutDlg.querySelector('[data-action="open-github"]');
  assert.ok(ghLink, 'About dialog includes GitHub profile link');
  assert.equal(ghLink.href, 'https://github.com/benedictusrey');
  ghLink.click();
  assert.deepEqual(externalOpened, ['https://github.com/benedictusrey']);
  aboutDlg.close();

  dialogs.openSettingsDialog();
  const settingsDlg = dom.window.document.getElementById('dialog-settings');
  assert.equal(settingsDlg.open, true);
  assert.equal(settingsDlg.querySelectorAll('.settings-section').length, 3, 'Settings organized into 3 clean Almanac sections');
  assert.equal(settingsDlg.querySelector('#set-clip').checked, false);

  const resetBtn = settingsDlg.querySelector('[data-action="reset-settings-defaults"]');
  assert.ok(resetBtn, 'Settings dialog includes Reset defaults button');
  resetBtn.click();
  assert.equal(settingsDlg.querySelector('#set-theme').value, 'system');
  assert.equal(settingsDlg.querySelector('#set-clip').checked, true, 'reset restores clipboard_monitor default to true');
  assert.equal(settingsDlg.querySelector('.range-value').textContent, '100%');
});
