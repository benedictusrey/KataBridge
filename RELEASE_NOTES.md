# KataBridge v1.1.0

Offline-first Indonesian ↔ English desktop dictionary powered by **Tauri v2**, **Rust**, **SQLite FTS5**, and **Sastrawi** morphology — now updated to the **Kamus Besar Bahasa Indonesia (KBBI Edisi VI 6.2.0)** reference corpus.

---

## Choosing Your Download

| Platform | Best Option | File to Download | Notes |
| --- | --- | --- | --- |
| **Windows 10 / 11 (x64)** | Standard Installer | `KataBridge_1.1.0_x64-setup.exe` | Recommended per-user NSIS installer with custom KataBridge icons & uninstaller |
| **Windows 10 / 11 (x64)** | Enterprise / MSI | `KataBridge_1.1.0_x64_en-US.msi` | Windows Installer package |
| **Windows 10 / 11 (x64)** | Portable (Zero Install) | `KataBridge_1.1.0_x64_portable.zip` | Unzip and run `KataBridge.exe`; stores user data cleanly beside the binary |
| **macOS 10.15+ (Apple Silicon & Intel)** | Drag-to-Applications | `KataBridge_1.1.0_universal.dmg` | Single Universal binary supporting both `arm64` (M1–M4) and `x86_64` |
| **macOS 10.15+ (Apple Silicon & Intel)** | Archive Bundle | `KataBridge_1.1.0_universal.app.tar.gz` | Direct `.app` archive (`right-click → Open` on first unsigned launch) |
| **Linux (Any Distro, x64)** | Universal AppImage | `KataBridge_1.1.0_amd64.AppImage` | Works across distros (`chmod +x` then run) |
| **Linux (Debian / Ubuntu, x64)** | APT Package | `KataBridge_1.1.0_amd64.deb` | `sudo apt install ./KataBridge_1.1.0_amd64.deb` |
| **Linux (Fedora / RHEL, x64)** | RPM Package | `KataBridge-1.1.0-1.x86_64.rpm` | `sudo dnf install ./KataBridge-1.1.0-1.x86_64.rpm` |

> **Core Corpus Only (`katabridge-core.db.gz` + `manifest.json`):** Standalone gzipped SQLite FTS5 dictionary pack for manual offline core updates via **Settings → Data & updates**.

---

## What's New in v1.1.0

- **KBBI Edisi VI 6.2.0 Corpus Upgrade & Database Optimization:** Compiles **490,727** entries (`247,611` English / `243,116` Indonesian), **1,038,969** senses, **238,286** KBBI Edisi VI definitions (`+8,232` senses over `v1.0.0`), **34,022** bilingual phrases, and **433,931** inflected forms into a substantially smaller **`202.08 MiB`** SQLite DB (`-26.8%` vs pre-compaction, `0.79 ms` release p95 lookup) with `16 KB` B-tree pages and a `WITHOUT ROWID` inflected-forms index while preserving 100% of KBBI VI, Indonesian, and bilingual coverage.
- **Cleaner Sense & Homonym Recovery:** Direct binary extraction resolves previously truncated multi-sense homonyms (e.g., `a`, `daring`) and adds newly documented KBBI 6.2.0 entries (`3s`, `abattoir`, `abeuk`, `abirateron asetat`, `aborsi spontan`).
- **Offline Build Reliability & Cross-Platform Parity:** Windows NSIS/MSI/Portable builds plus Universal macOS (`arm64` + `x86_64`) and Linux (`.AppImage` / `.deb` / `.rpm`) releases verified with `SHA256SUMS.txt` and `checksums.txt`.
