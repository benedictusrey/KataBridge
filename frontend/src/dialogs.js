import { DEFAULT_SETTINGS } from './api.js';
import { createIcon } from './icons.js';

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

function buildDialogFrame(dialogEl, titleId, titleText) {
  dialogEl.replaceChildren();
  const shell = el('div', 'dialog-shell');
  const head = el('div', 'dialog-head');
  const h2 = el('h2', null, titleText);
  h2.id = titleId;
  head.appendChild(h2);

  const closeBtn = el('button', 'icon-btn');
  closeBtn.type = 'button';
  closeBtn.setAttribute('aria-label', 'Close dialog');
  closeBtn.appendChild(createIcon('close'));
  closeBtn.addEventListener('click', () => dialogEl.close());
  head.appendChild(closeBtn);

  const body = el('div', 'dialog-body');
  const foot = el('div', 'dialog-foot');
  shell.appendChild(head);
  shell.appendChild(body);
  shell.appendChild(foot);
  dialogEl.appendChild(shell);
  return { body, foot };
}

function makeField(labelText, control, { full = false, errorText = '' } = {}) {
  const wrap = el('div', full ? 'field field--full' : 'field');
  const label = el('label', 'field-label', labelText);
  if (control.id) label.htmlFor = control.id;
  wrap.appendChild(label);
  wrap.appendChild(control);
  const errEl = el('span', 'field-error', errorText);
  errEl.hidden = !errorText;
  wrap.appendChild(errEl);
  return { wrap, errEl };
}

function makeCheckboxRow(id, labelText, checked, hintText = '') {
  const row = el('label', 'check-row');
  row.htmlFor = id;
  const copy = el('div', 'check-copy');
  copy.appendChild(el('span', 'field-label', labelText));
  if (hintText) {
    copy.appendChild(el('span', 'check-hint', hintText));
  }
  row.appendChild(copy);
  const box = el('input', 'toggle-input');
  box.id = id;
  box.type = 'checkbox';
  box.checked = Boolean(checked);
  row.appendChild(box);
  return { row, box };
}

export function applyThemeMode(theme) {
  const doc = document.documentElement;
  if (theme === 'light' || theme === 'dark') {
    doc.dataset.mode = theme;
  } else {
    delete doc.dataset.mode;
  }
  try {
    localStorage.setItem('katabridge-theme', theme || 'system');
  } catch {
    // ignore storage failures in restricted contexts
  }
}

