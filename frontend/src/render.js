import { createIcon } from './icons.js';

const POS_LABELS = {
  n: 'noun',
  noun: 'noun',
  v: 'verb',
  verb: 'verb',
  vt: 'transitive verb',
  vi: 'intransitive verb',
  adj: 'adjective',
  adjective: 'adjective',
  adv: 'adverb',
  adverb: 'adverb',
  prep: 'preposition',
  preposition: 'preposition',
  pron: 'pronoun',
  pronoun: 'pronoun',
  conj: 'conjunction',
  conjunction: 'conjunction',
  interj: 'interjection',
  interjection: 'interjection',
  num: 'numeral',
  det: 'determiner',
  part: 'particle',
  phr: 'phrase',
  phrase: 'phrase',
};

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

function expandPos(pos) {
  if (!pos) return '';
  const key = pos.trim().toLowerCase();
  return POS_LABELS[key] || pos.trim();
}

function formatDirectionLabel(dir, lang) {
  if (dir === 'en-id' || lang === 'en') return 'English to Indonesian';
  if (dir === 'id-en' || lang === 'id') return 'Indonesian to English';
  return 'Bilingual';
}

function directionShortLabel(dir) {
  if (dir === 'en-id') return 'En-Id';
  if (dir === 'id-en') return 'Id-En';
  return 'Auto';
}

function isDarkThemeActive(state) {
  const pref = state.settings?.theme;
  if (pref === 'dark') return true;
  if (pref === 'light') return false;
  if (typeof document !== 'undefined' && document.documentElement?.dataset?.mode === 'dark') {
    return true;
  }
  if (typeof document !== 'undefined' && document.documentElement?.dataset?.mode === 'light') {
    return false;
  }
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
  }
  return false;
}

const SOURCE_LABELS = {
  kbbi_v6: 'KBBI VI',
  enwiktionary: 'Wiktionary',
  idwiktionary: 'Wiktionary',
  wiktionary: 'Wiktionary',
  wordnet_en_30: 'WordNet',
  wordnet_bahasa: 'WordNet',
  katabridge_modern: 'Modern Lexicon',
};

function formatOriginLabel(origin, source) {
  if (origin === 'user') return 'Custom entry';
  const raw = origin === 'imported' ? source || 'Imported' : source || 'Core lexicon';
  const labels = [];
  for (const part of String(raw).split(',')) {
    const token = part.trim();
    if (!token) continue;
    const mapped = SOURCE_LABELS[token] || token;
    if (!labels.includes(mapped)) labels.push(mapped);
  }
  return labels.length > 0 ? labels.join(', ') : origin === 'imported' ? 'Imported' : 'Core lexicon';
}

function createActionButton({ label, iconName, className = 'btn', pressed, title, dataset = {}, onClick }) {
  const btn = el('button', className);
  btn.type = 'button';
  if (iconName) btn.appendChild(createIcon(iconName));
  if (label) btn.appendChild(el('span', null, label));
  if (pressed !== undefined) btn.setAttribute('aria-pressed', pressed ? 'true' : 'false');
  if (title) {
    btn.title = title;
    btn.setAttribute('aria-label', title);
  }
  for (const [k, v] of Object.entries(dataset)) {
    btn.dataset[k] = v;
  }
  if (onClick) btn.addEventListener('click', onClick);
  return btn;
}

/**
 * Render the top toolbar once or update its control states without breaking search input focus.
 */
