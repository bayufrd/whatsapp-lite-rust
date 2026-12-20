# whatsapp-lite-rust (`wa-lite-rs`)

Lightweight native macOS WhatsApp desktop client built in Rust (`egui` / `eframe` + `whatsapp-rust`) as a low-RAM alternative to Electron / browser WhatsApp Web (~90 MB RAM vs 1 GB+ in browser).

## Architecture

- **`crates/wa-core`**: Async WhatsApp Multi-Device client (`whatsapp-rust` + Tokio) with local SQLite session (`wa_session.db`) and chat/message/contact cache (`chats_cache.db` via `/usr/bin/sqlite3`), LID-to-PN canonicalization (`merge_lid_duplicate_chats`), AppState resync (`Contacts`, `Archive`, `Pin`), receipt tracking (`✓`, `✓✓`, read), and media/document/sticker/video downloads.
- **`crates/wa-app`**: Native `eframe` / `egui` warm-light UI (`framed-sheet` layout), responsive sidebar with `< 740px` hamburger drawer, `Chat` / `Arsip` tabs, inline Apple Color Emoji rendering (`scripts/emoji_render.swift`), WhatsApp markdown (`*bold*`, `_italic_`, `~strike~`, `` `code` ``), clickable `@mentions` & profile modal, `Cmd+V` clipboard image paste, Emoji & Sticker picker, and macOS notifications with selectable alert sounds.
- **`scripts/build_macos_app.sh`**: Packages `/Applications/wa-lite-rs.app` (`x86_64` macOS Intel) with `AppIcon.icns` and `emoji_render`.

## Build & Run (macOS Intel `x86_64`)

```bash
CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=false CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --offline --release
./scripts/build_macos_app.sh
/Applications/wa-lite-rs.app/Contents/MacOS/wa-lite-rs --self-test
open -a /Applications/wa-lite-rs.app
```

Verified on MacBook Pro Intel (`x86_64`), macOS.

## Author

Portfolio: https://dastrevas.com
