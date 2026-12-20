# Desain: `wa-lite-rs`

Tanggal: 2026-12-20
Status: Draft — menunggu persetujuan sebelum implementasi

## Tujuan & Alasan
Membuat aplikasi desktop macOS Intel (`x86_64`) super ringan berbasis **Rust native (`egui` / `eframe` + `oxidezap/whatsapp-rust`)** sebagai pengganti WhatsApp Web di Brave dan aplikasi resmi WhatsApp yang terasa berat di laptop ini.

## Ruang Lingkup (Goals / Non-Goals / Anti-Goals)

### Goals (MVP Fase 1)
- Workspace Rust modular (`wa-core`, `wa-app`) bergaya ringan seperti `gemini-tts-rs` / `ytm-rs` (target RAM ~40–70 MB, tanpa Electron/WebView/Brave).
- Koneksi langsung ke protokol multi-device WhatsApp menggunakan `whatsapp-rust` (`oxidezap/whatsapp-rust`).
- Pairing perangkat lewat **QR code** (render native di `egui`) dan opsi **pairing code**.
- Daftar chat (1:1 & grup) + pencarian chat real-time.
- Baca & kirim pesan teks real-time dengan persistensi histori lokal **SQLite** (FTS search opsional).
- Tampilan **warm-light `framed-sheet`** konsisten dengan `gemini-tts-rs` (font sistem macOS `SFNS.ttf`, ikon vektor custom).
- Packaging sebagai `/Applications/wa-lite-rs.app` (`x86_64`).

### Non-Goals (Fase 1)
- Voice/video call, screen sharing, dan plugin `.wasm` (sudah tersedia di `oxidezap/client` jika suatu saat dibutuhkan).
- Broadcast/automation/bot massal (untuk menjaga keamanan akun pribadi).

### Anti-Goals
- Membungkus `web.whatsapp.com` dengan Chromium/Electron.
- Menyimpan session/auth key dalam plaintext di repo.

## Pendekatan yang Dipertimbangkan

### Opsi A — Native Rust sendiri (`egui` + `oxidezap/whatsapp-rust`) *(Dipilih)*
- Ringan, kode ringkas & mudah dikustomisasi, UI konsisten warm-light dengan `gemini-tts-rs`.
- *Trade-off:* fitur dibangun bertahap (MVP teks dulu, media/voice note di fase berikutnya).

### Opsi B — Fork / Build `oxidezap/client` (GPUI + daemon `oxidezapd`)
- Fitur protokol hampir penuh (calls, audio/video, CLI, tray icon, FTS5, WASM plugins).
- *Trade-off:* compile jauh lebih berat di Intel Mac dan UI kurang bebas dikustomisasi.

### Opsi C — Wrapper `WKWebView` / Tauri (`web.whatsapp.com`)
- Risiko ban 0% dan fitur web 100%, tapi RAM tetap tinggi (~150–250+ MB).

## Arsitektur Workspace

```text
~/Desktop/project-repo/wa-lite-rs/
├── Cargo.toml
├── crates/
│   ├── wa-core/    # session wrapper whatsapp-rust, SQLite chat/message store, event bus
│   └── wa-app/     # GUI egui/eframe warm-light framed-sheet + QR renderer
└── docs/
    └── superpowers/specs/
```

## Rencana Fase Berikutnya (Setelah MVP)
- Fase 2: download/preview gambar & kirim lampiran gambar/dokumen.
- Fase 3: notifikasi native macOS, unread badge, dan pemutar voice note (`rodio`).