export function renderToolbar(container, state, callbacks = {}) {
  let input = container.querySelector('#search-input');
  if (!input) {
    container.replaceChildren();

    const brandMark = el('div', 'brand-mark');
    const brandIcon = el('img', 'wordmark-icon');
    brandIcon.src = '/icon.png';
    brandIcon.alt = '';
    brandIcon.width = 22;
    brandIcon.height = 22;
    brandIcon.decoding = 'async';
    brandMark.appendChild(brandIcon);
    brandMark.appendChild(el('span', 'wordmark', 'KataBridge'));
    container.appendChild(brandMark);

    const searchWrap = el('div', 'search-wrap');
    const searchIcon = el('span', 'search-icon');
    searchIcon.appendChild(createIcon('search'));
    searchWrap.appendChild(searchIcon);

    input = el('input', 'search-input');
    input.id = 'search-input';
    input.type = 'search';
    input.autocomplete = 'off';
    input.spellcheck = false;
    input.placeholder = 'Look up English or Indonesian word (Ctrl+K)';
    input.setAttribute('aria-label', 'Search dictionary');
    input.addEventListener('input', (e) => callbacks.onQueryInput?.(e.target.value));
    input.addEventListener('keydown', (e) => callbacks.onSearchKeyDown?.(e));
    searchWrap.appendChild(input);

    const clearBtn = createActionButton({
      iconName: 'close',
      className: 'search-clear',
      title: 'Clear search',
      dataset: { action: 'clear-search' },
      onClick: () => callbacks.onClearSearch?.(),
    });
    searchWrap.appendChild(clearBtn);
    container.appendChild(searchWrap);

    const dirGroup = el('div', 'dir-group');
    dirGroup.setAttribute('role', 'group');
    dirGroup.setAttribute('aria-label', 'Lookup direction');
    for (const [val, text] of [
      ['auto', 'Auto'],
      ['en-id', 'En-Id'],
      ['id-en', 'Id-En'],
    ]) {
      const dirBtn = createActionButton({
        label: text,
        className: 'dir-btn',
        pressed: state.direction === val,
        dataset: { direction: val },
        onClick: () => callbacks.onSetDirection?.(val),
      });
      dirGroup.appendChild(dirBtn);
    }
    container.appendChild(dirGroup);

    const dirCycleBtn = createActionButton({
      label: directionShortLabel(state.direction),
      className: 'dir-cycle-btn',
      title: 'Cycle lookup direction',
      dataset: { action: 'cycle-direction' },
      onClick: () => callbacks.onCycleDirection?.(),
    });
    container.appendChild(dirCycleBtn);

    const actions = el('div', 'toolbar-actions');
    actions.appendChild(
      createActionButton({
        iconName: 'plus',
        className: 'icon-btn',
        title: 'Add custom word',
        dataset: { action: 'open-custom-word' },
        onClick: () => callbacks.onOpenCustomWord?.(),
      })
    );
    actions.appendChild(
      createActionButton({
        iconName: 'clipboard',
        className: 'icon-btn',
        pressed: Boolean(state.settings?.clipboard_monitor),
        title: 'Toggle clipboard monitor (Ctrl+Shift+C)',
        dataset: { action: 'toggle-clipboard' },
        onClick: () => callbacks.onToggleClipboard?.(),
      })
    );
    actions.appendChild(
      createActionButton({
        iconName: state.compactMode ? 'expand' : 'compact',
        className: 'icon-btn',
        pressed: Boolean(state.compactMode),
        title: 'Toggle compact mode (Ctrl+Shift+M)',
        dataset: { action: 'toggle-compact' },
        onClick: () => callbacks.onToggleCompact?.(),
      })
    );
    actions.appendChild(
      createActionButton({
        iconName: 'database',
        className: 'icon-btn',
        title: 'Vocabulary data and updates',
        dataset: { action: 'open-data' },
        onClick: () => callbacks.onOpenData?.(),
      })
    );
    actions.appendChild(
      createActionButton({
        iconName: isDarkThemeActive(state) ? 'sun' : 'moon',
        className: 'icon-btn',
        title: 'Toggle light or dark theme',
        dataset: { action: 'toggle-theme' },
        onClick: () => callbacks.onToggleTheme?.(),
      })
    );
    actions.appendChild(
      createActionButton({
        iconName: 'settings',
        className: 'icon-btn',
        title: 'Settings',
        dataset: { action: 'open-settings' },
        onClick: () => callbacks.onOpenSettings?.(),
      })
    );
    actions.appendChild(
      createActionButton({
        iconName: 'info',
        className: 'icon-btn',
        title: 'About KataBridge',
        dataset: { action: 'open-about' },
        onClick: () => callbacks.onOpenAbout?.(),
      })
    );
    container.appendChild(actions);
  }

  if (input.ownerDocument.activeElement !== input && input.value !== (state.query || '')) {
    input.value = state.query || '';
  }

  const clearBtn = container.querySelector('[data-action="clear-search"]');
  if (clearBtn) {
    clearBtn.hidden = !state.query;
  }

  for (const btn of container.querySelectorAll('[data-direction]')) {
    btn.setAttribute('aria-pressed', btn.dataset.direction === state.direction ? 'true' : 'false');
  }

  const cycleBtn = container.querySelector('[data-action="cycle-direction"]');
  if (cycleBtn) {
    cycleBtn.textContent = directionShortLabel(state.direction);
  }

  const clipBtn = container.querySelector('[data-action="toggle-clipboard"]');
  if (clipBtn) {
    clipBtn.setAttribute('aria-pressed', state.settings?.clipboard_monitor ? 'true' : 'false');
  }

  const compactBtn = container.querySelector('[data-action="toggle-compact"]');
  if (compactBtn) {
    compactBtn.setAttribute('aria-pressed', state.compactMode ? 'true' : 'false');
    compactBtn.replaceChildren(createIcon(state.compactMode ? 'expand' : 'compact'));
  }

  const themeBtn = container.querySelector('[data-action="toggle-theme"]');
  if (themeBtn) {
    themeBtn.replaceChildren(createIcon(isDarkThemeActive(state) ? 'sun' : 'moon'));
  }
}

/**
 * Render the left index rail (Neighbors, Recent, Bookmarks).
 */
