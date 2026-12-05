# KataBridge v1.0.0

Offline-first Indonesian ↔ English desktop dictionary built with **Tauri v2**, **Rust**, **SQLite FTS5**, and **Sastrawi** morphology — featuring integrated **Kamus Besar Bahasa Indonesia (KBBI Edisi VI)** explanations, centered Full (`1040×700`) and Compact (`500×400`) modes, and zero network dependency during lookups.

---

## Choosing Your Download

| Platform | Best Option | File to Download | Notes |
| --- | --- | --- | --- |
| **Windows 10 / 11 (x64)** | Standard Installer | `KataBridge_1.0.0_x64-setup.exe` | Recommended per-user NSIS installer with custom KataBridge icons & uninstaller |
| **Windows 10 / 11 (x64)** | Enterprise / MSI | `KataBridge_1.0.0_x64_en-US.msi` | Windows Installer package |
| **Windows 10 / 11 (x64)** | Portable (Zero Install) | `KataBridge_1.0.0_x64_portable.zip` | Unzip and run `KataBridge.exe`; stores user data cleanly beside the binary |
| **macOS 10.15+ (Apple Silicon & Intel)** | Drag-to-Applications | `KataBridge_1.0.0_universal.dmg` | Single Universal binary supporting both `arm64` (M1–M4) and `x86_64` |
| **macOS 10.15+ (Apple Silicon & Intel)** | Archive Bundle | `KataBridge_1.0.0_universal.app.tar.gz` | Direct `.app` archive (`right-click → Open` on first unsigned launch) |
| **Linux (Any Distro, x64)** | Universal AppImage | `KataBridge_1.0.0_amd64.AppImage` | Works across distros (`chmod +x` then run) |
| **Linux (Debian / Ubuntu, x64)** | APT Package | `KataBridge_1.0.0_amd64.deb` | `sudo apt install ./KataBridge_1.0.0_amd64.deb` |
| **Linux (Fedora / RHEL, x64)** | RPM Package | `KataBridge-1.0.0-1.x86_64.rpm` | `sudo dnf install ./KataBridge-1.0.0-1.x86_64.rpm` |

> **Core Corpus Only (`katabridge-core.db.gz` + `manifest.json`):** Standalone gzipped SQLite FTS5 dictionary pack for manual offline core updates via **Settings → Data & updates**.

---

## Highlights in v1.0.0

- **Compacted Offline Bilingual Corpus:** **489,099** core entries (`247,611` English / `241,488` Indonesian), **1,162,422** senses, **230,054** KBBI Edisi VI definitions, **34,022** bilingual phrases, and **432,118** inflected forms in a single `275.11 MiB` SQLite FTS5 core DB (`0.84 ms` p95 release query latency).
- **KBBI VI Explanations Inside English Lookups:** Searching English terms surfaces Indonesian translations together with authoritative KBBI Edisi VI definitions (`Penjelasan Bahasa Indonesia`) and separated English definitions.
- **Full (`1040×700`) & Always-on-Top Compact (`500×400`) Modes:** Launches centered on screen, switches instantly with `Ctrl+Shift+M`, offers Light & Dark Almanac themes, idle **Recent** / **Saved** quick-jump chips, and expandable details.
- **Guarded Clipboard Monitor (Windows) & Personal Dictionary:** Enabled by default (`Ctrl+Shift+C`), filtering out URLs, file paths, tokens, and multi-line text while storing custom words, history, bookmarks, and imported `.jsonl`/`.tsv` packs inside `user.db`.
- **SHA-256 Verification:** All release files are verified in `SHA256SUMS.txt` and `checksums.txt`.
