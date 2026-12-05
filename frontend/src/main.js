import '@fontsource/hanken-grotesk/500.css';
import '@fontsource/hanken-grotesk/600.css';
import '@fontsource/newsreader/400.css';
import '@fontsource/newsreader/500.css';
import '@fontsource/newsreader/400-italic.css';
import '@fontsource/ibm-plex-mono/400.css';
import '@fontsource/ibm-plex-mono/500.css';

import { createApi } from './api.js';
import { createStore } from './state.js';
import { renderApp } from './render.js';
import { applyThemeMode, createDialogControllers } from './dialogs.js';

async function bootstrap() {
  const api = createApi();
  const store = createStore(api);
  const dialogs = createDialogControllers(api, store);
  const root = document.getElementById('app');

  let debounceTimer = null;
  let toastTimer = null;

  function showToast(msg) {
    clearTimeout(toastTimer);
    store.setToast(msg);
    toastTimer = setTimeout(() => store.setToast(''), 2200);
  }

  function focusSearch(selectAll = true) {
    const input = document.getElementById('search-input');
    if (input) {
      input.focus();
      if (selectAll) input.select();
    }
  }

  const callbacks = {
    onQueryInput(value) {
      clearTimeout(debounceTimer);
      if (!value.trim()) {
        store.runSearch('');
        return;
      }
      debounceTimer = setTimeout(() => {
        store.runSearch(value, { recordHistory: false });
      }, 90);
    },
    onSearchKeyDown(e) {
      if (e.key === 'Enter') {
        e.preventDefault();
        clearTimeout(debounceTimer);
        store.runSearch(e.target.value, { recordHistory: true });
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        store.moveSelection(1);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        store.moveSelection(-1);
      }
    },
    onClearSearch() {
      clearTimeout(debounceTimer);
      const input = document.getElementById('search-input');
      if (input) input.value = '';
      store.runSearch('');
      focusSearch(false);
    },
    onSearch(query) {
      clearTimeout(debounceTimer);
      const input = document.getElementById('search-input');
      if (input) input.value = query || '';
      store.runSearch(query, { recordHistory: true });
    },
    onSelectEntry(id, origin) {
      store.selectEntry(id, origin);
    },
    onSetDirection(dir) {
      store.setDirection(dir);
    },
    onCycleDirection() {
      store.cycleDirection();
    },
    onSwitchAndSearch(dir, query) {
      clearTimeout(debounceTimer);
      const input = document.getElementById('search-input');
      if (input && query) input.value = query;
      store.switchAndSearch(dir, query);
    },
    onToggleTheme() {
      const current = store.getState().settings?.theme || 'system';
      const isDark =
        current === 'dark' ||
        (current !== 'light' &&
          (document.documentElement.dataset.mode === 'dark' ||
            (document.documentElement.dataset.mode !== 'light' &&
              window.matchMedia?.('(prefers-color-scheme: dark)')?.matches)));
      const next = isDark ? 'light' : 'dark';
      applyThemeMode(next);
      store.updateSettings({ theme: next }).catch(() => {});
    },
    onToggleCompact() {
      store.toggleCompact().catch(() => {});
    },
    onToggleClipboard() {
      const next = !store.getState().settings?.clipboard_monitor;
      store.setClipboardMonitor(next).then(() => {
        showToast(next ? 'Clipboard monitor enabled' : 'Clipboard monitor paused');
      }).catch(() => {});
    },
    onSetSidebarTab(tab) {
      store.setSidebarTab(tab);
    },
    onToggleHistorySort(alpha) {
      store.setHistorySortAlpha(alpha);
    },
    onClearHistory() {
      store.clearHistory();
    },
    onToggleBookmark(entry) {
      if (!entry) return;
      store.toggleBookmark(entry.headword, entry.lang).then((added) => {
        showToast(added ? 'Saved to bookmarks' : 'Removed from bookmarks');
      }).catch(() => {});
    },
    async onCopyPrimary(entry) {
      const targetLang = entry?.lang === 'en' ? 'id' : entry?.lang === 'id' ? 'en' : null;
      const preferred =
        (targetLang && entry?.senses?.find((s) => s.target_lang === targetLang)) ||
        entry?.senses?.[0];
      const firstDef = preferred?.definition;
      if (!firstDef) return;
      try {
        await navigator.clipboard.writeText(firstDef);
        showToast('Copied primary translation');
      } catch {
        showToast('Copy unavailable');
      }
    },
    onAddMissingWord(headword) {
      const dir = store.getState().direction;
      const lang = dir === 'id-en' ? 'id' : 'en';
      dialogs.openCustomWordDialog({
        headword,
        lang,
        target_lang: lang === 'en' ? 'id' : 'en',
      });
    },
    onEditCustomWord(entry) {
      const match = store.getState().customWords.find((w) => w.id === entry.id);
      if (match) {
        dialogs.openCustomWordDialog(match);
      } else {
        dialogs.openCustomWordDialog({
          id: entry.id,
          headword: entry.headword,
          lang: entry.lang,
          ipa: entry.ipa,
          pos: entry.senses?.[0]?.pos || '',
          target_lang: entry.senses?.[0]?.target_lang || (entry.lang === 'en' ? 'id' : 'en'),
          definition: entry.senses?.[0]?.definition || '',
          examples: entry.senses?.[0]?.examples || [],
          tags: entry.senses?.[0]?.tags || [],
        });
      }
    },
    onRetry() {
      const q = store.getState().query;
      if (q) store.runSearch(q, { recordHistory: false });
    },
    onOpenCustomWord() {
      dialogs.openCustomWordDialog();
    },
    onOpenSettings() {
      dialogs.openSettingsDialog();
    },
    onOpenData() {
      dialogs.openDataDialog();
    },
    onOpenAbout() {
      dialogs.openAboutDialog();
    },
  };

  store.subscribe((state) => {
    renderApp(root, state, callbacks);
  });

  renderApp(root, store.getState(), callbacks);
  await store.init();
  applyThemeMode(store.getState().settings.theme);

  const toolbar = document.getElementById('toolbar');
  if (toolbar) {
    toolbar.addEventListener('dblclick', (e) => {
      if (e.target.closest('button, input, select, textarea, a')) return;
      store.toggleCompact().catch(() => {});
    });
  }

  document.addEventListener('keydown', (e) => {
    const anyDialogOpen = Boolean(document.querySelector('dialog[open]'));
    if (e.key === 'Escape') {
      if (anyDialogOpen) return;
      const input = document.getElementById('search-input');
      if (store.getState().query || (input && input.value)) {
        e.preventDefault();
        callbacks.onClearSearch();
      } else {
        api.hideToTray().catch(() => {});
      }
      return;
    }

    if (anyDialogOpen) return;

    if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      focusSearch(true);
    } else if (e.altKey && !e.ctrlKey && !e.shiftKey && ['1', '2', '3'].includes(e.key)) {
      e.preventDefault();
      const map = { '1': 'auto', '2': 'en-id', '3': 'id-en' };
      store.setDirection(map[e.key]);
    } else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'm') {
      e.preventDefault();
      store.toggleCompact().catch(() => {});
    } else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'c') {
      e.preventDefault();
      callbacks.onToggleClipboard();
    } else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'd') {
      e.preventDefault();
      callbacks.onToggleBookmark(store.getState().activeEntry);
    }
  });

  await Promise.allSettled([
    api.listenEvent('clipboard-lookup', (candidate) => {
      if (typeof candidate === 'string' && candidate.trim()) {
        clearTimeout(debounceTimer);
        const input = document.getElementById('search-input');
        if (input) input.value = candidate;
        store.runSearch(candidate, { recordHistory: true });
      }
    }),
    api.listenEvent('focus-search', () => {
      focusSearch(true);
    }),
    api.listenEvent('compact-mode-changed', (enabled) => {
      store.setCompactModeFromEvent(enabled);
    }),
    api.listenEvent('clipboard-monitor-changed', (enabled) => {
      store.setClipboardMonitorFromEvent(enabled);
    }),
    api.listenEvent('open-about', () => {
      dialogs.openAboutDialog();
    }),
  ]);

  focusSearch(false);
}

bootstrap();