export function renderSidebar(container, state, callbacks = {}) {
  container.replaceChildren();

  const tabs = el('div', 'rail-tabs');
  tabs.setAttribute('role', 'tablist');
  tabs.setAttribute('aria-label', 'Index views');
  for (const [id, label] of [
    ['neighbors', 'Index'],
    ['history', 'Recent'],
    ['bookmarks', 'Saved'],
  ]) {
    const tabBtn = el('button', 'rail-tab', label);
    tabBtn.type = 'button';
    tabBtn.setAttribute('role', 'tab');
    tabBtn.setAttribute('aria-selected', state.sidebarTab === id ? 'true' : 'false');
    tabBtn.dataset.tab = id;
    tabBtn.addEventListener('click', () => callbacks.onSetSidebarTab?.(id));
    tabs.appendChild(tabBtn);
  }
  container.appendChild(tabs);

  const body = el('div', 'rail-body');

  if (state.sidebarTab === 'neighbors') {
    const neighbors = state.response?.neighbors || [];
    if (neighbors.length === 0) {
      body.appendChild(el('p', 'rail-empty', 'Type a word to view its alphabetical neighborhood.'));
    } else {
      const list = el('ul', 'rail-list');
      neighbors.forEach((item, idx) => {
        const li = el('li');
        const btn = el('button', 'rail-item-btn');
        btn.type = 'button';
        btn.setAttribute('aria-current', idx === state.selectedIndex ? 'true' : 'false');
        btn.addEventListener('click', () => callbacks.onSelectEntry?.(item.id, item.origin));

        const head = el('div', 'rail-item-head');
        head.appendChild(el('span', 'rail-item-word', item.headword));
        head.appendChild(el('span', 'rail-item-meta', item.lang));
        btn.appendChild(head);

        if (item.preview) {
          btn.appendChild(el('span', 'rail-item-preview', item.preview));
        }
        li.appendChild(btn);
        list.appendChild(li);
      });
      body.appendChild(list);
    }
  } else if (state.sidebarTab === 'history') {
    const controls = el('div', 'rail-controls');
    controls.appendChild(
      createActionButton({
        label: state.historySortAlpha ? 'Sort: A-Z' : 'Sort: Recent',
        className: 'btn btn--ghost',
        onClick: () => callbacks.onToggleHistorySort?.(!state.historySortAlpha),
      })
    );
    controls.appendChild(
      createActionButton({
        label: 'Clear',
        iconName: 'trash',
        className: 'btn btn--ghost',
        disabled: (state.history || []).length === 0,
        onClick: () => callbacks.onClearHistory?.(),
      })
    );
    body.appendChild(controls);

    if (!state.history || state.history.length === 0) {
      body.appendChild(el('p', 'rail-empty', 'No recent lookups yet.'));
    } else {
      const list = el('ul', 'rail-list');
      for (const item of state.history) {
        const li = el('li');
        const btn = el('button', 'rail-item-btn');
        btn.type = 'button';
        btn.addEventListener('click', () => callbacks.onSearch?.(item.query));
        const head = el('div', 'rail-item-head');
        head.appendChild(el('span', 'rail-item-word', item.query));
        head.appendChild(el('span', 'rail-item-meta', item.lang));
        btn.appendChild(head);
        li.appendChild(btn);
        list.appendChild(li);
      }
      body.appendChild(list);
    }
  } else {
    if (!state.bookmarks || state.bookmarks.length === 0) {
      body.appendChild(el('p', 'rail-empty', 'Saved words appear here.'));
    } else {
      const list = el('ul', 'rail-list');
      for (const item of state.bookmarks) {
        const li = el('li');
        const btn = el('button', 'rail-item-btn');
        btn.type = 'button';
        btn.addEventListener('click', () => callbacks.onSearch?.(item.headword));
        const head = el('div', 'rail-item-head');
        head.appendChild(el('span', 'rail-item-word', item.headword));
        head.appendChild(el('span', 'rail-item-meta', item.lang));
        btn.appendChild(head);
        li.appendChild(btn);
        list.appendChild(li);
      }
      body.appendChild(list);
    }
  }

  container.appendChild(body);
}

