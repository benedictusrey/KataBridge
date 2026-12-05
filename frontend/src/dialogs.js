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

function makeCheckboxRow(id, labelText, checked) {
  const row = el('label', 'check-row');
  row.htmlFor = id;
  row.appendChild(el('span', 'field-label', labelText));
  const box = el('input');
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
    localStorage.setItem('dictiden-theme', theme || 'system');
  } catch {
    // ignore storage failures in restricted contexts
  }
}

export function createDialogControllers(api, store) {
  const customDialog = document.getElementById('dialog-custom-word');
  const settingsDialog = document.getElementById('dialog-settings');
  const dataDialog = document.getElementById('dialog-data');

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

    const grid = el('div', 'form-grid');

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
    grid.appendChild(makeField('Theme', themeSelect).wrap);

    const opacityInput = el('input', 'field-input');
    opacityInput.id = 'set-opacity';
    opacityInput.type = 'range';
    opacityInput.min = '0.5';
    opacityInput.max = '1.0';
    opacityInput.step = '0.05';
    opacityInput.value = String(s.opacity ?? 1.0);
    grid.appendChild(makeField('Window opacity', opacityInput).wrap);

    const wordsBeforeInput = el('input', 'field-input');
    wordsBeforeInput.id = 'set-words-before';
    wordsBeforeInput.type = 'number';
    wordsBeforeInput.min = '0';
    wordsBeforeInput.max = '50';
    wordsBeforeInput.value = String(s.words_before ?? 2);
    grid.appendChild(makeField('Neighbors before', wordsBeforeInput).wrap);

    const wordsAfterInput = el('input', 'field-input');
    wordsAfterInput.id = 'set-words-after';
    wordsAfterInput.type = 'number';
    wordsAfterInput.min = '0';
    wordsAfterInput.max = '50';
    wordsAfterInput.value = String(s.words_after ?? 8);
    grid.appendChild(makeField('Neighbors after', wordsAfterInput).wrap);

    const maxContainsInput = el('input', 'field-input');
    maxContainsInput.id = 'set-max-contains';
    maxContainsInput.type = 'number';
    maxContainsInput.min = '0';
    maxContainsInput.max = '50';
    maxContainsInput.value = String(s.max_contains ?? 10);
    grid.appendChild(makeField('Max related entries', maxContainsInput).wrap);

    const maxHistoryInput = el('input', 'field-input');
    maxHistoryInput.id = 'set-max-history';
    maxHistoryInput.type = 'number';
    maxHistoryInput.min = '0';
    maxHistoryInput.max = '200';
    maxHistoryInput.value = String(s.max_history ?? 30);
    grid.appendChild(makeField('Max history items', maxHistoryInput).wrap);

    const shortcutInput = el('input', 'field-input');
    shortcutInput.id = 'set-shortcut';
    shortcutInput.value = s.global_shortcut || '';
    grid.appendChild(makeField('Global shortcut', shortcutInput).wrap);

    const manifestInput = el('input', 'field-input');
    manifestInput.id = 'set-manifest-url';
    manifestInput.placeholder = 'https://.../manifest.json';
    manifestInput.value = s.update_manifest_url || '';
    grid.appendChild(makeField('Dataset update manifest URL', manifestInput).wrap);

    body.appendChild(grid);

    const checks = el('div');
    const cCompact = makeCheckboxRow('set-compact', 'Compact mode', s.compact_mode);
    const cTop = makeCheckboxRow('set-top', 'Always on top', s.always_on_top);
    const cClip = makeCheckboxRow('set-clip', 'Clipboard monitor', s.clipboard_monitor);
    const cStrip = makeCheckboxRow('set-strip', 'Strip non-alphanumeric edges', s.auto_strip_non_alnum);
    const cPhrases = makeCheckboxRow('set-phrases', 'Show phrases', s.show_phrases);
    const cContains = makeCheckboxRow('set-contains', 'Show related entries', s.show_contains);
    const cMono = makeCheckboxRow('set-mono', 'Show Bahasa Indonesia definitions', s.show_id_monolingual);
    for (const c of [cCompact, cTop, cClip, cStrip, cPhrases, cContains, cMono]) {
      checks.appendChild(c.row);
    }
    body.appendChild(checks);

    const statusBanner = el('div', 'dialog-status');
    statusBanner.hidden = true;
    body.appendChild(statusBanner);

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

    foot.appendChild(cancelBtn);
    foot.appendChild(saveBtn);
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
      const rows = [
        ['Total core entries', stats.entries_total.toLocaleString()],
        ['English entries', stats.entries_en.toLocaleString()],
        ['Indonesian entries', stats.entries_id.toLocaleString()],
        ['Total senses', stats.senses_total.toLocaleString()],
        ['Indonesian monolingual senses', stats.senses_id_mono.toLocaleString()],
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

    const kamusBtn = el('button', 'btn', 'Import local Kamus 2.04 folder');
    kamusBtn.type = 'button';
    kamusBtn.addEventListener('click', async () => {
      const dir = await api.pickDirectory({ title: 'Select local Kamus 2.04 folder' });
      if (!dir) return;
      kamusBtn.disabled = true;
      try {
        const rep = await store.importKamus2(dir);
        setStatus(
          `Imported ${rep.entries_imported} entries, ${rep.phrases_imported} phrases, ${rep.user_entries_imported} user items.`,
          'ok'
        );
      } catch (err) {
        setStatus(err instanceof Error ? err.message : String(err), 'error');
      } finally {
        kamusBtn.disabled = false;
      }
    });

    const exportBtn = el('button', 'btn', 'Export my dictionary (.jsonl)');
    exportBtn.type = 'button';
    exportBtn.addEventListener('click', async () => {
      const dest = await api.pickSavePath({
        title: 'Export custom dictionary',
        defaultPath: 'dictiden-custom-words.jsonl',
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
    actionRow.appendChild(kamusBtn);
    actionRow.appendChild(exportBtn);
    body.appendChild(actionRow);
    body.appendChild(statusBanner);

    const closeBtn = el('button', 'btn', 'Close');
    closeBtn.type = 'button';
    closeBtn.addEventListener('click', () => dataDialog.close());
    foot.appendChild(closeBtn);

    if (!dataDialog.open) dataDialog.showModal();
  }

  return {
    openCustomWordDialog,
    openSettingsDialog,
    openDataDialog,
  };
}
