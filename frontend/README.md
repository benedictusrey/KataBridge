# `frontend/` — UI & Client State

Hallmark Almanac UI bundled with Vite (offline fonts, zero `innerHTML`).

- [`index.html`](index.html) — App shell, FOUC-free theme script, and native `<dialog>` hosts.
- [`src/`](src) — Application modules:
  - [`main.js`](src/main.js) — Bootstrap, keyboard shortcuts, debounced search, copy feedback, Tauri events.
  - [`render.js`](src/render.js) — Toolbar, Index/Recent/Saved rail, Printed Sheet, KBBI VI plate, Compact Mode disclosure.
  - [`state.js`](src/state.js) — Reactive store with monotonic `requestSeq` race-condition guards.
  - [`api.js`](src/api.js) — Tauri IPC bridge + offline deterministic `createMockApi()`.
  - [`dialogs.js`](src/dialogs.js) — Custom Word, Settings, and Data/Updates modals.
  - [`icons.js`](src/icons.js) — Inline DOM-created 16x16 SVG icons.
- [`styles/`](styles) — `tokens.css` (OKLCH light/dark), `base.css` (reset/caret/scrollbars), `app.css` (layout & compact rules).
- [`tests/`](tests) — Node + JSDOM unit tests (`npm test`).