function renderSenseList(
  senses,
  {
    listClass = 'sense-list',
    itemClass = 'sense-item',
    showMeta = true,
    showExamples = true,
    showLinks = true,
    showSourceBadge = true,
    callbacks = {},
  }
) {
  const ol = el('ol', listClass);
  senses.forEach((sense, idx) => {
    const li = el('li', itemClass);
    li.appendChild(el('span', 'sense-num', `${idx + 1}.`));

    const body = el('div', 'sense-body');
    const hasKbbiBadge = showSourceBadge && sense.source === 'kbbi_v6';
    if (showMeta && (sense.pos || hasKbbiBadge || (sense.tags && sense.tags.length > 0))) {
      const meta = el('div', 'sense-meta');
      if (sense.pos) {
        meta.appendChild(el('span', 'sense-pos', expandPos(sense.pos)));
      }
      if (hasKbbiBadge) {
        meta.appendChild(el('span', 'kbbi-badge', 'KBBI VI'));
      }
      for (const tag of sense.tags || []) {
        meta.appendChild(el('span', 'tag', tag));
      }
      body.appendChild(meta);
    }

    body.appendChild(el('p', 'sense-def', sense.definition));

    if (showExamples && sense.examples && sense.examples.length > 0) {
      const exList = el('ul', 'sense-examples');
      for (const ex of sense.examples) {
        exList.appendChild(el('li', 'sense-example', ex));
      }
      body.appendChild(exList);
    }

    if (showLinks && sense.synonyms && sense.synonyms.length > 0) {
      const synRow = el('div', 'sense-links');
      synRow.appendChild(el('span', 'sense-links-label', 'Synonyms:'));
      for (const syn of sense.synonyms) {
        const link = el('button', 'word-link', syn);
        link.type = 'button';
        link.addEventListener('click', () => callbacks.onSearch?.(syn));
        synRow.appendChild(link);
      }
      body.appendChild(synRow);
    }

    if (showLinks && sense.antonyms && sense.antonyms.length > 0) {
      const antRow = el('div', 'sense-links');
      antRow.appendChild(el('span', 'sense-links-label', 'Antonyms:'));
      for (const ant of sense.antonyms) {
        const link = el('button', 'word-link', ant);
        link.type = 'button';
        link.addEventListener('click', () => callbacks.onSearch?.(ant));
        antRow.appendChild(link);
      }
      body.appendChild(antRow);
    }

    li.appendChild(body);
    ol.appendChild(li);
  });
  return ol;
}

function renderPhrasesSection(phrases) {
  const wrap = el('section');
  wrap.appendChild(el('h2', 'section-heading', 'Phrases'));

  const table = el('table', 'phrase-table');
  const thead = el('thead');
  const headRow = el('tr');
  headRow.appendChild(el('th', null, 'Indonesian'));
  headRow.appendChild(el('th', null, 'English'));
  thead.appendChild(headRow);
  table.appendChild(thead);

  const tbody = el('tbody');
  for (const phrase of phrases) {
    const tr = el('tr');
    tr.appendChild(el('td', null, phrase.text_id));
    tr.appendChild(el('td', null, phrase.text_en));
    tbody.appendChild(tr);
  }
  table.appendChild(tbody);
  wrap.appendChild(table);
  return wrap;
}

function renderKbbiPlate(explanations, { compact = false, startIndex = 0, callbacks = {} }) {
  const section = el('section', 'kbbi-plate');
  const hasKbbiSource = explanations.some((item) => item?.source === 'kbbi_v6');
  const headingText = hasKbbiSource
    ? 'Penjelasan Bahasa Indonesia (KBBI VI)'
    : 'Penjelasan Bahasa Indonesia';
  section.setAttribute('aria-label', headingText);
  if (!compact || startIndex === 0) {
    section.appendChild(el('h2', 'kbbi-plate-title', headingText));
  }

  const visibleItems = compact ? explanations.slice(startIndex, startIndex + 1) : explanations;
  for (const item of visibleItems) {
    const group = el('div', 'kbbi-group');
    const termHead = el('div', 'kbbi-term-head');
    const targetQuery = item?.headword || item?.term || '';
    const termBtn = el('button', 'kbbi-term-btn', targetQuery);
    termBtn.type = 'button';
    if (targetQuery) {
      termBtn.addEventListener('click', () => callbacks.onSearch?.(targetQuery));
    }
    termHead.appendChild(termBtn);
    if (item?.ipa) {
      termHead.appendChild(el('span', 'ipa', item.ipa));
    }
    if (item?.source === 'kbbi_v6') {
      termHead.appendChild(el('span', 'kbbi-badge', 'KBBI VI'));
    }
    group.appendChild(termHead);

    const senses = Array.isArray(item?.senses) ? item.senses : [];
    const visibleSenses = compact ? senses.slice(0, 2) : senses;
    if (visibleSenses.length > 0) {
      group.appendChild(
        renderSenseList(visibleSenses, {
          listClass: 'sense-list kbbi-sense-list',
          itemClass: 'mono-sense-item',
          showMeta: true,
          showExamples: !compact,
          showLinks: false,
          showSourceBadge: false,
          callbacks,
        })
      );
    }
    section.appendChild(group);
  }

  return section;
}

/**
 * Render the Printed Lexicon Sheet across all 4 states: loading, empty (idle & no-match), error, and full/compact entry.
 */
