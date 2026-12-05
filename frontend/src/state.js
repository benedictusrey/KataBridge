import { DEFAULT_SETTINGS } from './api.js';

/**
 * Create the reactive KataBridge state store with monotonic requestSeq race-condition guards.
 * @param {ReturnType<import('./api.js').createApi>} api
 */
export function createStore(api) {
  let state = {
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
    settings: { ...DEFAULT_SETTINGS },
    stats: null,
    compactMode: false,
    requestSeq: 0,
    updateCheckResult: null,
    toastMessage: '',
  };

  const listeners = new Set();

  function notify() {
    for (const listener of listeners) {
      listener(state);
    }
  }

  function setState(patch) {
    state = { ...state, ...patch };
    notify();
  }

  function findNeighborIndex(neighbors, entry) {
    if (!entry || !Array.isArray(neighbors)) return -1;
    return neighbors.findIndex(
      (n) =>
        (n.id === entry.id && n.origin === entry.origin) ||
        (n.headword_norm === entry.headword_norm && n.lang === entry.lang)
    );
  }

  async function refreshHistory() {
    const history = await api.listHistory(state.historySortAlpha);
    setState({ history });
    return history;
  }

  async function refreshBookmarks() {
    const bookmarks = await api.listBookmarks();
    setState({ bookmarks });
    return bookmarks;
  }

  async function refreshCustomWords() {
    const customWords = await api.listCustomWords();
    setState({ customWords });
    return customWords;
  }

  async function refreshStats() {
    const stats = await api.getDictionaryStats();
    setState({ stats });
    return stats;
  }

  return {
    getState() {
      return state;
    },

    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },

    setToast(message) {
      setState({ toastMessage: message || '' });
    },

    async init() {
      const [settingsRes, historyRes, bookmarksRes, customRes, statsRes] =
        await Promise.allSettled([
          api.getSettings(),
          api.listHistory(state.historySortAlpha),
          api.listBookmarks(),
          api.listCustomWords(),
          api.getDictionaryStats(),
        ]);

      const settings =
        settingsRes.status === 'fulfilled' && settingsRes.value
          ? { ...DEFAULT_SETTINGS, ...settingsRes.value }
          : { ...DEFAULT_SETTINGS };

      setState({
        settings,
        direction: settings.direction || 'auto',
        compactMode: Boolean(settings.compact_mode),
        history: historyRes.status === 'fulfilled' ? historyRes.value : [],
        bookmarks: bookmarksRes.status === 'fulfilled' ? bookmarksRes.value : [],
        customWords: customRes.status === 'fulfilled' ? customRes.value : [],
        stats: statsRes.status === 'fulfilled' ? statsRes.value : null,
      });
      return state;
    },

    async runSearch(query, { recordHistory = false } = {}) {
      const seq = ++state.requestSeq;
      const nextQuery = query == null ? '' : String(query);

      if (!nextQuery.trim()) {
        setState({
          query: nextQuery,
          status: 'idle',
          response: null,
          activeEntry: null,
          errorMessage: '',
          selectedIndex: -1,
        });
        return null;
      }

      setState({
        query: nextQuery,
        status: 'loading',
        errorMessage: '',
      });

      try {
        const res = await api.searchDictionary(nextQuery, state.direction, recordHistory);
        if (seq !== state.requestSeq) {
          return null;
        }

        const activeEntry = res.exact_entry || null;
        const hasPhrases = Array.isArray(res.phrases) && res.phrases.length > 0;
        const status = activeEntry || hasPhrases ? 'ready' : 'empty';
        const selectedIndex = findNeighborIndex(res.neighbors, activeEntry);

        setState({
          status,
          response: res,
          activeEntry,
          selectedIndex,
          errorMessage: '',
        });

        if (recordHistory) {
          refreshHistory().catch(() => {});
        }

        return res;
      } catch (err) {
        if (seq !== state.requestSeq) {
          return null;
        }
        setState({
          status: 'error',
          errorMessage: err instanceof Error ? err.message : String(err),
        });
        return null;
      }
    },

    async selectEntry(id, origin) {
      const seq = ++state.requestSeq;
      setState({ status: 'loading', errorMessage: '' });
      try {
        const entry = await api.getEntry(id, origin);
        if (seq !== state.requestSeq) {
          return null;
        }
        if (!entry) {
          setState({ status: 'empty', activeEntry: null });
          return null;
        }
        const neighbors = state.response?.neighbors || [];
        const selectedIndex = findNeighborIndex(neighbors, entry);
        setState({
          status: 'ready',
          activeEntry: entry,
          selectedIndex,
          errorMessage: '',
        });
        return entry;
      } catch (err) {
        if (seq !== state.requestSeq) {
          return null;
        }
        setState({
          status: 'error',
          errorMessage: err instanceof Error ? err.message : String(err),
        });
        return null;
      }
    },

    async moveSelection(delta) {
      const neighbors = state.response?.neighbors || [];
      if (neighbors.length === 0) return null;
      let nextIdx = state.selectedIndex + delta;
      if (state.selectedIndex < 0) {
        nextIdx = delta > 0 ? 0 : neighbors.length - 1;
      } else {
        nextIdx = Math.max(0, Math.min(neighbors.length - 1, nextIdx));
      }
      const target = neighbors[nextIdx];
      if (!target) return null;
      return this.selectEntry(target.id, target.origin);
    },

    async setDirection(dir) {
      const normalized = ['auto', 'en-id', 'id-en'].includes(dir) ? dir : 'auto';
      setState({
        direction: normalized,
        settings: { ...state.settings, direction: normalized },
      });
      api.updateSettings({ ...state.settings, direction: normalized }).catch(() => {});
      if (state.query.trim()) {
        return this.runSearch(state.query, { recordHistory: false });
      }
      return null;
    },

    async cycleDirection() {
      const order = ['auto', 'en-id', 'id-en'];
      const idx = order.indexOf(state.direction);
      const next = order[(idx + 1) % order.length];
      return this.setDirection(next);
    },

    async switchAndSearch(dir, query) {
      const normalized = ['auto', 'en-id', 'id-en'].includes(dir) ? dir : 'auto';
      setState({
        direction: normalized,
        settings: { ...state.settings, direction: normalized },
      });
      api.updateSettings({ ...state.settings, direction: normalized }).catch(() => {});
      const nextQuery = query != null ? String(query) : state.query;
      if (nextQuery.trim()) {
        return this.runSearch(nextQuery, { recordHistory: true });
      }
      return null;
    },

    async toggleCompact(forceValue) {
      const next = typeof forceValue === 'boolean' ? forceValue : !state.compactMode;
      const prev = state.compactMode;
      setState({
        compactMode: next,
        settings: { ...state.settings, compact_mode: next },
      });
      try {
        const confirmed = await api.setCompactMode(next);
        setState({
          compactMode: Boolean(confirmed),
          settings: { ...state.settings, compact_mode: Boolean(confirmed) },
        });
        return confirmed;
      } catch (err) {
        setState({
          compactMode: prev,
          settings: { ...state.settings, compact_mode: prev },
          toastMessage: err instanceof Error ? err.message : String(err),
        });
        throw err;
      }
    },

    setCompactModeFromEvent(enabled) {
      const next = Boolean(enabled);
      setState({
        compactMode: next,
        settings: { ...state.settings, compact_mode: next },
      });
    },

    async setClipboardMonitor(enabled) {
      const next = Boolean(enabled);
      setState({
        settings: { ...state.settings, clipboard_monitor: next },
      });
      const confirmed = await api.setClipboardMonitor(next);
      setState({
        settings: { ...state.settings, clipboard_monitor: Boolean(confirmed) },
      });
      return confirmed;
    },

    setClipboardMonitorFromEvent(enabled) {
      setState({
        settings: { ...state.settings, clipboard_monitor: Boolean(enabled) },
      });
    },

    setSidebarTab(tab) {
      const valid = ['neighbors', 'history', 'bookmarks'].includes(tab) ? tab : 'neighbors';
      setState({ sidebarTab: valid });
      if (valid === 'history') refreshHistory().catch(() => {});
      if (valid === 'bookmarks') refreshBookmarks().catch(() => {});
    },

    async setHistorySortAlpha(sortAlpha) {
      setState({ historySortAlpha: Boolean(sortAlpha) });
      return refreshHistory();
    },

    async clearHistory() {
      await api.clearHistory();
      setState({ history: [] });
    },

    async toggleBookmark(headword, lang) {
      const hw = headword || state.activeEntry?.headword;
      const l = lang || state.activeEntry?.lang;
      if (!hw || !l) return false;
      const hwNorm = hw
        .normalize('NFD')
        .replace(/\p{Diacritic}/gu, '')
        .trim()
        .toLowerCase();
      const added = await api.toggleBookmark(hw, l);
      const nextEntry =
        state.activeEntry &&
        (state.activeEntry.headword === hw ||
          state.activeEntry.headword_norm === hwNorm) &&
        state.activeEntry.lang === l
          ? { ...state.activeEntry, is_bookmarked: added }
          : state.activeEntry;
      setState({ activeEntry: nextEntry });
      await refreshBookmarks();
      return added;
    },

    async saveCustomWord(input) {
      const id = await api.saveCustomWord(input);
      await Promise.allSettled([refreshCustomWords(), refreshStats()]);
      if (state.query.trim()) {
        await this.runSearch(state.query, { recordHistory: false });
      }
      return id;
    },

    async deleteCustomWord(id) {
      await api.deleteCustomWord(id);
      await Promise.allSettled([refreshCustomWords(), refreshStats()]);
      if (state.query.trim()) {
        await this.runSearch(state.query, { recordHistory: false });
      }
    },

    async updateSettings(partial) {
      const merged = { ...state.settings, ...partial };
      const saved = await api.updateSettings(merged);
      setState({
        settings: saved,
        compactMode: Boolean(saved.compact_mode),
        direction: saved.direction || 'auto',
      });
      return saved;
    },

    async importVocabPack(path) {
      const report = await api.importVocabPack(path);
      await refreshStats();
      if (state.query.trim()) {
        await this.runSearch(state.query, { recordHistory: false });
      }
      return report;
    },

    async exportCustomWords(destPath = null) {
      return api.exportCustomWords(destPath);
    },

    async checkUpdate(manifestUrl = null) {
      const result = await api.checkDatasetUpdate(manifestUrl);
      setState({ updateCheckResult: result });
      return result;
    },

    async applyUpdate(manifest) {
      const sha = await api.applyDatasetUpdate(manifest);
      await refreshStats();
      if (state.query.trim()) {
        await this.runSearch(state.query, { recordHistory: false });
      }
      return sha;
    },

    refreshHistory,
    refreshBookmarks,
    refreshCustomWords,
    refreshStats,
  };
}