export function createDialogControllers(api, store) {
  const customDialog = document.getElementById('dialog-custom-word');
  const settingsDialog = document.getElementById('dialog-settings');
  const dataDialog = document.getElementById('dialog-data');
  const aboutDialog = document.getElementById('dialog-about');

  function openCustomWordDialog(seed = {}) {
    if (!customDialog) return;
    const state = store.getState();
    const editingId = seed.id ?? null;

    const { body, foot } = buildDialogFrame(
      customDialog,
      'custom-word-dialog-title',
      editingId != null ? 'Edit custom word' : 'Custom dictionary'
    );

    const form = el('form', 'form-grid');
    form.noValidate = true;

    const hwInput = el('input', 'field-input');
    hwInput.id = 'cw-headword';
    hwInput.value = seed.headword || '';
    const hwField = makeField('Headword', hwInput);

    const langSelect = el('select', 'field-select');
    langSelect.id = 'cw-lang';
    for (const [val, text] of [['en', 'English (en)'], ['id', 'Indonesian (id)']]) {
      const opt = el('option', null, text);
      opt.value = val;
      langSelect.appendChild(opt);
    }
    langSelect.value = seed.lang || 'en';
    const langField = makeField('Source language', langSelect);

    const targetSelect = el('select', 'field-select');
    targetSelect.id = 'cw-target-lang';
    for (const [val, text] of [['id', 'Indonesian (id)'], ['en', 'English (en)']]) {
      const opt = el('option', null, text);
      opt.value = val;
      targetSelect.appendChild(opt);
    }
    targetSelect.value = seed.target_lang || (langSelect.value === 'en' ? 'id' : 'en');
    const targetField = makeField('Target language', targetSelect);

    langSelect.addEventListener('change', () => {
      if (editingId == null) {
        targetSelect.value = langSelect.value === 'en' ? 'id' : 'en';
      }
    });

    const posInput = el('input', 'field-input');
    posInput.id = 'cw-pos';
    posInput.placeholder = 'noun, verb, adjective';
    posInput.value = seed.pos || '';
    const posField = makeField('Part of speech', posInput);

    const ipaInput = el('input', 'field-input');
    ipaInput.id = 'cw-ipa';
    ipaInput.placeholder = '/example/';
    ipaInput.value = seed.ipa || '';
    const ipaField = makeField('Pronunciation (IPA)', ipaInput);

    const tagsInput = el('input', 'field-input');
    tagsInput.id = 'cw-tags';
    tagsInput.placeholder = 'slang, technical';
    tagsInput.value = Array.isArray(seed.tags) ? seed.tags.join(', ') : '';
    const tagsField = makeField('Tags (comma-separated)', tagsInput);

    const defInput = el('textarea', 'field-textarea');
    defInput.id = 'cw-definition';
    defInput.value = seed.definition || '';
    const defField = makeField('Definition', defInput, { full: true });

    const exInput = el('textarea', 'field-textarea');
    exInput.id = 'cw-examples';
    exInput.placeholder = 'One example sentence per line';
    exInput.value = Array.isArray(seed.examples) ? seed.examples.join('\n') : '';
    const exField = makeField('Examples', exInput, { full: true });

    form.appendChild(hwField.wrap);
    form.appendChild(langField.wrap);
    form.appendChild(targetField.wrap);
    form.appendChild(posField.wrap);
    form.appendChild(ipaField.wrap);
    form.appendChild(tagsField.wrap);
    form.appendChild(defField.wrap);
    form.appendChild(exField.wrap);

    const statusBanner = el('div', 'dialog-status');
    statusBanner.hidden = true;

    body.appendChild(form);
    body.appendChild(statusBanner);

    const existingHeading = el('h3', null, `Saved custom words (${state.customWords.length})`);
    body.appendChild(existingHeading);

    const listEl = el('ul', 'custom-word-list');
    const renderCustomList = (words) => {
      listEl.replaceChildren();
      existingHeading.textContent = `Saved custom words (${words.length})`;
      if (words.length === 0) {
        listEl.appendChild(el('li', 'rail-empty', 'No custom words added yet.'));
        return;
      }
      for (const word of words) {
        const row = el('li', 'custom-word-row');
        const info = el('div');
        info.appendChild(el('strong', null, word.headword));
        info.appendChild(el('span', 'rail-item-meta', ` (${word.lang} to ${word.target_lang}) — ${word.definition}`));
        row.appendChild(info);

        const rowBtns = el('div', 'toolbar-actions');
        const editBtn = el('button', 'btn', 'Edit');
        editBtn.type = 'button';
        editBtn.addEventListener('click', () => openCustomWordDialog(word));
        const delBtn = el('button', 'btn btn--danger', 'Delete');
        delBtn.type = 'button';
        delBtn.addEventListener('click', async () => {
          await store.deleteCustomWord(word.id);
          renderCustomList(store.getState().customWords);
        });
        rowBtns.appendChild(editBtn);
        rowBtns.appendChild(delBtn);
        row.appendChild(rowBtns);
        listEl.appendChild(row);
      }
    };
    renderCustomList(state.customWords);
    body.appendChild(listEl);

    const cancelBtn = el('button', 'btn', 'Close');
    cancelBtn.type = 'button';
    cancelBtn.addEventListener('click', () => customDialog.close());

    const saveBtn = el('button', 'btn btn--primary', editingId != null ? 'Update word' : 'Save word');
    saveBtn.type = 'button';
    saveBtn.addEventListener('click', async () => {
      let valid = true;
      hwInput.removeAttribute('aria-invalid');
      defInput.removeAttribute('aria-invalid');
      hwField.errEl.hidden = true;
      defField.errEl.hidden = true;

      if (!hwInput.value.trim()) {
        hwInput.setAttribute('aria-invalid', 'true');
        hwField.errEl.textContent = 'Headword is required.';
        hwField.errEl.hidden = false;
        valid = false;
      }
      if (!defInput.value.trim()) {
        defInput.setAttribute('aria-invalid', 'true');
        defField.errEl.textContent = 'Definition is required.';
        defField.errEl.hidden = false;
        valid = false;
      }
      if (!valid) return;

      saveBtn.disabled = true;
      saveBtn.dataset.loading = 'true';
      try {
        const examples = exInput.value
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter(Boolean);
        const tags = tagsInput.value
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean);

        await store.saveCustomWord({
          id: editingId,
          headword: hwInput.value.trim(),
          lang: langSelect.value,
          ipa: ipaInput.value.trim() || null,
          pos: posInput.value.trim() || null,
          target_lang: targetSelect.value,
          definition: defInput.value.trim(),
          examples,
          tags,
        });
        customDialog.close();
      } catch (err) {
        statusBanner.textContent = err instanceof Error ? err.message : String(err);
        statusBanner.className = 'dialog-status dialog-status--error';
        statusBanner.hidden = false;
      } finally {
        saveBtn.disabled = false;
        delete saveBtn.dataset.loading;
      }
    });

    foot.appendChild(cancelBtn);
    foot.appendChild(saveBtn);
    if (!customDialog.open) customDialog.showModal();
    hwInput.focus();
  }

  function openSettingsDialog() {
    if (!settingsDialog) return;
    const s = store.getState().settings;
    const { body, foot } = buildDialogFrame(settingsDialog, 'settings-dialog-title', 'Settings');
    foot.classList.add('dialog-foot-split');

    const formatPct = (val) => `${Math.round((Number.parseFloat(val) || 1.0) * 100)}%`;

    const secWindow = el('section', 'settings-section');
    secWindow.appendChild(el('h3', 'settings-section-title', 'Appearance and window'));
    const windowGrid = el('div', 'form-grid');

    const themeSelect = el('select', 'field-select');
    themeSelect.id = 'set-theme';
    for (const [val, label] of [
      ['system', 'Follow system'],
      ['light', 'Light (Almanac)'],
      ['dark', 'Dark (Almanac)'],
    ]) {
      const opt = el('option', null, label);
      opt.value = val;
      themeSelect.appendChild(opt);
    }
    themeSelect.value = s.theme || 'system';
    windowGrid.appendChild(makeField('Theme', themeSelect).wrap);

    const opacityRow = el('div', 'range-row');
    const opacityInput = el('input', 'range-input');
    opacityInput.id = 'set-opacity';
    opacityInput.type = 'range';
    opacityInput.min = '0.5';
    opacityInput.max = '1.0';
    opacityInput.step = '0.05';
    opacityInput.value = String(s.opacity ?? 1.0);
    const opacityReadout = el('span', 'range-value', formatPct(opacityInput.value));
    opacityInput.addEventListener('input', () => {
      opacityReadout.textContent = formatPct(opacityInput.value);
    });
    opacityRow.appendChild(opacityInput);
    opacityRow.appendChild(opacityReadout);
    const opacityWrap = el('div', 'field');
    const opacityLbl = el('label', 'field-label', 'Window opacity');
    opacityLbl.htmlFor = 'set-opacity';
    opacityWrap.appendChild(opacityLbl);
    opacityWrap.appendChild(opacityRow);
    windowGrid.appendChild(opacityWrap);
    secWindow.appendChild(windowGrid);

    const cCompact = makeCheckboxRow(
      'set-compact',
      'Compact mode',
      s.compact_mode,
      'Floating 500x400 always-on-top lookup bar'
    );
    const cTop = makeCheckboxRow(
      'set-top',
      'Always on top',
      s.always_on_top,
      'Keep full window pinned above other windows'
    );
    secWindow.appendChild(cCompact.row);
    secWindow.appendChild(cTop.row);
    body.appendChild(secWindow);

    const secReading = el('section', 'settings-section');
    secReading.appendChild(el('h3', 'settings-section-title', 'Lookup and reading'));

    const cClip = makeCheckboxRow(
      'set-clip',
      'Clipboard monitor',
      s.clipboard_monitor,
      'Look up copied words automatically when filtered safe (Ctrl+Shift+C)'
    );
    const cStrip = makeCheckboxRow(
      'set-strip',
      'Strip non-alphanumeric edges',
      s.auto_strip_non_alnum,
      'Clean surrounding punctuation from pasted terms'
    );
    const cMono = makeCheckboxRow(
      'set-mono',
      'Bahasa Indonesia and KBBI VI explanations',
      s.show_id_monolingual,
      'Include authoritative KBBI VI definitions on English and Indonesian entries'
    );
    const cPhrases = makeCheckboxRow('set-phrases', 'Show bilingual phrases', s.show_phrases);
    const cContains = makeCheckboxRow('set-contains', 'Show related entries', s.show_contains);
    for (const c of [cClip, cStrip, cMono, cPhrases, cContains]) {
      secReading.appendChild(c.row);
    }

    const readingGrid = el('div', 'form-grid');
    const wordsBeforeInput = el('input', 'field-input');
    wordsBeforeInput.id = 'set-words-before';
    wordsBeforeInput.type = 'number';
    wordsBeforeInput.min = '0';
    wordsBeforeInput.max = '50';
    wordsBeforeInput.value = String(s.words_before ?? 2);
    readingGrid.appendChild(makeField('Neighbors before', wordsBeforeInput).wrap);

    const wordsAfterInput = el('input', 'field-input');
    wordsAfterInput.id = 'set-words-after';
    wordsAfterInput.type = 'number';
    wordsAfterInput.min = '0';
    wordsAfterInput.max = '50';
    wordsAfterInput.value = String(s.words_after ?? 8);
    readingGrid.appendChild(makeField('Neighbors after', wordsAfterInput).wrap);

    const maxContainsInput = el('input', 'field-input');
    maxContainsInput.id = 'set-max-contains';
    maxContainsInput.type = 'number';
    maxContainsInput.min = '0';
    maxContainsInput.max = '50';
    maxContainsInput.value = String(s.max_contains ?? 10);
    readingGrid.appendChild(makeField('Max related entries', maxContainsInput).wrap);

    const maxHistoryInput = el('input', 'field-input');
    maxHistoryInput.id = 'set-max-history';
    maxHistoryInput.type = 'number';
    maxHistoryInput.min = '0';
    maxHistoryInput.max = '200';
    maxHistoryInput.value = String(s.max_history ?? 30);
    readingGrid.appendChild(makeField('Max history items', maxHistoryInput).wrap);
    secReading.appendChild(readingGrid);
    body.appendChild(secReading);

    const secSystem = el('section', 'settings-section');
    secSystem.appendChild(el('h3', 'settings-section-title', 'Shortcuts and updates'));
    const systemGrid = el('div', 'form-grid');

    const shortcutInput = el('input', 'field-input mono-input');
    shortcutInput.id = 'set-shortcut';
    shortcutInput.value = s.global_shortcut || '';
    systemGrid.appendChild(makeField('Global hotkey', shortcutInput).wrap);

    const manifestInput = el('input', 'field-input');
    manifestInput.id = 'set-manifest-url';
    manifestInput.placeholder = 'https://.../manifest.json';
    manifestInput.value = s.update_manifest_url || '';
    systemGrid.appendChild(makeField('Dataset update manifest URL', manifestInput).wrap);
    secSystem.appendChild(systemGrid);
    body.appendChild(secSystem);

    const statusBanner = el('div', 'dialog-status');
    statusBanner.hidden = true;
    body.appendChild(statusBanner);

    const resetBtn = el('button', 'btn btn--ghost', 'Reset defaults');
    resetBtn.type = 'button';
    resetBtn.dataset.action = 'reset-settings-defaults';
    resetBtn.addEventListener('click', () => {
      themeSelect.value = DEFAULT_SETTINGS.theme;
      opacityInput.value = String(DEFAULT_SETTINGS.opacity);
      opacityReadout.textContent = formatPct(DEFAULT_SETTINGS.opacity);
      cCompact.box.checked = Boolean(DEFAULT_SETTINGS.compact_mode);
      cTop.box.checked = Boolean(DEFAULT_SETTINGS.always_on_top);
      cClip.box.checked = Boolean(DEFAULT_SETTINGS.clipboard_monitor);
      cStrip.box.checked = Boolean(DEFAULT_SETTINGS.auto_strip_non_alnum);
      cMono.box.checked = Boolean(DEFAULT_SETTINGS.show_id_monolingual);
      cPhrases.box.checked = Boolean(DEFAULT_SETTINGS.show_phrases);
      cContains.box.checked = Boolean(DEFAULT_SETTINGS.show_contains);
      wordsBeforeInput.value = String(DEFAULT_SETTINGS.words_before);
      wordsAfterInput.value = String(DEFAULT_SETTINGS.words_after);
      maxContainsInput.value = String(DEFAULT_SETTINGS.max_contains);
      maxHistoryInput.value = String(DEFAULT_SETTINGS.max_history);
      shortcutInput.value = DEFAULT_SETTINGS.global_shortcut;
      manifestInput.value = DEFAULT_SETTINGS.update_manifest_url;
      statusBanner.textContent = 'Default values loaded. Click Save settings to apply.';
      statusBanner.className = 'dialog-status';
      statusBanner.hidden = false;
    });

    const rightActions = el('div', 'toolbar-actions');
    const cancelBtn = el('button', 'btn', 'Cancel');
    cancelBtn.type = 'button';
    cancelBtn.addEventListener('click', () => settingsDialog.close());

    const saveBtn = el('button', 'btn btn--primary', 'Save settings');
    saveBtn.type = 'button';
    saveBtn.addEventListener('click', async () => {
      saveBtn.disabled = true;
      try {
        const next = await store.updateSettings({
          theme: themeSelect.value,
          compact_mode: cCompact.box.checked,
          always_on_top: cTop.box.checked,
          opacity: Math.min(1, Math.max(0.5, Number.parseFloat(opacityInput.value) || 1.0)),
          clipboard_monitor: cClip.box.checked,
          auto_strip_non_alnum: cStrip.box.checked,
          show_phrases: cPhrases.box.checked,
          show_contains: cContains.box.checked,
          show_id_monolingual: cMono.box.checked,
          words_before: Math.min(50, Math.max(0, Number.parseInt(wordsBeforeInput.value, 10) || 0)),
          words_after: Math.min(50, Math.max(0, Number.parseInt(wordsAfterInput.value, 10) || 0)),
          max_contains: Math.min(50, Math.max(0, Number.parseInt(maxContainsInput.value, 10) || 0)),
          max_history: Math.min(200, Math.max(0, Number.parseInt(maxHistoryInput.value, 10) || 0)),
          global_shortcut: shortcutInput.value.trim(),
          update_manifest_url: manifestInput.value.trim(),
        });
        applyThemeMode(next.theme);
        settingsDialog.close();
      } catch (err) {
        statusBanner.textContent = err instanceof Error ? err.message : String(err);
        statusBanner.className = 'dialog-status dialog-status--error';
        statusBanner.hidden = false;
      } finally {
        saveBtn.disabled = false;
      }
    });

    rightActions.appendChild(cancelBtn);
    rightActions.appendChild(saveBtn);
    foot.appendChild(resetBtn);
    foot.appendChild(rightActions);
    if (!settingsDialog.open) settingsDialog.showModal();
  }

  async function openDataDialog() {
    if (!dataDialog) return;
    await store.refreshStats().catch(() => {});
    const { stats, updateCheckResult } = store.getState();

    const { body, foot } = buildDialogFrame(dataDialog, 'data-dialog-title', 'Vocabulary data and updates');

    if (stats) {
      const table = el('table', 'stats-table');
      const tbody = el('tbody');
      const edition = stats.edition || stats.profile;
      const rows = [
        ...(edition ? [['Edition', edition]] : []),
        ['Total core entries', stats.entries_total.toLocaleString()],
        ['English entries', stats.entries_en.toLocaleString()],
        ['Indonesian entries', stats.entries_id.toLocaleString()],
        ['Total senses', stats.senses_total.toLocaleString()],
        ['Indonesian monolingual senses', stats.senses_id_mono.toLocaleString()],
        ['KBBI VI definitions', (stats.senses_kbbi_v6 || 0).toLocaleString()],
        ['Inflected forms', stats.forms.toLocaleString()],
        ['Bilingual phrases', stats.phrases.toLocaleString()],
        ['Custom entries', stats.user_entries.toLocaleString()],
        ['Imported entries', stats.imported_entries.toLocaleString()],
        ['Imported phrases', stats.imported_phrases.toLocaleString()],
      ];
      for (const [label, val] of rows) {
        const tr = el('tr');
        tr.appendChild(el('td', null, label));
        tr.appendChild(el('td', 'num', val));
        tbody.appendChild(tr);
      }
      table.appendChild(tbody);
      body.appendChild(table);

      const metaBlock = el('div');
      metaBlock.appendChild(el('p', 'field-label', 'Active core database'));
      metaBlock.appendChild(el('p', 'mono-path', stats.active_core_path));
      metaBlock.appendChild(el('p', 'field-label', 'User data directory'));
      metaBlock.appendChild(el('p', 'mono-path', stats.data_dir));
      if (stats.licenses_summary) {
        metaBlock.appendChild(el('p', 'field-label', 'Dataset licenses'));
        metaBlock.appendChild(el('p', 'state-copy', stats.licenses_summary));
      }
      body.appendChild(metaBlock);
    }

    const statusBanner = el('div', 'dialog-status');
    statusBanner.hidden = true;
    const setStatus = (msg, kind = '') => {
      statusBanner.textContent = msg;
      statusBanner.className = kind ? `dialog-status dialog-status--${kind}` : 'dialog-status';
      statusBanner.hidden = false;
    };

    const actionRow = el('div', 'chip-row');

    const checkBtn = el('button', 'btn', 'Check for updates');
    checkBtn.type = 'button';
    const applyBtn = el('button', 'btn btn--primary', 'Apply update');
    applyBtn.type = 'button';
    applyBtn.hidden = !(updateCheckResult?.update_available && updateCheckResult?.latest);

    checkBtn.addEventListener('click', async () => {
      checkBtn.disabled = true;
      try {
        const res = await store.checkUpdate();
        setStatus(res.message, res.update_available ? 'ok' : '');
        applyBtn.hidden = !(res.update_available && res.latest);
      } catch (err) {
        setStatus(err instanceof Error ? err.message : String(err), 'error');
      } finally {
        checkBtn.disabled = false;
      }
    });

    applyBtn.addEventListener('click', async () => {
      const latest = store.getState().updateCheckResult?.latest;
      if (!latest) return;
      applyBtn.disabled = true;
      try {
        const sha = await store.applyUpdate(latest);
        setStatus(`Updated core database (${sha.slice(0, 12)}).`, 'ok');
        applyBtn.hidden = true;
      } catch (err) {
        setStatus(err instanceof Error ? err.message : String(err), 'error');
      } finally {
        applyBtn.disabled = false;
      }
    });

    const packBtn = el('button', 'btn', 'Import vocabulary pack (.jsonl / .tsv)');
    packBtn.type = 'button';
    packBtn.addEventListener('click', async () => {
      const path = await api.pickFile({
        title: 'Select vocabulary pack',
        filters: [{ name: 'Vocabulary Pack', extensions: ['jsonl', 'tsv'] }],
      });
      if (!path) return;
      packBtn.disabled = true;
      try {
        const rep = await store.importVocabPack(path);
        setStatus(`Imported ${rep.inserted} entries from ${rep.source_label}.`, 'ok');
      } catch (err) {
        setStatus(err instanceof Error ? err.message : String(err), 'error');
      } finally {
        packBtn.disabled = false;
      }
    });

    const exportBtn = el('button', 'btn', 'Export my dictionary (.jsonl)');
    exportBtn.type = 'button';
    exportBtn.addEventListener('click', async () => {
      const dest = await api.pickSavePath({
        title: 'Export custom dictionary',
        defaultPath: 'katabridge-custom-words.jsonl',
        filters: [{ name: 'JSON Lines', extensions: ['jsonl'] }],
      });
      if (api.isTauri && !dest) return;
      exportBtn.disabled = true;
      try {
        const res = await store.exportCustomWords(dest || null);
        setStatus(`Exported ${res.count} entries to ${res.path}.`, 'ok');
      } catch (err) {
        setStatus(err instanceof Error ? err.message : String(err), 'error');
      } finally {
        exportBtn.disabled = false;
      }
    });

    actionRow.appendChild(checkBtn);
    actionRow.appendChild(applyBtn);
    actionRow.appendChild(packBtn);
    actionRow.appendChild(exportBtn);
    body.appendChild(actionRow);
    body.appendChild(statusBanner);

    const closeBtn = el('button', 'btn', 'Close');
    closeBtn.type = 'button';
    closeBtn.addEventListener('click', () => dataDialog.close());
    foot.appendChild(closeBtn);

    if (!dataDialog.open) dataDialog.showModal();
  }

  async function openAboutDialog() {
    if (!aboutDialog) return;
    if (!store.getState().stats) {
      await store.refreshStats().catch(() => {});
    }
    const { stats } = store.getState();
    const { body, foot } = buildDialogFrame(aboutDialog, 'about-dialog-title', 'About KataBridge');

    const brand = el('div', 'about-brand');
    const icon = el('img', 'about-icon');
    icon.src = '/icon.png';
    icon.alt = 'KataBridge icon';
    icon.width = 52;
    icon.height = 52;
    brand.appendChild(icon);

    const copy = el('div', 'about-copy');
    const titleRow = el('div', 'about-title-row');
    titleRow.appendChild(el('h3', 'about-name', 'KataBridge'));
    titleRow.appendChild(el('span', 'about-version', 'v1.1.0'));
    copy.appendChild(titleRow);
    copy.appendChild(
      el(
        'p',
        'state-copy',
        'Offline Indonesian and English desktop lexicon powered by Rust, SQLite FTS5, Sastrawi morphology, and KBBI Edisi VI explanations.'
      )
    );
    brand.appendChild(copy);
    body.appendChild(brand);

    const metaSec = el('section', 'settings-section');
    metaSec.appendChild(el('h3', 'settings-section-title', 'Project & Author'));
    const metaTable = el('table', 'stats-table');
    const metaBody = el('tbody');

    const authorRow = el('tr');
    authorRow.appendChild(el('td', null, 'GitHub'));
    const authorCell = el('td', 'num');
    const githubLink = el('a', 'about-link', 'github.com/benedictusrey');
    githubLink.href = 'https://github.com/benedictusrey';
    githubLink.target = '_blank';
    githubLink.rel = 'noopener noreferrer';
    githubLink.dataset.action = 'open-github';
    githubLink.addEventListener('click', (e) => {
      e.preventDefault();
      Promise.resolve(api.openExternalUrl?.('https://github.com/benedictusrey')).catch(() => {});
    });
    authorCell.appendChild(githubLink);
    authorRow.appendChild(authorCell);
    metaBody.appendChild(authorRow);

    for (const [label, val] of [
      ['License', 'MIT License'],
      ['Engine', 'Tauri v2 · Rust · SQLite FTS5 · Sastrawi'],
      ['Window modes', 'Full (1040×700) · Compact (500×400)'],
    ]) {
      const tr = el('tr');
      tr.appendChild(el('td', null, label));
      tr.appendChild(el('td', 'num', val));
      metaBody.appendChild(tr);
    }
    metaTable.appendChild(metaBody);
    metaSec.appendChild(metaTable);
    body.appendChild(metaSec);

    if (stats) {
      const corpusSec = el('section', 'settings-section');
      corpusSec.appendChild(el('h3', 'settings-section-title', 'Lexicon & Corpus'));
      const table = el('table', 'stats-table');
      const tbody = el('tbody');
      const rows = [
        ['Edition', stats.edition || stats.profile || 'full'],
        ['Total core entries', stats.entries_total.toLocaleString()],
        ...(stats.entries_en !== undefined ? [['English entries', stats.entries_en.toLocaleString()]] : []),
        ...(stats.entries_id !== undefined ? [['Indonesian entries', stats.entries_id.toLocaleString()]] : []),
        ['KBBI VI definitions', (stats.senses_kbbi_v6 || 0).toLocaleString()],
        ['Bilingual phrases', stats.phrases.toLocaleString()],
        ...(stats.forms !== undefined ? [['Inflected forms', stats.forms.toLocaleString()]] : []),
      ];
      for (const [label, val] of rows) {
        const tr = el('tr');
        tr.appendChild(el('td', null, label));
        tr.appendChild(el('td', 'num', val));
        tbody.appendChild(tr);
      }
      table.appendChild(tbody);
      corpusSec.appendChild(table);
      body.appendChild(corpusSec);
    }

    const shortcutsSec = el('section', 'settings-section');
    shortcutsSec.appendChild(el('h3', 'settings-section-title', 'Keyboard shortcuts'));
    const shortcutGrid = el('div', 'about-shortcuts');
    for (const [keys, desc] of [
      ['Ctrl+K', 'Focus search'],
      ['Ctrl+Shift+M', 'Toggle Compact mode'],
      ['Ctrl+Shift+C', 'Toggle Clipboard monitor'],
      ['Ctrl+Alt+D', 'Global summon hotkey'],
      ['Ctrl+D', 'Bookmark active word'],
      ['Esc', 'Clear search or hide to tray'],
    ]) {
      const row = el('div', 'about-shortcut-row');
      row.appendChild(el('kbd', 'about-kbd', keys));
      row.appendChild(el('span', null, desc));
      shortcutGrid.appendChild(row);
    }
    shortcutsSec.appendChild(shortcutGrid);
    body.appendChild(shortcutsSec);

    const licenseSec = el('section', 'settings-section');
    licenseSec.appendChild(el('h3', 'settings-section-title', 'Licenses and corpus'));
    licenseSec.appendChild(
      el(
        'p',
        'state-copy',
        'Application source licensed under MIT. Lexical corpus combines open-source Wiktionary, Wordnet Bahasa, Princeton WordNet 3.0, Sastrawi, Wikidepia, and Outparse datasets with the KBBI Edisi VI reference corpus (Badan Pengembangan dan Pembinaan Bahasa, Kemendikdasmen RI).'
      )
    );
    body.appendChild(licenseSec);

    const closeBtn = el('button', 'btn btn--primary', 'Close');
    closeBtn.type = 'button';
    closeBtn.addEventListener('click', () => aboutDialog.close());
    foot.appendChild(closeBtn);

    if (!aboutDialog.open) aboutDialog.showModal();
  }

  return {
    openCustomWordDialog,
    openSettingsDialog,
    openDataDialog,
    openAboutDialog,
  };
}