export function renderSheet(container, state, callbacks = {}) {
  container.replaceChildren();
  const sheet = el('article', 'sheet');

  if (state.status === 'loading') {
    const skel = el('div', 'sheet-skeleton');
    skel.setAttribute('aria-label', 'Loading dictionary entry');
    skel.appendChild(el('div', 'skel-line skel-line--title'));
    skel.appendChild(el('div', 'skel-line skel-line--short'));
    skel.appendChild(el('div', 'skel-line skel-line--wide'));
    skel.appendChild(el('div', 'skel-line skel-line--mid'));
    skel.appendChild(el('div', 'skel-line skel-line--wide'));
    sheet.appendChild(skel);
    container.appendChild(sheet);
    return;
  }

  if (state.status === 'error') {
    const panel = el('div', 'state-panel');
    panel.appendChild(el('h1', 'state-title', 'Lookup failed'));
    const errBox = el('div', 'error-box', state.errorMessage || 'An unexpected error occurred.');
    panel.appendChild(errBox);
    panel.appendChild(
      createActionButton({
        label: 'Retry',
        className: 'btn btn--primary',
        dataset: { action: 'retry-search' },
        onClick: () => callbacks.onRetry?.(),
      })
    );
    sheet.appendChild(panel);
    container.appendChild(sheet);
    return;
  }

  if (state.status === 'idle') {
    const panel = el('div', 'state-panel');
    panel.appendChild(el('h1', 'state-title', 'Offline Indonesian and English lexicon'));
    const historyItems = Array.isArray(state.history) ? state.history.slice(0, 6) : [];
    const bookmarkItems = Array.isArray(state.bookmarks) ? state.bookmarks.slice(0, 6) : [];
    const hasQuickCompact = Boolean(state.compactMode) && (historyItems.length > 0 || bookmarkItems.length > 0);

    if (!hasQuickCompact) {
      panel.appendChild(
        el(
          'p',
          'state-copy',
          'Type any English or Indonesian word to view bilingual definitions, Indonesian explanations, inflected forms, and phrases.'
        )
      );
    } else {
      if (historyItems.length > 0) {
        const block = el('div', 'compact-quick-block');
        block.appendChild(el('span', 'compact-quick-title', 'Recent'));
        const row = el('div', 'chip-row');
        for (const item of historyItems) {
          const chip = el('button', 'word-link', item.query);
          chip.type = 'button';
          chip.addEventListener('click', () => callbacks.onSearch?.(item.query));
          row.appendChild(chip);
        }
        block.appendChild(row);
        panel.appendChild(block);
      }
      if (bookmarkItems.length > 0) {
        const block = el('div', 'compact-quick-block');
        block.appendChild(el('span', 'compact-quick-title', 'Saved'));
        const row = el('div', 'chip-row');
        for (const item of bookmarkItems) {
          const chip = el('button', 'word-link', item.headword);
          chip.type = 'button';
          chip.addEventListener('click', () => callbacks.onSearch?.(item.headword));
          row.appendChild(chip);
        }
        block.appendChild(row);
        panel.appendChild(block);
      }
    }

    const chips = el('div', 'chip-row');
    for (const sample of ['makan', 'daring', 'gabut', 'anytime', 'doomscroll', 'terima kasih']) {
      const chip = el('button', 'word-link', sample);
      chip.type = 'button';
      chip.addEventListener('click', () => callbacks.onSearch?.(sample));
      chips.appendChild(chip);
    }
    panel.appendChild(chips);
    sheet.appendChild(panel);
    container.appendChild(sheet);
    return;
  }

  const entry = state.activeEntry;
  const response = state.response;
  const phrases = response?.phrases || [];

  if (state.status === 'empty' || (!entry && phrases.length === 0)) {
    const missing = response?.query || state.query || '';
    const panel = el('div', 'state-panel');
    panel.appendChild(el('h1', 'state-title', `No entry found for "${missing}"`));
    panel.appendChild(
      el(
        'p',
        'state-copy',
        'Check spelling, try the root word, or add this term to your personal dictionary.'
      )
    );

    const altLang = response?.alternate_lang_match;
    const hasAltMatch = altLang === 'id' || altLang === 'en';
    if (hasAltMatch) {
      const targetDir = altLang === 'id' ? 'id-en' : 'en-id';
      const switchLabel =
        altLang === 'id'
          ? `Switch to Indonesian → English and view "${missing}"`
          : `Switch to English → Indonesian and view "${missing}"`;
      panel.appendChild(
        createActionButton({
          label: switchLabel,
          className: 'btn btn--primary',
          dataset: { action: 'switch-lang-search' },
          onClick: () => callbacks.onSwitchAndSearch?.(targetDir, missing),
        })
      );
    }

    const suggestions = response?.suggestions || [];
    if (suggestions.length > 0) {
      const sugLabel = el('p', 'field-label', 'Did you mean?');
      panel.appendChild(sugLabel);
      const sugRow = el('div', 'chip-row');
      for (const sug of suggestions) {
        const btn = el('button', 'word-link', sug);
        btn.type = 'button';
        btn.dataset.suggestion = sug;
        btn.addEventListener('click', () => callbacks.onSearch?.(sug));
        sugRow.appendChild(btn);
      }
      panel.appendChild(sugRow);
    }

    const hasSecondaryContext = hasAltMatch || suggestions.length > 0;
    panel.appendChild(
      createActionButton({
        label: `Add "${missing}" to custom dictionary`,
        iconName: 'plus',
        className: hasSecondaryContext ? 'btn' : 'btn btn--primary',
        dataset: { action: 'add-missing-word' },
        onClick: () => callbacks.onAddMissingWord?.(missing),
      })
    );

    sheet.appendChild(panel);
    container.appendChild(sheet);
    return;
  }

  if (entry) {
    const header = el('div', 'sheet-header');
    const titleGroup = el('div', 'sheet-title-group');
    titleGroup.appendChild(el('h1', 'headword', entry.headword));

    const subline = el('div', 'sheet-subline');
    if (entry.ipa) {
      subline.appendChild(el('span', 'ipa', entry.ipa));
    }
    subline.appendChild(
      el('span', 'tag tag--accent', formatDirectionLabel(response?.resolved_direction, entry.lang))
    );
    subline.appendChild(el('span', 'sheet-source', formatOriginLabel(entry.origin, entry.source)));
    titleGroup.appendChild(subline);
    header.appendChild(titleGroup);

    const actions = el('div', 'sheet-actions');
    if (entry.origin === 'user') {
      actions.appendChild(
        createActionButton({
          label: 'Edit',
          iconName: 'edit',
          title: 'Edit custom word',
          className: 'btn',
          dataset: { action: 'edit-custom-word' },
          onClick: () => callbacks.onEditCustomWord?.(entry),
        })
      );
    }
    actions.appendChild(
      createActionButton({
        label: entry.is_bookmarked ? 'Saved' : 'Save',
        iconName: entry.is_bookmarked ? 'bookmarkFilled' : 'bookmark',
        title: entry.is_bookmarked ? 'Remove bookmark (Ctrl+D)' : 'Save bookmark (Ctrl+D)',
        className: 'btn',
        pressed: Boolean(entry.is_bookmarked),
        dataset: { action: 'toggle-bookmark' },
        onClick: () => callbacks.onToggleBookmark?.(entry),
      })
    );
    actions.appendChild(
      createActionButton({
        label: 'Copy',
        iconName: 'copy',
        title: 'Copy primary translation',
        className: 'btn',
        dataset: { action: 'copy-primary' },
        onClick: () => callbacks.onCopyPrimary?.(entry),
      })
    );
    header.appendChild(actions);
    sheet.appendChild(header);

    if (response?.resolved_root) {
      sheet.appendChild(el('div', 'stem-notice', `Showing root: ${response.resolved_root}`));
    }

    const showIdMono = state.settings?.show_id_monolingual !== false;
    const isIdEntry = entry.lang === 'id';
    const isEnEntry = entry.lang === 'en';
    const idTranslations = isEnEntry
      ? entry.senses.filter((s) => s.target_lang === 'id')
      : [];
    const enDefinitions = isEnEntry
      ? entry.senses.filter((s) => s.target_lang === 'en')
      : [];
    const primarySenses = isIdEntry
      ? entry.senses.filter((s) => s.target_lang !== 'id')
      : idTranslations.length > 0
      ? idTranslations
      : entry.senses;
    const idMonoSenses = isIdEntry
      ? entry.senses.filter((s) => s.target_lang === 'id')
      : [];

    const mainListSource = primarySenses.length > 0 ? primarySenses : entry.senses;
    const compact = Boolean(state.compactMode);
    const primaryLimit = compact
      ? isEnEntry && idTranslations.length > 0
        ? 2
        : 3
      : mainListSource.length;
    const displayedPrimary = mainListSource.slice(0, primaryLimit);

    if (displayedPrimary.length > 0) {
      sheet.appendChild(
        renderSenseList(displayedPrimary, {
          showMeta: true,
          showExamples: !compact,
          showLinks: !compact,
          callbacks,
        })
      );
    }

    if (isEnEntry) {
      const kbbiList = Array.isArray(entry.kbbi_explanations) ? entry.kbbi_explanations : [];
      const hasKbbiPlate = showIdMono && kbbiList.length > 0;
      if (hasKbbiPlate) {
        sheet.appendChild(renderKbbiPlate(kbbiList, { compact, callbacks }));
      }
      if (idTranslations.length > 0 && enDefinitions.length > 0 && (!compact || !hasKbbiPlate)) {
        const enSection = el('section', 'en-defs-section');
        enSection.appendChild(el('h2', 'section-heading', 'English definitions'));
        const displayedEnDefs = compact ? enDefinitions.slice(0, 2) : enDefinitions;
        enSection.appendChild(
          renderSenseList(displayedEnDefs, {
            showMeta: true,
            showExamples: !compact,
            showLinks: !compact,
            callbacks,
          })
        );
        sheet.appendChild(enSection);
      }
    }

    if (showIdMono && idMonoSenses.length > 0) {
      const monoBlock = el('section', 'id-mono-block');
      monoBlock.appendChild(el('h2', 'id-mono-title', 'Arti (Bahasa Indonesia)'));
      const monoToRender = compact ? idMonoSenses.slice(0, 1) : idMonoSenses;
      monoBlock.appendChild(
        renderSenseList(monoToRender, {
          itemClass: 'mono-sense-item',
          showMeta: !compact,
          showExamples: !compact,
          showLinks: false,
          callbacks,
        })
      );
      sheet.appendChild(monoBlock);
    }

    if (!compact && entry.forms && entry.forms.length > 0) {
      const formsSection = el('section');
      formsSection.appendChild(el('h2', 'section-heading', 'Forms'));
      const chipRow = el('div', 'chip-row');
      for (const f of entry.forms) {
        const label = f.label ? `${f.form} (${f.label})` : f.form;
        const btn = el('button', 'word-link', label);
        btn.type = 'button';
        btn.addEventListener('click', () => callbacks.onSearch?.(f.form));
        chipRow.appendChild(btn);
      }
      formsSection.appendChild(chipRow);
      sheet.appendChild(formsSection);
    }

    if (!compact && entry.etymology) {
      const etySection = el('section');
      etySection.appendChild(el('h2', 'section-heading', 'Etymology'));
      etySection.appendChild(el('p', 'state-copy', entry.etymology));
      sheet.appendChild(etySection);
    }
  } else {
    sheet.appendChild(el('h1', 'headword', response?.query || state.query));
  }

  const showPhrases = state.settings?.show_phrases !== false;
  const displayedPhrases = state.compactMode ? phrases.slice(0, 2) : phrases;
  if (showPhrases && displayedPhrases.length > 0) {
    sheet.appendChild(renderPhrasesSection(displayedPhrases));
  }

  if (state.compactMode && entry) {
    const showIdMono = state.settings?.show_id_monolingual !== false;
    const isIdEntry = entry.lang === 'id';
    const isEnEntry = entry.lang === 'en';
    const idTranslations = isEnEntry ? entry.senses.filter((s) => s.target_lang === 'id') : [];
    const enDefinitions = isEnEntry ? entry.senses.filter((s) => s.target_lang === 'en') : [];
    const primarySenses = isIdEntry
      ? entry.senses.filter((s) => s.target_lang !== 'id')
      : idTranslations.length > 0
      ? idTranslations
      : entry.senses;
    const mainListSource = primarySenses.length > 0 ? primarySenses : entry.senses;
    const primaryLimit = isEnEntry && idTranslations.length > 0 ? 2 : 3;
    const extraPrimary = mainListSource.slice(primaryLimit);
    const idMonoSenses = isIdEntry ? entry.senses.filter((s) => s.target_lang === 'id') : [];
    const extraMono = showIdMono ? idMonoSenses.slice(1) : [];
    const kbbiList = isEnEntry && Array.isArray(entry.kbbi_explanations) ? entry.kbbi_explanations : [];
    const hasKbbiPlate = showIdMono && kbbiList.length > 0;
    const extraKbbi =
      hasKbbiPlate && (kbbiList.length > 1 || (kbbiList[0]?.senses?.length || 0) > 2)
        ? kbbiList
        : [];
    const hiddenEnDefs =
      isEnEntry && idTranslations.length > 0 && hasKbbiPlate ? enDefinitions : enDefinitions.slice(2);
    const hiddenForms = entry.forms || [];
    const hiddenEty = entry.etymology || '';
    const extraPhrases = showPhrases ? phrases.slice(displayedPhrases.length) : [];

    const hasOverflow =
      extraPrimary.length > 0 ||
      extraMono.length > 0 ||
      extraKbbi.length > 0 ||
      hiddenEnDefs.length > 0 ||
      hiddenForms.length > 0 ||
      Boolean(hiddenEty) ||
      extraPhrases.length > 0;

    if (hasOverflow) {
      const details = el('details', 'compact-more');
      const summary = el('summary', 'compact-more-summary', 'More definitions and details');
      details.appendChild(summary);

      const populateMore = () => {
        if (details.dataset.populated === 'true') return;
        details.dataset.populated = 'true';
        const body = el('div', 'compact-more-body');
        if (extraPrimary.length > 0) {
          body.appendChild(
            renderSenseList(extraPrimary, {
              showMeta: true,
              showExamples: true,
              showLinks: true,
              callbacks,
            })
          );
        }
        if (extraKbbi.length > 0) {
          body.appendChild(renderKbbiPlate(extraKbbi, { compact: false, callbacks }));
        }
        if (hiddenEnDefs.length > 0) {
          const enSection = el('section', 'en-defs-section');
          enSection.appendChild(el('h2', 'section-heading', 'English definitions'));
          enSection.appendChild(
            renderSenseList(hiddenEnDefs, {
              showMeta: true,
              showExamples: true,
              showLinks: true,
              callbacks,
            })
          );
          body.appendChild(enSection);
        }
        if (extraMono.length > 0) {
          const monoMore = el('section', 'id-mono-block');
          monoMore.appendChild(el('h2', 'id-mono-title', 'Arti tambahan (Bahasa Indonesia)'));
          monoMore.appendChild(
            renderSenseList(extraMono, {
              itemClass: 'mono-sense-item',
              showMeta: true,
              showExamples: true,
              showLinks: false,
              callbacks,
            })
          );
          body.appendChild(monoMore);
        }
        if (hiddenForms.length > 0) {
          const formsSection = el('section');
          formsSection.appendChild(el('h2', 'section-heading', 'Forms'));
          const chipRow = el('div', 'chip-row');
          for (const f of hiddenForms) {
            const label = f.label ? `${f.form} (${f.label})` : f.form;
            const btn = el('button', 'word-link', label);
            btn.type = 'button';
            btn.addEventListener('click', () => callbacks.onSearch?.(f.form));
            chipRow.appendChild(btn);
          }
          formsSection.appendChild(chipRow);
          body.appendChild(formsSection);
        }
        if (hiddenEty) {
          const etySection = el('section');
          etySection.appendChild(el('h2', 'section-heading', 'Etymology'));
          etySection.appendChild(el('p', 'state-copy', hiddenEty));
          body.appendChild(etySection);
        }
        if (extraPhrases.length > 0) {
          body.appendChild(renderPhrasesSection(extraPhrases));
        }
        details.appendChild(body);
      };

      details.addEventListener('toggle', () => {
        if (details.open) populateMore();
      });
      sheet.appendChild(details);
    }
  }

  const showContains = state.settings?.show_contains !== false;
  const contains = response?.contains || [];
  if (!state.compactMode && showContains && contains.length > 0) {
    const relSection = el('section');
    relSection.appendChild(el('h2', 'section-heading', 'Related entries'));
    const chipRow = el('div', 'chip-row');
    for (const item of contains) {
      const btn = el('button', 'word-link', item.headword);
      btn.type = 'button';
      btn.addEventListener('click', () => callbacks.onSelectEntry?.(item.id, item.origin));
      chipRow.appendChild(btn);
    }
    relSection.appendChild(chipRow);
    sheet.appendChild(relSection);
  }

  container.appendChild(sheet);
}

/**
 * Render the bottom status bar.
 */
export function renderStatusbar(container, state, callbacks = {}) {
  container.replaceChildren();

  const left = el('div', 'status-group status-left');
  const countText = state.stats
    ? `${state.stats.entries_total.toLocaleString()} entries`
    : 'Offline lexicon ready';
  left.appendChild(el('span', 'status-mono status-count', countText));
  const edition = state.stats?.edition || state.stats?.profile;
  if (edition) {
    left.appendChild(el('span', 'status-edition', `Edition: ${edition}`));
  }
  container.appendChild(left);

  const right = el('div', 'status-group status-right');
  if (state.toastMessage) {
    right.appendChild(el('span', 'status-toast', state.toastMessage));
  } else {
    const clipState = state.settings?.clipboard_monitor ? 'Clipboard watch on' : 'Clipboard watch off';
    right.appendChild(el('span', 'status-clip', clipState));
  }
  const expandBtn = el('button', 'status-expand-btn', 'Full mode');
  expandBtn.type = 'button';
  expandBtn.title = 'Return to full mode (Ctrl+Shift+M)';
  expandBtn.dataset.action = 'expand-from-status';
  expandBtn.addEventListener('click', () => callbacks.onToggleCompact?.());
  right.appendChild(expandBtn);
  container.appendChild(right);
}

/**
 * Render the full application shell (reusing existing layout landmarks if present).
 */
export function renderApp(root, state, callbacks = {}) {
  root.dataset.compact = state.compactMode ? 'true' : 'false';

  let toolbar = root.querySelector('#toolbar');
  let rail = root.querySelector('#index-rail');
  let sheetPane = root.querySelector('#sheet-pane');
  let statusbar = root.querySelector('#statusbar');

  if (!toolbar || !rail || !sheetPane || !statusbar) {
    root.replaceChildren();
    toolbar = el('header', 'toolbar');
    toolbar.id = 'toolbar';
    const workbench = el('main', 'workbench');
    rail = el('aside', 'index-rail');
    rail.id = 'index-rail';
    sheetPane = el('section', 'sheet-pane');
    sheetPane.id = 'sheet-pane';
    workbench.appendChild(rail);
    workbench.appendChild(sheetPane);
    statusbar = el('footer', 'statusbar');
    statusbar.id = 'statusbar';
    root.appendChild(toolbar);
    root.appendChild(workbench);
    root.appendChild(statusbar);
  }

  renderToolbar(toolbar, state, callbacks);
  renderSidebar(rail, state, callbacks);
  renderSheet(sheetPane, state, callbacks);
  renderStatusbar(statusbar, state, callbacks);
}
