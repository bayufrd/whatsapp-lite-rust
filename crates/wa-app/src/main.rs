mod icons;

use chrono::{Local, TimeZone};
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, Vec2};
use qrcode::QrCode;
use std::collections::HashMap;
use std::fs;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use wa_core::{
    display_jid_fallback, normalize_phone_to_jid, run_store_self_test, ChatMessage, ChatStore,
    ChatSummary, WaController, WaEvent,
};

// tasteskill v2: framed-sheet (warm light L-frame + elevated clean sheet)
const FRAME: Color32 = Color32::from_rgb(0xEE, 0xEB, 0xE3);      // Outer warm paper L-frame
const SHEET: Color32 = Color32::from_rgb(0xFC, 0xFB, 0xF8);      // Elevated clean sheet
const FIELD_BG: Color32 = Color32::from_rgb(0xF3, 0xF0, 0xE9);   // Quiet tone-step input/incoming
const BUBBLE_IN: Color32 = Color32::from_rgb(0xF5, 0xF3, 0xEE);  // Incoming soft paper bubble
const BUBBLE_OUT: Color32 = Color32::from_rgb(0xE2, 0xF2, 0xE8); // Outgoing calm sage bubble
const TRACK: Color32 = Color32::from_rgb(0xE4, 0xE0, 0xD6);      // Hover / subtle step
const HAIRLINE: Color32 = Color32::from_rgb(0xDF, 0xDA, 0xCF);   // Soft 1px rule
const ACCENT: Color32 = Color32::from_rgb(0x1E, 0x6B, 0x5A);     // Restrained deep WhatsApp teal
const INK: Color32 = Color32::from_rgb(0x1C, 0x1B, 0x18);
const INK_2: Color32 = Color32::from_rgb(0x45, 0x42, 0x3B);
const MUTED: Color32 = Color32::from_rgb(0x74, 0x6F, 0x65);
const AMBER: Color32 = Color32::from_rgb(0xB7, 0x6E, 0x12);
const DANGER: Color32 = Color32::from_rgb(0xAE, 0x26, 0x1B);

enum ConnState {
    Connecting,
    WaitingPair,
    Connected,
    LoggedOut,
}

struct WaLiteApp {
    store: ChatStore,
    controller: WaController,

    conn_state: ConnState,
    status_note: String,
    qr_payload: Option<String>,
    pair_code: Option<String>,
    phone_input: String,

    chats: Vec<ChatSummary>,
    search_query: String,
    selected_jid: Option<String>,
    messages: Vec<ChatMessage>,
    composer_text: String,
    scroll_to_bottom: bool,

    show_new_chat: bool,
    new_chat_phone: String,
    avatar_textures: HashMap<String, egui::TextureHandle>,
    media_textures: HashMap<String, (egui::TextureHandle, Vec2)>,
    emoji_textures: HashMap<String, Option<egui::TextureHandle>>,
    mention_cache: HashMap<String, (String, String)>,
    avatars_requested: bool,
    pending_image: Option<String>,
    drawer_open: bool,
    show_archived: bool,
    show_picker: bool,
    picker_tab_stickers: bool,
    profile_modal_jid: Option<String>,
    reply_to: Option<ChatMessage>,
    forward_msg: Option<ChatMessage>,
    forward_filter: String,
    hold_start: Option<(String, std::time::Instant)>,
    bubble_action_msg: Option<ChatMessage>,
    media_modal_path: Option<String>,
    media_modal_zoom: f32,
    notifications_enabled: bool,
    notify_sound_path: String,
    show_notify_settings: bool,
    confirm_logout: bool,
    last_notify_at: Option<std::time::Instant>,
    health_written: bool,
    file_tx: Sender<Option<String>>,
    file_rx: Receiver<Option<String>>,
    sound_tx: Sender<Option<String>>,
    sound_rx: Receiver<Option<String>>,
}

fn configure_theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = fs::read("/System/Library/Fonts/SFNS.ttf") {
        fonts.font_data.insert(
            "sfns".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "sfns".to_owned());
        }
    }
    if let Ok(bytes) = fs::read("/System/Library/Fonts/Apple Symbols.ttf") {
        fonts.font_data.insert(
            "apple_symbols".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.push("apple_symbols".to_owned());
        }
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(11.0, 6.0);
    style.spacing.interact_size = Vec2::new(34.0, 30.0);
    ctx.set_style(style);

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = FRAME;
    visuals.window_fill = SHEET;
    visuals.faint_bg_color = FIELD_BG;
    visuals.extreme_bg_color = SHEET;
    visuals.override_text_color = Some(INK);
    visuals.window_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.widgets.noninteractive.bg_fill = SHEET;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, INK_2);
    visuals.widgets.inactive.bg_fill = SHEET;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, INK_2);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = TRACK;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, INK);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = TRACK;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, INK);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.selection.bg_fill = Color32::from_rgb(0xD3, 0xE7, 0xDF);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.set_visuals(visuals);
}

fn fmt_ts(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn avatar_tint(jid: &str) -> (Color32, Color32) {
    // Muted editorial pastel fill + crisp dark ink (tasteskill app-screens rule)
    let palette = [
        (Color32::from_rgb(0xD8, 0xEB, 0xE4), Color32::from_rgb(0x16, 0x4E, 0x41)),
        (Color32::from_rgb(0xDC, 0xE6, 0xF2), Color32::from_rgb(0x1D, 0x41, 0x6E)),
        (Color32::from_rgb(0xEC, 0xE2, 0xDC), Color32::from_rgb(0x63, 0x3A, 0x26)),
        (Color32::from_rgb(0xE6, 0xE4, 0xEE), Color32::from_rgb(0x3D, 0x33, 0x66)),
        (Color32::from_rgb(0xEB, 0xE9, 0xD8), Color32::from_rgb(0x52, 0x4B, 0x1B)),
    ];
    let sum: usize = jid.bytes().map(|b| b as usize).sum();
    palette[sum % palette.len()]
}

fn paint_qr_code(ui: &mut egui::Ui, data: &str, size_px: f32) {
    let Ok(code) = QrCode::new(data.as_bytes()) else {
        ui.label("Gagal merender QR code.");
        return;
    };
    let width = code.width();
    let quiet = 2usize;
    let total_modules = width + quiet * 2;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size_px), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), Color32::WHITE);
    let mod_size = size_px / total_modules as f32;
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                let px = rect.left() + (x + quiet) as f32 * mod_size;
                let py = rect.top() + (y + quiet) as f32 * mod_size;
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(px, py), Vec2::splat(mod_size.ceil())),
                    0.0,
                    INK,
                );
            }
        }
    }
}

fn quiet_btn(ui: &mut egui::Ui, label: &str, fill: Color32, fg: Color32, height: f32) -> egui::Response {
    let font = egui::FontId::proportional(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let size = Vec2::new(galley.size().x + 22.0, height);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(
            fill.r().saturating_sub(10),
            fill.g().saturating_sub(10),
            fill.b().saturating_sub(10),
        )
    } else {
        fill
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
    resp
}

impl WaLiteApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_theme(&cc.egui_ctx);
        let store = ChatStore::default_mac().expect("Gagal inisialisasi SQLite cache");
        let _ = store.merge_lid_duplicate_chats(&store.session_db_path());
        let chats = store.list_chats().unwrap_or_default();
        let selected_jid = chats
            .iter()
            .find(|c| !c.archived)
            .or_else(|| chats.first())
            .map(|c| c.jid.clone());
        let messages = selected_jid
            .as_deref()
            .and_then(|j| store.list_messages(j, 200).ok())
            .unwrap_or_default();
        let controller = WaController::start(store.data_dir().to_path_buf());
        let (file_tx, file_rx) = mpsc::channel();
        let (sound_tx, sound_rx) = mpsc::channel();
        let notifications_enabled = store.get_meta("notify_enabled").as_deref() != Some("0");
        let notify_sound_path = store
            .get_meta("notify_sound")
            .filter(|p| std::path::Path::new(p).exists())
            .unwrap_or_else(|| "/System/Library/Sounds/Glass.aiff".to_string());

        Self {
            store,
            controller,
            conn_state: ConnState::Connecting,
            status_note: "Menghubungkan…".into(),
            qr_payload: None,
            pair_code: None,
            phone_input: String::new(),
            chats,
            search_query: String::new(),
            selected_jid,
            messages,
            composer_text: String::new(),
            scroll_to_bottom: true,
            show_new_chat: false,
            new_chat_phone: String::new(),
            avatar_textures: HashMap::new(),
            media_textures: HashMap::new(),
            emoji_textures: HashMap::new(),
            mention_cache: HashMap::new(),
            avatars_requested: false,
            pending_image: None,
            drawer_open: false,
            show_archived: false,
            show_picker: false,
            picker_tab_stickers: false,
            profile_modal_jid: None,
            reply_to: None,
            forward_msg: None,
            forward_filter: String::new(),
            hold_start: None,
            bubble_action_msg: None,
            media_modal_path: None,
            media_modal_zoom: 1.0,
            notifications_enabled,
            notify_sound_path,
            show_notify_settings: false,
            confirm_logout: false,
            last_notify_at: None,
            health_written: false,
            file_tx,
            file_rx,
            sound_tx,
            sound_rx,
        }
    }

    fn resolve_mention_cached(&mut self, digits: &str) -> (String, String) {
        if let Some(cached) = self.mention_cache.get(digits) {
            return cached.clone();
        }
        let resolved = self.store.resolve_mention(digits);
        self.mention_cache.insert(digits.to_string(), resolved.clone());
        resolved
    }

    fn get_or_render_emojis(&mut self, ctx: &egui::Context, keys: &[String]) {
        let mut to_render = Vec::new();
        let emoji_dir = self.store.emoji_dir();
        for k in keys {
            if self.emoji_textures.contains_key(k) {
                continue;
            }
            let path = emoji_dir.join(format!("{k}.png"));
            if !path.exists() {
                to_render.push(k.clone());
            }
        }
        if !to_render.is_empty() {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(bin_dir) = exe.parent() {
                    let helper = bin_dir.join("emoji_render");
                    if helper.exists() {
                        let mut cmd = Command::new(helper);
                        cmd.arg(&emoji_dir);
                        for k in &to_render {
                            cmd.arg(k);
                        }
                        let _ = cmd.output();
                    }
                }
            }
        }
        for k in keys {
            if self.emoji_textures.contains_key(k) {
                continue;
            }
            let path = emoji_dir.join(format!("{k}.png"));
            let loaded = fs::read(&path)
                .ok()
                .and_then(|b| image::load_from_memory(&b).ok())
                .map(|img| {
                    let rgba = img.into_rgba8();
                    let sz = [rgba.width() as usize, rgba.height() as usize];
                    let ci = egui::ColorImage::from_rgba_unmultiplied(sz, rgba.as_raw());
                    ctx.load_texture(format!("em:{k}"), ci, egui::TextureOptions::LINEAR)
                });
            self.emoji_textures.insert(k.clone(), loaded);
        }
    }

    fn render_rich_line(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        line: &str,
        base_color: Color32,
        font_size: f32,
    ) {
        #[derive(Clone, Copy)]
        enum Style {
            Normal,
            Bold,
            Italic,
            Strike,
            Code,
        }
        enum Seg {
            Text(String, Style),
            Emoji(String, String),
            Mention(String, String),
        }

        let trimmed_start = line.trim_start();
        let is_bullet = trimmed_start.starts_with("• ") || trimmed_start.starts_with("- ");
        let chars: Vec<char> = line.chars().collect();
        let mut segs: Vec<Seg> = Vec::new();
        let mut emoji_keys: Vec<String> = Vec::new();
        let mut text_buf = String::new();
        let mut i = 0;

        while i < chars.len() {
            let c = chars[i];
            if c == '@' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                let digits_len = j - (i + 1);
                if (9..=18).contains(&digits_len) {
                    if !text_buf.is_empty() {
                        segs.push(Seg::Text(std::mem::take(&mut text_buf), Style::Normal));
                    }
                    let digits: String = chars[i + 1..j].iter().collect();
                    let (jid, label) = self.resolve_mention_cached(&digits);
                    segs.push(Seg::Mention(jid, label));
                    i = j;
                    continue;
                }
            }

            if matches!(c, '*' | '_' | '~' | '`') {
                if let Some(rel_end) = chars[i + 1..].iter().position(|&ch| ch == c) {
                    let end = i + 1 + rel_end;
                    if end > i + 1 {
                        if !text_buf.is_empty() {
                            segs.push(Seg::Text(std::mem::take(&mut text_buf), Style::Normal));
                        }
                        let inner: String = chars[i + 1..end].iter().collect();
                        let st = match c {
                            '*' => Style::Bold,
                            '_' => Style::Italic,
                            '~' => Style::Strike,
                            _ => Style::Code,
                        };
                        segs.push(Seg::Text(inner, st));
                        i = end + 1;
                        continue;
                    }
                }
            }

            if is_emoji_start(c) {
                if !text_buf.is_empty() {
                    segs.push(Seg::Text(std::mem::take(&mut text_buf), Style::Normal));
                }
                let mut cluster = String::new();
                cluster.push(c);
                let mut j = i + 1;
                while j < chars.len() {
                    let nc = chars[j];
                    if nc == '\u{FE0F}' || nc == '\u{FE0E}' || ('\u{1F3FB}'..='\u{1F3FF}').contains(&nc) {
                        cluster.push(nc);
                        j += 1;
                    } else if nc == '\u{200D}' && j + 1 < chars.len() {
                        cluster.push(nc);
                        cluster.push(chars[j + 1]);
                        j += 2;
                    } else {
                        break;
                    }
                }
                let hex_key = emoji_hex_key(&cluster);
                emoji_keys.push(hex_key.clone());
                segs.push(Seg::Emoji(cluster, hex_key));
                i = j;
                continue;
            }

            text_buf.push(c);
            i += 1;
        }
        if !text_buf.is_empty() {
            segs.push(Seg::Text(text_buf, Style::Normal));
        }
        if !emoji_keys.is_empty() {
            self.get_or_render_emojis(ctx, &emoji_keys);
        }

        if segs.is_empty() {
            ui.add_space(3.0);
            return;
        }

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().item_spacing.y = 1.5;
            if is_bullet {
                ui.add_space(4.0);
            }
            for seg in segs {
                match seg {
                    Seg::Text(t, st) => {
                        let mut rt = RichText::new(t).size(font_size).color(base_color);
                        rt = match st {
                            Style::Normal => rt,
                            Style::Bold => rt.strong(),
                            Style::Italic => rt.italics(),
                            Style::Strike => rt.strikethrough(),
                            Style::Code => rt
                                .monospace()
                                .size(font_size - 0.5)
                                .background_color(Color32::from_black_alpha(14)),
                        };
                        ui.label(rt);
                    }
                    Seg::Mention(jid, label) => {
                        let resp = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(format!("@{label}"))
                                        .strong()
                                        .size(font_size)
                                        .color(ACCENT),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.profile_modal_jid = Some(jid);
                        }
                    }
                    Seg::Emoji(raw, hex_key) => {
                        if let Some(Some(tex)) = self.emoji_textures.get(&hex_key) {
                            let sz = Vec2::splat(font_size + 2.5);
                            let (er, _) = ui.allocate_exact_size(sz, egui::Sense::hover());
                            ui.painter().image(
                                tex.id(),
                                er,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            ui.label(RichText::new(raw).size(font_size).color(base_color));
                        }
                    }
                }
            }
        });
    }

    fn get_or_load_media(
        &mut self,
        ctx: &egui::Context,
        path: &str,
    ) -> Option<(egui::TextureId, Vec2)> {
        if path.is_empty() {
            return None;
        }
        if let Some((tex, sz)) = self.media_textures.get(path) {
            return Some((tex.id(), *sz));
        }
        let bytes = fs::read(path).ok()?;
        let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        let color_img = egui::ColorImage::from_rgba_unmultiplied([w, h], &img.into_raw());
        let handle = ctx.load_texture(format!("med_{path}"), color_img, egui::TextureOptions::LINEAR);
        let id = handle.id();
        let sz = Vec2::new(w as f32, h as f32);
        self.media_textures.insert(path.to_string(), (handle, sz));
        Some((id, sz))
    }

    fn trigger_pick_image(&self) {
        let tx = self.file_tx.clone();
        std::thread::spawn(move || {
            let out = Command::new("/usr/bin/osascript")
                .args([
                    "-e",
                    "POSIX path of (choose file of type {\"public.image\"} with prompt \"Pilih gambar untuk dikirim\")",
                ])
                .output();
            if let Ok(res) = out {
                if res.status.success() {
                    let p = String::from_utf8_lossy(&res.stdout).trim().to_string();
                    if !p.is_empty() {
                        let _ = tx.send(Some(p));
                        return;
                    }
                }
            }
            let _ = tx.send(None);
        });
    }

    fn try_paste_clipboard_image(&mut self) {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(img_data) = cb.get_image() {
                if let Some(rgba) = image::RgbaImage::from_raw(
                    img_data.width as u32,
                    img_data.height as u32,
                    img_data.bytes.into_owned(),
                ) {
                    let ts = chrono::Utc::now().timestamp_millis();
                    let dest = self.store.media_dir().join(format!("paste_{ts}.png"));
                    if rgba.save(&dest).is_ok() {
                        self.pending_image = Some(dest.to_string_lossy().to_string());
                        self.status_note = "Gambar siap dikirim".into();
                        return;
                    }
                }
            }
        }
        // Fallback 1: macOS raw PNGf clipboard data (screenshots / browser / preview)
        let ts = chrono::Utc::now().timestamp_millis();
        let dest = self.store.media_dir().join(format!("paste_{ts}.png"));
        let dest_str = dest.to_string_lossy().to_string();
        let osa_png = format!(
            "set f to open for access (POSIX file \"{}\") with write permission\nset eof f to 0\nwrite (the clipboard as «class PNGf») to f\nclose access f",
            dest_str.replace('"', "\\\"")
        );
        if let Ok(out) = Command::new("/usr/bin/osascript").args(["-e", &osa_png]).output() {
            if out.status.success() && dest.exists() {
                self.pending_image = Some(dest_str);
                self.status_note = "Gambar siap dikirim".into();
                return;
            }
        }
        let _ = fs::remove_file(&dest);

        // Fallback 2: image file copied in Finder (Cmd+C on a .png/.jpg/.webp file)
        if let Ok(out) = Command::new("/usr/bin/osascript")
            .args(["-e", "POSIX path of (the clipboard as «class furl»)"])
            .output()
        {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let lower = p.to_ascii_lowercase();
                if !p.is_empty()
                    && (lower.ends_with(".png")
                        || lower.ends_with(".jpg")
                        || lower.ends_with(".jpeg")
                        || lower.ends_with(".webp"))
                    && std::path::Path::new(&p).exists()
                {
                    self.pending_image = Some(p);
                    self.status_note = "Gambar siap dikirim".into();
                }
            }
        }
    }

    fn get_or_load_avatar(
        &mut self,
        ctx: &egui::Context,
        jid: &str,
        path: &str,
    ) -> Option<egui::TextureId> {
        if path.is_empty() {
            return None;
        }
        if let Some(tex) = self.avatar_textures.get(jid) {
            return Some(tex.id());
        }
        let bytes = fs::read(path).ok()?;
        let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        let mut rgba = img.into_raw();
        // Mask pixels outside circle to transparent so avatar renders cleanly circular
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        let r2 = (cx.min(cy) - 1.0).powi(2);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                if dx * dx + dy * dy > r2 {
                    rgba[(y * w + x) * 4 + 3] = 0;
                }
            }
        }
        let color_img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        let handle = ctx.load_texture(format!("av_{jid}"), color_img, egui::TextureOptions::LINEAR);
        let id = handle.id();
        self.avatar_textures.insert(jid.to_string(), handle);
        Some(id)
    }

    fn request_missing_avatars(&mut self) {
        if !matches!(self.conn_state, ConnState::Connected) || self.avatars_requested {
            return;
        }
        let missing: Vec<String> = self
            .chats
            .iter()
            .filter(|c| c.avatar_path.is_empty())
            .take(25)
            .map(|c| c.jid.clone())
            .collect();
        if !missing.is_empty() {
            self.avatars_requested = true;
            self.controller.fetch_avatars(missing);
        }
    }

    fn reload_chats(&mut self) {
        match self.store.list_chats() {
            Ok(list) => {
                self.chats = list;
                if self.selected_jid.is_none() {
                    self.selected_jid = self
                        .chats
                        .iter()
                        .find(|c| !c.archived)
                        .or_else(|| self.chats.first())
                        .map(|c| c.jid.clone());
                }
            }
            Err(e) => {
                self.status_note = format!("Gagal muat daftar chat: {e}");
            }
        }
    }

    fn reload_selected_messages(&mut self) {
        if let Some(jid) = self.selected_jid.as_deref() {
            match self.store.list_messages(jid, 200) {
                Ok(msgs) => self.messages = msgs,
                Err(e) => self.status_note = format!("Gagal muat pesan: {e}"),
            }
        } else {
            self.messages.clear();
        }
    }

    fn drain_events(&mut self) {
        while let Ok(opt_path) = self.file_rx.try_recv() {
            if let Some(p) = opt_path {
                self.pending_image = Some(p);
            }
        }
        while let Ok(opt_snd) = self.sound_rx.try_recv() {
            if let Some(p) = opt_snd {
                self.notify_sound_path = p.clone();
                let _ = self.store.set_meta("notify_sound", &p);
                let _ = Command::new("/usr/bin/afplay").arg(&p).spawn();
            }
        }
        let mut dirty_chats = false;
        let mut dirty_msgs = false;
        let mut dirty_avatars = false;
        let mut dirty_scroll = false;
        let mut mark_read_jid: Option<String> = None;

        while let Ok(ev) = self.controller.ev_rx.try_recv() {
            match ev {
                WaEvent::Connecting => {
                    self.conn_state = ConnState::Connecting;
                    self.status_note = "Menghubungkan…".into();
                }
                WaEvent::QrCode(code) => {
                    self.conn_state = ConnState::WaitingPair;
                    self.qr_payload = Some(code);
                    self.status_note = "Menunggu scan QR".into();
                }
                WaEvent::PairCode(code) => {
                    self.conn_state = ConnState::WaitingPair;
                    self.pair_code = Some(code);
                    self.status_note = "Menunggu kode pairing".into();
                }
                WaEvent::Connected => {
                    self.conn_state = ConnState::Connected;
                    self.qr_payload = None;
                    self.pair_code = None;
                    self.status_note = "Terhubung".into();
                    self.avatars_requested = false;
                    dirty_chats = true;
                    dirty_msgs = true;
                    dirty_avatars = true;
                }
                WaEvent::LoggedOut => {
                    self.conn_state = ConnState::LoggedOut;
                    self.qr_payload = None;
                    self.pair_code = None;
                    self.status_note = "Terputus".into();
                }
                WaEvent::ChatsUpdated => {
                    dirty_chats = true;
                    dirty_msgs = true;
                    dirty_avatars = true;
                }
                WaEvent::NewMessage { chat_jid } => {
                    dirty_chats = true;
                    if self.selected_jid.as_deref() == Some(chat_jid.as_str()) {
                        mark_read_jid = Some(chat_jid);
                        dirty_msgs = true;
                        dirty_scroll = true;
                    }
                }
                WaEvent::IncomingNotify { chat_jid, sender, text } => {
                    let is_archived = self.chats.iter().any(|c| c.jid == chat_jid && c.archived);
                    let ok_cooldown = self
                        .last_notify_at
                        .map(|t| t.elapsed() >= std::time::Duration::from_millis(1200))
                        .unwrap_or(true);
                    if self.notifications_enabled && !is_archived && ok_cooldown {
                        self.last_notify_at = Some(std::time::Instant::now());
                        let title = self
                            .chats
                            .iter()
                            .find(|c| c.jid == chat_jid)
                            .map(|c| c.name.clone())
                            .unwrap_or(sender);
                        trigger_mac_notification(&title, &text, &self.notify_sound_path);
                    }
                }
                WaEvent::Error(msg) => {
                    self.status_note = msg;
                }
            }
        }

        if let Some(jid) = mark_read_jid {
            let _ = self.store.mark_read(&jid);
        }
        if dirty_chats {
            self.reload_chats();
        }
        if dirty_msgs {
            self.reload_selected_messages();
        }
        if dirty_avatars {
            self.request_missing_avatars();
        }
        if dirty_scroll {
            self.scroll_to_bottom = true;
        }
    }

    fn render_sidebar_contents(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, compact: bool) {
        // Brand + actions row
        ui.horizontal(|ui| {
            let (mark_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
            icons::paint_chat_mark(ui.painter(), mark_r, ACCENT);
            ui.label(RichText::new("wa-lite-rs").strong().size(15.5).color(INK));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if compact && self.selected_jid.is_some() {
                    if icons::icon_button(ui, Vec2::splat(28.0), "Kembali ke chat", icons::paint_menu)
                        .clicked()
                    {
                        self.drawer_open = false;
                    }
                }
                if icons::icon_button(
                    ui,
                    Vec2::splat(28.0),
                    "Logout & reset sesi",
                    icons::paint_reset,
                )
                .clicked()
                {
                    self.confirm_logout = true;
                }
                if icons::icon_button(ui, Vec2::splat(28.0), "Chat baru", icons::paint_plus)
                    .clicked()
                {
                    self.show_new_chat = true;
                }
                let bell_tip = if self.notifications_enabled {
                    "Setelan notifikasi & nada dering (aktif)"
                } else {
                    "Setelan notifikasi & nada dering (mute)"
                };
                let muted_flag = !self.notifications_enabled;
                if icons::icon_button(ui, Vec2::splat(28.0), bell_tip, |p, r, c| {
                    icons::paint_bell(p, r, c, muted_flag);
                })
                .clicked()
                {
                    self.show_notify_settings = !self.show_notify_settings;
                }
            });
        });

        // Status subtitle
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let dot_color = match self.conn_state {
                ConnState::Connected => ACCENT,
                ConnState::Connecting | ConnState::WaitingPair => AMBER,
                ConnState::LoggedOut => DANGER,
            };
            let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
            ui.painter().circle_filled(dot_r.center(), 3.5, dot_color);
            ui.label(RichText::new(&self.status_note).size(11.5).color(MUTED));
        });

        ui.add_space(12.0);

        // Quiet Search Field
        egui::Frame::NONE
            .fill(SHEET)
            .corner_radius(CornerRadius::same(9))
            .stroke(Stroke::new(1.0_f32, HAIRLINE))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search_query)
                        .frame(false)
                        .hint_text("Cari chat atau nomor…")
                        .desired_width(f32::INFINITY),
                );
            });

        ui.add_space(10.0);

        // Scrollable Chat List (active chat = elevated white pill)
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut clicked_jid: Option<String> = None;
        let mut toggle_pin: Option<(String, bool)> = None;
        let mut toggle_archive: Option<(String, bool)> = None;
        let chats_snapshot = self.chats.clone();
        let archived_count = chats_snapshot.iter().filter(|c| c.archived).count();

        egui::Frame::NONE
            .fill(FIELD_BG)
            .corner_radius(CornerRadius::same(9))
            .stroke(Stroke::new(1.0_f32, HAIRLINE))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let main_bg = if !self.show_archived { SHEET } else { Color32::TRANSPARENT };
                    let main_fg = if !self.show_archived { INK } else { MUTED };
                    if quiet_btn(ui, "Chat", main_fg, main_bg, 24.0).clicked() {
                        self.show_archived = false;
                    }
                    let arch_label = if archived_count > 0 {
                        format!("Arsip ({archived_count})")
                    } else {
                        "Arsip".to_string()
                    };
                    let arch_bg = if self.show_archived { SHEET } else { Color32::TRANSPARENT };
                    let arch_fg = if self.show_archived { INK } else { MUTED };
                    if quiet_btn(ui, &arch_label, arch_fg, arch_bg, 24.0).clicked() {
                        self.show_archived = true;
                    }
                });
            });
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let list_w = ui.available_width();
                ui.set_max_width(list_w);
                for chat in &chats_snapshot {
                    if q.is_empty() && chat.archived != self.show_archived {
                        continue;
                    }
                    if !q.is_empty()
                        && !chat.name.to_ascii_lowercase().contains(&q)
                        && !chat.jid.to_ascii_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let is_sel = self.selected_jid.as_deref() == Some(chat.jid.as_str());
                    let fill = if is_sel { SHEET } else { Color32::TRANSPARENT };
                    let stroke = if is_sel {
                        Stroke::new(1.0_f32, HAIRLINE)
                    } else {
                        Stroke::NONE
                    };
                    let avatar_tid = self.get_or_load_avatar(ctx, &chat.jid, &chat.avatar_path);

                    let resp = egui::Frame::NONE
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            let inner_w = (list_w - 30.0).max(120.0);
                            ui.set_width(inner_w);
                            ui.set_max_width(inner_w);
                            ui.horizontal(|ui| {
                                let (av_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::hover());
                                if let Some(tid) = avatar_tid {
                                    ui.painter().image(
                                        tid,
                                        av_rect,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    let (av_bg, av_fg) = avatar_tint(&chat.jid);
                                    ui.painter().circle_filled(av_rect.center(), 19.0, av_bg);
                                    let initial = chat
                                        .name
                                        .chars()
                                        .next()
                                        .unwrap_or('W')
                                        .to_ascii_uppercase()
                                        .to_string();
                                    ui.painter().text(
                                        av_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        initial,
                                        egui::FontId::proportional(14.5),
                                        av_fg,
                                    );
                                }
                                ui.add_space(4.0);
                                let col_w = (inner_w - 46.0).max(70.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(col_w, 38.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_max_width(col_w);
                                        ui.horizontal(|ui| {
                                            ui.set_max_width(col_w);
                                            let title_w = (col_w - 44.0).max(40.0);
                                            ui.allocate_ui(Vec2::new(title_w, 18.0), |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&chat.name)
                                                            .strong()
                                                            .size(13.5)
                                                            .color(INK),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(fmt_ts(chat.last_ts))
                                                            .size(10.5)
                                                            .color(MUTED),
                                                    );
                                                },
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.set_max_width(col_w);
                                            let reserve = if chat.unread_count > 0 && chat.pinned > 0 {
                                                38.0
                                            } else if chat.unread_count > 0 || chat.pinned > 0 {
                                                22.0
                                            } else {
                                                0.0
                                            };
                                            let prev_w = (col_w - reserve).max(40.0);
                                            ui.allocate_ui(Vec2::new(prev_w, 18.0), |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&chat.last_message)
                                                            .size(12.0)
                                                            .color(MUTED),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                            if chat.unread_count > 0 || chat.pinned > 0 {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if chat.pinned > 0 {
                                                            let (pr, _) = ui.allocate_exact_size(
                                                                Vec2::splat(13.0),
                                                                egui::Sense::hover(),
                                                            );
                                                            icons::paint_pin(ui.painter(), pr, MUTED);
                                                        }
                                                        if chat.unread_count > 0 {
                                                            let (b_rect, _) = ui.allocate_exact_size(
                                                                Vec2::splat(17.0),
                                                                egui::Sense::hover(),
                                                            );
                                                            ui.painter().circle_filled(
                                                                b_rect.center(),
                                                                8.5,
                                                                ACCENT,
                                                            );
                                                            ui.painter().text(
                                                                b_rect.center(),
                                                                egui::Align2::CENTER_CENTER,
                                                                chat.unread_count.to_string(),
                                                                egui::FontId::proportional(10.0),
                                                                Color32::WHITE,
                                                            );
                                                        }
                                                    },
                                                );
                                            }
                                        });
                                    },
                                );
                            });
                        })
                    .response
                    .interact(egui::Sense::click());
                if resp.clicked() {
                    clicked_jid = Some(chat.jid.clone());
                }
                let is_pinned = chat.pinned > 0;
                let is_archived = chat.archived;
                resp.context_menu(|ui| {
                    let label = if is_pinned {
                        "Lepas Pin Chat"
                    } else {
                        "Pin Chat ke Atas"
                    };
                    if ui.button(label).clicked() {
                        toggle_pin = Some((chat.jid.clone(), !is_pinned));
                        ui.close_menu();
                    }
                    let arch_label = if is_archived {
                        "Keluarkan dari Arsip"
                    } else {
                        "Arsipkan Chat"
                    };
                    if ui.button(arch_label).clicked() {
                        toggle_archive = Some((chat.jid.clone(), !is_archived));
                        ui.close_menu();
                    }
                });
                ui.add_space(2.0);
            }
        });
        if let Some((jid, pin)) = toggle_pin {
            self.controller.set_pinned(jid, pin);
        }
        if let Some((jid, arch)) = toggle_archive {
            self.controller.set_archived(jid, arch);
        }
        if let Some(jid) = clicked_jid {
            self.selected_jid = Some(jid.clone());
            let _ = self.store.mark_read(&jid);
            self.reload_chats();
            self.reload_selected_messages();
            self.scroll_to_bottom = true;
            if compact {
                self.drawer_open = false;
            }
        }
    }

    fn send_current_message(&mut self) {
        let Some(jid) = self.selected_jid.clone() else {
            return;
        };
        let text = self.composer_text.trim().to_string();
        if let Some(img_path) = self.pending_image.take() {
            self.composer_text.clear();
            self.reply_to = None;
            self.controller.send_image(jid, img_path, text);
            return;
        }
        if text.is_empty() {
            return;
        }
        self.composer_text.clear();
        if let Some(rep) = self.reply_to.take() {
            self.controller.send_reply(jid, text, rep.id, rep.text);
        } else {
            self.controller.send_text(jid, text);
        }
    }
}

impl eframe::App for WaLiteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        ctx.request_repaint_after(std::time::Duration::from_millis(120));

        let dropped_img = ctx.input(|i| {
            i.raw.dropped_files.iter().find_map(|f| {
                let p = f.path.as_ref()?;
                let lower = p.to_string_lossy().to_ascii_lowercase();
                if lower.ends_with(".png")
                    || lower.ends_with(".jpg")
                    || lower.ends_with(".jpeg")
                    || lower.ends_with(".webp")
                {
                    Some(p.to_string_lossy().to_string())
                } else {
                    None
                }
            })
        });
        if let Some(p) = dropped_img {
            if self.selected_jid.is_some() {
                self.pending_image = Some(p);
                self.status_note = "Gambar siap dikirim".into();
            }
        }

        let paste_triggered = ctx.input(|i| {
            ((i.modifiers.command || i.modifiers.mac_cmd || i.modifiers.ctrl)
                && i.key_pressed(egui::Key::V))
                || i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Paste(_)))
        });
        if paste_triggered && self.selected_jid.is_some() {
            self.try_paste_clipboard_image();
        }

        let screen_w = ctx.screen_rect().width();
        let compact = screen_w < 740.0;
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            ctx.screen_rect(),
            0.0,
            FRAME,
        );

        // 1. Calm Left Sidebar on the Warm L-Frame (auto-collapses to hamburger drawer on narrow windows)
        if !compact {
            let side_w = (screen_w * 0.30).clamp(245.0, 304.0);
            egui::SidePanel::left("chat_sidebar")
                .exact_width(side_w)
                .min_width(side_w)
                .max_width(side_w)
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    egui::Frame::NONE
                        .fill(FRAME)
                        .inner_margin(Margin {
                            left: 14,
                            right: 8,
                            top: 14,
                            bottom: 14,
                        }),
                )
                .show(ctx, |ui| {
                    self.render_sidebar_contents(ui, ctx, false);
                });
        }

        // 2. Elevated Main Sheet (Pairing, Compact Drawer, or Conversation)
        let needs_pairing = !matches!(self.conn_state, ConnState::Connected)
            && (self.qr_payload.is_some() || self.pair_code.is_some() || self.chats.is_empty());

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(FRAME)
                    .inner_margin(if compact {
                        Margin::same(8)
                    } else {
                        Margin {
                            left: 4,
                            right: 14,
                            top: 14,
                            bottom: 14,
                        }
                    }),
            )
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(SHEET)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0_f32, HAIRLINE))
                    .inner_margin(Margin::same(0))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        if needs_pairing {
                            ui.centered_and_justified(|ui| {
                                ui.set_max_width(400.0);
                                ui.vertical_centered(|ui| {
                                    ui.add_space(24.0);
                                    ui.label(
                                        RichText::new("Tautkan WhatsApp")
                                            .size(20.0)
                                            .strong()
                                            .color(INK),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(
                                            "Setelan  ·  Perangkat Tertaut  ·  Tautkan Perangkat",
                                        )
                                        .size(12.5)
                                        .color(MUTED),
                                    );
                                    ui.add_space(22.0);

                                    if let Some(qr) = self.qr_payload.as_deref() {
                                        egui::Frame::NONE
                                            .fill(Color32::WHITE)
                                            .corner_radius(CornerRadius::same(12))
                                            .stroke(Stroke::new(1.0_f32, HAIRLINE))
                                            .inner_margin(Margin::same(12))
                                            .show(ui, |ui| {
                                                paint_qr_code(ui, qr, 220.0);
                                            });
                                    } else if let Some(code) = self.pair_code.as_deref() {
                                        egui::Frame::NONE
                                            .fill(FIELD_BG)
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::symmetric(28, 18))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(code)
                                                        .size(28.0)
                                                        .strong()
                                                        .monospace()
                                                        .color(ACCENT),
                                                );
                                            });
                                    } else {
                                        ui.label(
                                            RichText::new("Membuat QR code…").color(MUTED),
                                        );
                                    }

                                    ui.add_space(22.0);
                                    ui.label(
                                        RichText::new("Atau tautkan pakai nomor HP")
                                            .size(12.0)
                                            .color(MUTED),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(36.0);
                                        egui::Frame::NONE
                                            .fill(FIELD_BG)
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::symmetric(10, 6))
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut self.phone_input)
                                                        .frame(false)
                                                        .hint_text("628123456789")
                                                        .desired_width(190.0),
                                                );
                                            });
                                        if quiet_btn(ui, "Minta Kode", INK, SHEET, 32.0).clicked() {
                                            let p = self.phone_input.trim().to_string();
                                            if !p.is_empty() {
                                                self.controller.start_pair_code(p);
                                            }
                                        }
                                    });
                                });
                            });
                        } else if compact && (self.drawer_open || self.selected_jid.is_none()) {
                            egui::Frame::NONE
                                .fill(FRAME)
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    self.render_sidebar_contents(ui, ctx, true);
                                });
                        } else if let Some(active_jid) = self.selected_jid.clone() {
                            let active_chat =
                                self.chats.iter().find(|c| c.jid == active_jid).cloned();
                            let chat_title = active_chat
                                .as_ref()
                                .map(|c| c.name.clone())
                                .unwrap_or_else(|| display_jid_fallback(&active_jid));
                            let active_av = active_chat
                                .as_ref()
                                .and_then(|c| self.get_or_load_avatar(ctx, &c.jid, &c.avatar_path));
                            let is_group = active_chat.as_ref().map(|c| c.is_group).unwrap_or(false);

                            // 1. Chat Header
                            let hdr_pad = if compact { Margin::symmetric(14, 11) } else { Margin::symmetric(20, 14) };
                            egui::Frame::NONE
                                .fill(SHEET)
                                .inner_margin(hdr_pad)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if compact {
                                            if icons::icon_button(
                                                ui,
                                                Vec2::splat(32.0),
                                                "Daftar chat",
                                                icons::paint_menu,
                                            )
                                            .clicked()
                                            {
                                                self.drawer_open = true;
                                            }
                                            ui.add_space(4.0);
                                        }
                                        let hdr_resp = ui
                                            .horizontal(|ui| {
                                                let (av_rect, _) = ui.allocate_exact_size(
                                                    Vec2::splat(36.0),
                                                    egui::Sense::hover(),
                                                );
                                                if let Some(tid) = active_av {
                                                    ui.painter().image(
                                                        tid,
                                                        av_rect,
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            Pos2::new(1.0, 1.0),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                } else {
                                                    let (av_bg, av_fg) = avatar_tint(&active_jid);
                                                    ui.painter()
                                                        .circle_filled(av_rect.center(), 18.0, av_bg);
                                                    let initial = chat_title
                                                        .chars()
                                                        .next()
                                                        .unwrap_or('W')
                                                        .to_ascii_uppercase()
                                                        .to_string();
                                                    ui.painter().text(
                                                        av_rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        initial,
                                                        egui::FontId::proportional(14.0),
                                                        av_fg,
                                                    );
                                                }
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        RichText::new(&chat_title)
                                                            .strong()
                                                            .size(15.0)
                                                            .color(INK),
                                                    );
                                                    ui.label(
                                                        RichText::new(display_jid_fallback(&active_jid))
                                                            .size(11.5)
                                                            .color(MUTED),
                                                    );
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if hdr_resp.clicked() {
                                            self.profile_modal_jid = Some(active_jid.clone());
                                        }
                                    });
                                });

                            let (lr, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(lr, 0.0, HAIRLINE);

                            // 2. Scrollable Messages Area (explicitly sized above composer)
                            let has_err = self.status_note.starts_with("Gagal") || self.status_note.starts_with("Belum");
                            let est_lines = self.composer_text.lines().count().max(1)
                                + (self.composer_text.len() / 48);
                            let composer_extra = ((est_lines.saturating_sub(1)) as f32 * 17.0).min(88.0);
                            let composer_reserve = if self.pending_image.is_some() {
                                320.0 + composer_extra
                            } else if self.reply_to.is_some() || has_err {
                                108.0 + composer_extra
                            } else {
                                74.0 + composer_extra
                            };
                            let msg_area_h = (ui.available_height() - composer_reserve).max(120.0);
                            let msgs_snapshot = self.messages.clone();
                            let msg_pad = if compact { Margin::symmetric(12, 6) } else { Margin::symmetric(24, 6) };
                            egui::Frame::NONE
                                .fill(SHEET)
                                .inner_margin(msg_pad)
                                .show(ui, |ui| {
                                    let inner_h = (msg_area_h - 14.0).max(80.0);
                                    let scroll = egui::ScrollArea::vertical()
                                        .id_salt(&active_jid)
                                        .max_height(inner_h)
                                        .auto_shrink([false, false])
                                        .stick_to_bottom(true);
                                    scroll.show(ui, |ui| {
                                        ui.add_space(6.0);
                                        if msgs_snapshot.is_empty() {
                                            ui.add_space(40.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(
                                                        "Belum ada pesan teks di chat ini.",
                                                    )
                                                    .size(13.0)
                                                    .color(MUTED),
                                                );
                                            });
                                        }
                                        let max_bubble = if compact {
                                            (ui.available_width() * 0.78).clamp(180.0, 360.0)
                                        } else {
                                            (ui.available_width() * 0.66).clamp(220.0, 520.0)
                                        };
                                        for msg in &msgs_snapshot {
                                            let is_sticker = msg.media_path.ends_with(".webp");
                                            let media_tex = if is_sticker {
                                                self.get_or_load_media(ctx, &msg.media_path)
                                            } else {
                                                None
                                            };
                                            let align = if msg.from_me {
                                                egui::Align::Max
                                            } else {
                                                egui::Align::Min
                                            };
                                            ui.with_layout(
                                                egui::Layout::top_down(align),
                                                |ui| {
                                                    let bg = if is_sticker && media_tex.is_some() {
                                                        Color32::TRANSPARENT
                                                    } else if msg.from_me {
                                                        BUBBLE_OUT
                                                    } else {
                                                        BUBBLE_IN
                                                    };
                                                    let stroke = if is_sticker && media_tex.is_some() {
                                                        Stroke::NONE
                                                    } else if msg.from_me {
                                                        Stroke::new(1.0_f32, Color32::from_rgb(0xC2, 0xDF, 0xCE))
                                                    } else {
                                                        Stroke::new(1.0_f32, HAIRLINE)
                                                    };
                                                    let bubble_resp = egui::Frame::NONE
                                                        .fill(bg)
                                                        .stroke(stroke)
                                                        .corner_radius(CornerRadius::same(14))
                                                        .inner_margin(Margin::symmetric(12, 8))
                                                        .show(ui, |ui| {
                                                            ui.set_max_width(max_bubble);
                                                            ui.with_layout(
                                                                egui::Layout::top_down(egui::Align::Min),
                                                                |ui| {
                                                                    if is_group && !msg.from_me {
                                                                        ui.label(
                                                                            RichText::new(&msg.sender_name)
                                                                                .strong()
                                                                                .size(11.5)
                                                                                .color(ACCENT),
                                                                        );
                                                                    }
                                                                    if is_sticker {
                                                                        if let Some((tid, orig_sz)) = media_tex {
                                                                            let scale = (140.0 / orig_sz.x.max(orig_sz.y)).min(1.0);
                                                                            let draw_sz = orig_sz * scale;
                                                                            let (m_rect, _) = ui.allocate_exact_size(draw_sz, egui::Sense::hover());
                                                                            ui.painter().image(
                                                                                tid,
                                                                                m_rect,
                                                                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                                                Color32::WHITE,
                                                                            );
                                                                            ui.add_space(4.0);
                                                                        }
                                                                    } else if !msg.media_path.is_empty() {
                                                                        let fname = std::path::Path::new(&msg.media_path)
                                                                            .file_name()
                                                                            .and_then(|s| s.to_str())
                                                                            .unwrap_or("File");
                                                                        if quiet_btn(ui, fname, SHEET, ACCENT, 26.0).clicked() {
                                                                            self.media_modal_path = Some(msg.media_path.clone());
                                                                            self.media_modal_zoom = 1.0;
                                                                        }
                                                                        ui.add_space(4.0);
                                                                    }
                                                                    let hide_placeholder = (is_sticker && media_tex.is_some() && msg.text == "[Stiker]")
                                                                        || (!msg.media_path.is_empty() && (msg.text == "[Gambar]" || msg.text == "[Video]"));
                                                                    if !hide_placeholder {
                                                                        ui.scope(|ui| {
                                                                            ui.spacing_mut().interact_size.y = 0.0;
                                                                            ui.spacing_mut().item_spacing.y = 2.0;
                                                                            for ln in msg.text.lines() {
                                                                                let needs_rich = ln.chars().any(is_emoji_start)
                                                                                    || ln.contains('@')
                                                                                    || ln.contains('*')
                                                                                    || ln.contains('_')
                                                                                    || ln.contains('~')
                                                                                    || ln.contains('`');
                                                                                if needs_rich {
                                                                                    self.render_rich_line(ui, ctx, ln, INK, 13.5);
                                                                                } else if ln.is_empty() {
                                                                                    ui.add_space(4.0);
                                                                                } else {
                                                                                    ui.add(
                                                                                        egui::Label::new(
                                                                                            RichText::new(ln)
                                                                                                .size(13.5)
                                                                                                .color(INK),
                                                                                        )
                                                                                        .wrap(),
                                                                                    );
                                                                                }
                                                                            }
                                                                        });
                                                                    }
                                                                    let msg_for_menu = msg.clone();
                                                                    ui.horizontal(|ui| {
                                                                        ui.label(
                                                                            RichText::new(fmt_ts(
                                                                                msg.timestamp,
                                                                            ))
                                                                            .size(10.0)
                                                                            .color(MUTED),
                                                                        );
                                                                        if msg.from_me {
                                                                            let (tr, _) = ui.allocate_exact_size(
                                                                                Vec2::new(18.0, 12.0),
                                                                                egui::Sense::hover(),
                                                                            );
                                                                            icons::paint_ticks(
                                                                                ui.painter(),
                                                                                tr,
                                                                                msg.status,
                                                                                MUTED,
                                                                                Color32::from_rgb(0x0B, 0x84, 0xFF),
                                                                            );
                                                                        }
                                                                        ui.add_space(2.0);
                                                                        ui.scope(|ui| {
                                                                            ui.visuals_mut().button_frame = false;
                                                                            ui.menu_button(
                                                                                RichText::new("▾").size(12.0).color(MUTED),
                                                                                |ui| {
                                                                                    if ui.button("Balas (Reply)").clicked() {
                                                                                        self.reply_to = Some(msg_for_menu.clone());
                                                                                        ui.close_menu();
                                                                                    }
                                                                                    if ui.button("Teruskan (Forward)").clicked() {
                                                                                        self.forward_msg = Some(msg_for_menu.clone());
                                                                                        ui.close_menu();
                                                                                    }
                                                                                    if ui.button("Salin Teks").clicked() {
                                                                                        if let Ok(mut cb) = arboard::Clipboard::new() {
                                                                                            let _ = cb.set_text(msg_for_menu.text.clone());
                                                                                        }
                                                                                        ui.close_menu();
                                                                                    }
                                                                                    if ui.button("Hapus untuk Saya").clicked() {
                                                                                        self.controller.delete_local_message(
                                                                                            msg_for_menu.chat_jid.clone(),
                                                                                            msg_for_menu.id.clone(),
                                                                                        );
                                                                                        ui.close_menu();
                                                                                    }
                                                                                    if msg_for_menu.from_me && ui.button("Tarik Pesan (Unsend)").clicked() {
                                                                                        self.controller.revoke_message(
                                                                                            msg_for_menu.chat_jid.clone(),
                                                                                            msg_for_menu.id.clone(),
                                                                                        );
                                                                                        ui.close_menu();
                                                                                    }
                                                                                },
                                                                            );
                                                                        });
                                                                    });
                                                                },
                                                            );
                                                        })
                                                        .response;
                                                    if bubble_resp.hovered()
                                                        && ui.input(|i| i.pointer.secondary_clicked())
                                                    {
                                                        self.bubble_action_msg = Some(msg.clone());
                                                    }
                                                },
                                            );
                                            ui.add_space(6.0);
                                        }
                                        ui.add_space(6.0);
                                        if self.scroll_to_bottom {
                                            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                                            self.scroll_to_bottom = false;
                                        }
                                    });
                                });

                            let (cb_rule, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(cb_rule, 0.0, HAIRLINE);

                            if let Some(rep) = self.reply_to.clone() {
                                egui::Frame::NONE
                                    .fill(FIELD_BG)
                                    .inner_margin(Margin::symmetric(18, 6))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let preview: String = rep.text.chars().take(65).collect();
                                            ui.label(
                                                RichText::new(format!("Membalas {}: {preview}", rep.sender_name))
                                                    .size(12.0)
                                                    .color(ACCENT),
                                            );
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if quiet_btn(ui, "Batal", SHEET, DANGER, 22.0).clicked() {
                                                    self.reply_to = None;
                                                }
                                            });
                                        });
                                    });
                            }

                            if has_err {
                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(0xFB, 0xEE, 0xEC))
                                    .inner_margin(Margin::symmetric(18, 6))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&self.status_note)
                                                    .size(12.0)
                                                    .color(DANGER),
                                            );
                                        });
                                    });
                            }

                            // 3. Bottom Composer
                            if let Some(pending) = self.pending_image.clone() {
                                let preview_tex = self.get_or_load_media(ctx, &pending);
                                egui::Frame::NONE
                                    .fill(FIELD_BG)
                                    .stroke(Stroke::new(1.0_f32, HAIRLINE))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.vertical_centered(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Preview Gambar")
                                                        .strong()
                                                        .size(12.5)
                                                        .color(INK),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if quiet_btn(ui, "Batal", SHEET, DANGER, 24.0)
                                                            .clicked()
                                                        {
                                                            self.pending_image = None;
                                                        }
                                                    },
                                                );
                                            });
                                            ui.add_space(6.0);
                                            if let Some((tid, orig_sz)) = preview_tex {
                                                let max_w = (ui.available_width() - 16.0).clamp(160.0, 320.0);
                                                let scale = (max_w / orig_sz.x).min(220.0 / orig_sz.y).min(1.0);
                                                let sz = orig_sz * scale;
                                                let (r, _) = ui.allocate_exact_size(sz, egui::Sense::hover());
                                                ui.painter().image(
                                                    tid,
                                                    r,
                                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                    Color32::WHITE,
                                                );
                                            }
                                            ui.add_space(4.0);
                                            let fname = std::path::Path::new(&pending)
                                                .file_name()
                                                .and_then(|s| s.to_str())
                                                .unwrap_or("gambar");
                                            ui.label(
                                                RichText::new(fname).size(11.0).color(MUTED),
                                            );
                                        });
                                    });
                            }

                            let comp_pad = if compact {
                                Margin { left: 10, right: 10, top: 8, bottom: 10 }
                            } else {
                                Margin { left: 18, right: 18, top: 8, bottom: 12 }
                            };
                            egui::Frame::NONE
                                .fill(SHEET)
                                .inner_margin(comp_pad)
                                .show(ui, |ui| {
                                    let mut enter_pressed = false;
                                    let mut focus_resp = None;
                                    let shift_held = ui.input(|i| i.modifiers.shift);
                                    let total_w = ui.available_width();
                                    let text_w = (total_w - 136.0).max(90.0);
                                    egui::Frame::NONE
                                        .fill(FIELD_BG)
                                        .stroke(Stroke::new(1.0_f32, HAIRLINE))
                                        .corner_radius(CornerRadius::same(16))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 2.0;
                                                if icons::icon_button(
                                                    ui,
                                                    Vec2::splat(28.0),
                                                    "Emoji & Stiker",
                                                    icons::paint_smile,
                                                )
                                                .clicked()
                                                {
                                                    self.show_picker = !self.show_picker;
                                                }
                                                if icons::icon_button(
                                                    ui,
                                                    Vec2::splat(28.0),
                                                    "Lampirkan gambar",
                                                    icons::paint_image,
                                                )
                                                .clicked()
                                                {
                                                    self.trigger_pick_image();
                                                }
                                                if icons::icon_button(
                                                    ui,
                                                    Vec2::splat(28.0),
                                                    "Tempel gambar dari clipboard (Cmd+Shift+V)",
                                                    icons::paint_paste,
                                                )
                                                .clicked()
                                                {
                                                    self.try_paste_clipboard_image();
                                                }
                                                ui.add_space(4.0);
                                                let hint = if self.pending_image.is_some() {
                                                    "Tambah caption…"
                                                } else {
                                                    "Tulis pesan…"
                                                };
                                                egui::ScrollArea::vertical()
                                                    .id_salt("composer_scroll")
                                                    .max_height(110.0)
                                                    .show(ui, |ui| {
                                                        let resp = ui.add(
                                                            egui::TextEdit::multiline(
                                                                &mut self.composer_text,
                                                            )
                                                            .frame(false)
                                                            .font(egui::FontId::proportional(13.5))
                                                            .hint_text(hint)
                                                            .desired_rows(1)
                                                            .desired_width(text_w),
                                                        );
                                                        enter_pressed = !shift_held
                                                            && (resp.lost_focus() || resp.has_focus())
                                                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                                        focus_resp = Some(resp);
                                                    });

                                                let (sb_rect, sb_resp) = ui.allocate_exact_size(
                                                    Vec2::splat(30.0),
                                                    egui::Sense::click(),
                                                );
                                                let sb_bg = if sb_resp.hovered() {
                                                    Color32::from_rgb(0x16, 0x56, 0x48)
                                                } else {
                                                    ACCENT
                                                };
                                                ui.painter().circle_filled(sb_rect.center(), 15.0, sb_bg);
                                                icons::paint_send(
                                                    ui.painter(),
                                                    sb_rect.shrink(6.0),
                                                    SHEET,
                                                );
                                                if sb_resp.clicked() || enter_pressed {
                                                    self.send_current_message();
                                                    if let Some(r) = focus_resp {
                                                        r.request_focus();
                                                    }
                                                }
                                            });
                                        });
                                });
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new("Pilih percakapan di sebelah kiri")
                                        .size(14.0)
                                        .color(MUTED),
                                );
                            });
                        }
                    });
            });

        // New Chat Modal
        if self.show_new_chat {
            let mut open = self.show_new_chat;
            egui::Window::new("Chat baru")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(350.0)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("Nomor WhatsApp (cth: 08123456789 atau 62812…)")
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(FIELD_BG)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_chat_phone)
                                    .frame(false)
                                    .hint_text("08123456789")
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet_btn(ui, "Buka Chat", INK, SHEET, 32.0).clicked() {
                            if let Some(jid) = normalize_phone_to_jid(&self.new_chat_phone) {
                                let name = display_jid_fallback(&jid);
                                let _ = self.store.upsert_chat(&jid, &name);
                                self.reload_chats();
                                self.selected_jid = Some(jid);
                                self.reload_selected_messages();
                                self.new_chat_phone.clear();
                                self.show_new_chat = false;
                            }
                        }
                    });
                });
            if !open {
                self.show_new_chat = false;
            }
        }

        // Emoji & Sticker Picker Modal
        if self.show_picker {
            let mut open = self.show_picker;
            let active_jid_opt = self.selected_jid.clone();
            egui::Window::new("Emoji & Stiker")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(340.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let em_bg = if !self.picker_tab_stickers { ACCENT } else { FIELD_BG };
                        let em_fg = if !self.picker_tab_stickers { SHEET } else { INK_2 };
                        if quiet_btn(ui, "Emoji", em_fg, em_bg, 28.0).clicked() {
                            self.picker_tab_stickers = false;
                        }
                        let st_bg = if self.picker_tab_stickers { ACCENT } else { FIELD_BG };
                        let st_fg = if self.picker_tab_stickers { SHEET } else { INK_2 };
                        if quiet_btn(ui, "Stiker", st_fg, st_bg, 28.0).clicked() {
                            self.picker_tab_stickers = true;
                        }
                    });
                    ui.add_space(8.0);
                    if !self.picker_tab_stickers {
                        const EMOJIS: &[&str] = &[
                            "😀", "😂", "😍", "🥰", "😊", "😎", "😭", "🙏",
                            "👍", "👎", "🔥", "❤️", "🎉", "✅", "❌", "⚠️",
                            "📝", "📊", "💰", "👤", "🚀", "⚡", "💡", "🎯",
                        ];
                        egui::Grid::new("emoji_grid").spacing([6.0, 6.0]).show(ui, |ui| {
                            for (i, em) in EMOJIS.iter().enumerate() {
                                if ui
                                    .add_sized([34.0, 34.0], egui::Button::new(RichText::new(*em).size(18.0)))
                                    .clicked()
                                {
                                    self.composer_text.push_str(em);
                                }
                                if (i + 1) % 8 == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                    } else {
                        let stickers = self.store.list_saved_stickers(24);
                        if stickers.is_empty() {
                            ui.label(
                                RichText::new("Belum ada stiker tersimpan.\nStiker yang Anda terima di chat otomatis muncul di sini.")
                                    .size(12.0)
                                    .color(MUTED),
                            );
                        } else {
                            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                egui::Grid::new("sticker_grid").spacing([8.0, 8.0]).show(ui, |ui| {
                                    for (i, path) in stickers.iter().enumerate() {
                                        if let Some((tid, orig_sz)) = self.get_or_load_media(ctx, path) {
                                            let scale = (64.0 / orig_sz.x.max(orig_sz.y)).min(1.0);
                                            let sz = orig_sz * scale;
                                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(68.0), egui::Sense::click());
                                            let draw_r = Rect::from_center_size(r.center(), sz);
                                            ui.painter().image(
                                                tid,
                                                draw_r,
                                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                Color32::WHITE,
                                            );
                                            if resp.clicked() {
                                                if let Some(jid) = active_jid_opt.clone() {
                                                    self.controller.send_sticker(jid, path.clone());
                                                    self.show_picker = false;
                                                }
                                            }
                                        }
                                        if (i + 1) % 4 == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            });
                        }
                    }
                });
            if !open {
                self.show_picker = false;
            }
        }

        // Profile Modal (from clicking Chat Header or @mention)
        if let Some(pjid) = self.profile_modal_jid.clone() {
            let mut open = true;
            let chat_opt = self.chats.iter().find(|c| c.jid == pjid).cloned();
            let pname = chat_opt
                .as_ref()
                .map(|c| c.name.clone())
                .or_else(|| self.store.lookup_contact_name(&pjid))
                .unwrap_or_else(|| display_jid_fallback(&pjid));
            let pav = chat_opt
                .as_ref()
                .and_then(|c| self.get_or_load_avatar(ctx, &c.jid, &c.avatar_path));
            let is_pinned = chat_opt.as_ref().map(|c| c.pinned > 0).unwrap_or(false);
            let is_archived = chat_opt.as_ref().map(|c| c.archived).unwrap_or(false);
            let is_grp = pjid.ends_with("@g.us");

            egui::Window::new("Profil")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(320.0)
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        let (av_rect, _) = ui.allocate_exact_size(Vec2::splat(68.0), egui::Sense::hover());
                        if let Some(tid) = pav {
                            ui.painter().image(
                                tid,
                                av_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            let (av_bg, av_fg) = avatar_tint(&pjid);
                            ui.painter().circle_filled(av_rect.center(), 34.0, av_bg);
                            let initial = pname
                                .chars()
                                .next()
                                .unwrap_or('W')
                                .to_ascii_uppercase()
                                .to_string();
                            ui.painter().text(
                                av_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                initial,
                                egui::FontId::proportional(24.0),
                                av_fg,
                            );
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new(&pname).strong().size(16.0).color(INK));
                        ui.label(
                            RichText::new(display_jid_fallback(&pjid))
                                .size(12.5)
                                .color(MUTED),
                        );
                        ui.label(
                            RichText::new(if is_grp { "Grup WhatsApp" } else { &pjid })
                                .size(11.0)
                                .color(MUTED),
                        );
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if quiet_btn(ui, "Buka Chat", SHEET, ACCENT, 30.0).clicked() {
                                let _ = self.store.upsert_chat(&pjid, &pname);
                                self.reload_chats();
                                self.selected_jid = Some(pjid.clone());
                                self.reload_selected_messages();
                                self.scroll_to_bottom = true;
                                self.profile_modal_jid = None;
                            }
                            if chat_opt.is_some() {
                                let pin_lbl = if is_pinned { "Lepas Pin" } else { "Pin" };
                                if quiet_btn(ui, pin_lbl, INK, FIELD_BG, 30.0).clicked() {
                                    self.controller.set_pinned(pjid.clone(), !is_pinned);
                                }
                                let arch_lbl = if is_archived { "Unarsip" } else { "Arsip" };
                                if quiet_btn(ui, arch_lbl, INK, FIELD_BG, 30.0).clicked() {
                                    self.controller.set_archived(pjid.clone(), !is_archived);
                                }
                            }
                        });
                        ui.add_space(4.0);
                    });
                });
            if !open {
                self.profile_modal_jid = None;
            }
        }

        // Notification Sound Settings Modal
        if self.show_notify_settings {
            let mut open = self.show_notify_settings;
            egui::Window::new("Setelan Notifikasi & Nada")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(340.0)
                .show(ctx, |ui| {
                    let mut en = self.notifications_enabled;
                    if ui.checkbox(&mut en, "Aktifkan notifikasi & suara pesan masuk").changed() {
                        self.notifications_enabled = en;
                        let _ = self.store.set_meta("notify_enabled", if en { "1" } else { "0" });
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Pilih Nada Notifikasi").strong().size(12.5).color(INK));
                    ui.add_space(4.0);
                    const SOUNDS: &[(&str, &str)] = &[
                        ("Glass (Default)", "/System/Library/Sounds/Glass.aiff"),
                        ("Pop", "/System/Library/Sounds/Pop.aiff"),
                        ("Ping", "/System/Library/Sounds/Ping.aiff"),
                        ("Hero", "/System/Library/Sounds/Hero.aiff"),
                        ("Bottle", "/System/Library/Sounds/Bottle.aiff"),
                        ("Blow", "/System/Library/Sounds/Blow.aiff"),
                        ("Frog", "/System/Library/Sounds/Frog.aiff"),
                        ("Funk", "/System/Library/Sounds/Funk.aiff"),
                        ("Morse", "/System/Library/Sounds/Morse.aiff"),
                        ("Basso", "/System/Library/Sounds/Basso.aiff"),
                    ];
                    egui::Grid::new("sound_grid").spacing([6.0, 6.0]).show(ui, |ui| {
                        for (i, (label, path)) in SOUNDS.iter().enumerate() {
                            let active = self.notify_sound_path == *path;
                            let bg = if active { ACCENT } else { FIELD_BG };
                            let fg = if active { SHEET } else { INK };
                            if quiet_btn(ui, label, fg, bg, 28.0).clicked() {
                                self.notify_sound_path = (*path).to_string();
                                let _ = self.store.set_meta("notify_sound", path);
                                let _ = Command::new("/usr/bin/afplay").arg(path).spawn();
                            }
                            if (i + 1) % 2 == 0 {
                                ui.end_row();
                            }
                        }
                    });
                    ui.add_space(10.0);
                    let cur_name = std::path::Path::new(&self.notify_sound_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Glass.aiff");
                    ui.label(
                        RichText::new(format!("Aktif: {cur_name}"))
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if quiet_btn(ui, "Tes Suara", SHEET, ACCENT, 28.0).clicked() {
                            let _ = Command::new("/usr/bin/afplay")
                                .arg(&self.notify_sound_path)
                                .spawn();
                        }
                        if quiet_btn(ui, "Pilih File Audio…", INK, FIELD_BG, 28.0).clicked() {
                            let tx = self.sound_tx.clone();
                            std::thread::spawn(move || {
                                let out = Command::new("osascript")
                                    .arg("-e")
                                    .arg("POSIX path of (choose file of type {\"public.audio\"} with prompt \"Pilih nada notifikasi\")")
                                    .output();
                                if let Ok(o) = out {
                                    if o.status.success() {
                                        let p = String::from_utf8_lossy(&o.stdout).trim().to_string();
                                        if !p.is_empty() {
                                            let _ = tx.send(Some(p));
                                        }
                                    }
                                }
                            });
                        }
                    });
                });
            if !open {
                self.show_notify_settings = false;
            }
        }

        // Logout Confirmation Modal
        if self.confirm_logout {
            let mut open = self.confirm_logout;
            egui::Window::new("Konfirmasi Logout")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(320.0)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("Keluar dari akun WhatsApp dan reset sesi lokal?\nAnda harus scan QR ulang untuk masuk kembali.")
                            .size(13.0)
                            .color(INK),
                    );
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet_btn(ui, "Ya, Logout", SHEET, DANGER, 30.0).clicked() {
                            self.controller.reset_session();
                            self.confirm_logout = false;
                        }
                        if quiet_btn(ui, "Batal", INK, FIELD_BG, 30.0).clicked() {
                            self.confirm_logout = false;
                        }
                    });
                });
            if !open {
                self.confirm_logout = false;
            }
        }

        // Long-press Bubble Action Modal
        if let Some(bmsg) = self.bubble_action_msg.clone() {
            let mut open = true;
            egui::Window::new("Aksi Pesan")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(250.0)
                .show(ctx, |ui| {
                    let prev: String = bmsg.text.chars().take(50).collect();
                    ui.label(RichText::new(prev).size(12.0).color(MUTED));
                    ui.add_space(6.0);
                    if quiet_btn(ui, "Balas (Reply)", SHEET, ACCENT, 28.0).clicked() {
                        self.reply_to = Some(bmsg.clone());
                        self.bubble_action_msg = None;
                    }
                    if quiet_btn(ui, "Teruskan (Forward)", INK, FIELD_BG, 28.0).clicked() {
                        self.forward_msg = Some(bmsg.clone());
                        self.bubble_action_msg = None;
                    }
                    if quiet_btn(ui, "Salin Teks", INK, FIELD_BG, 28.0).clicked() {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(bmsg.text.clone());
                        }
                        self.bubble_action_msg = None;
                    }
                    if quiet_btn(ui, "Hapus untuk Saya", INK, FIELD_BG, 28.0).clicked() {
                        self.controller.delete_local_message(bmsg.chat_jid.clone(), bmsg.id.clone());
                        self.bubble_action_msg = None;
                    }
                    if bmsg.from_me {
                        if quiet_btn(ui, "Tarik Pesan (Unsend)", SHEET, DANGER, 28.0).clicked() {
                            self.controller.revoke_message(bmsg.chat_jid.clone(), bmsg.id.clone());
                            self.bubble_action_msg = None;
                        }
                    }
                });
            if !open {
                self.bubble_action_msg = None;
            }
        }

        // Forward Message Modal
        if let Some(fmsg) = self.forward_msg.clone() {
            let mut open = true;
            let chats_snap = self.chats.clone();
            egui::Window::new("Teruskan Pesan ke…")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(320.0)
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(FIELD_BG)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.forward_filter)
                                    .frame(false)
                                    .hint_text("Cari nama atau nomor…")
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    ui.add_space(6.0);
                    let q = self.forward_filter.trim().to_ascii_lowercase();
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for c in &chats_snap {
                            if !q.is_empty() && !c.name.to_ascii_lowercase().contains(&q) {
                                continue;
                            }
                            if ui.button(format!("{}  ({})", c.name, display_jid_fallback(&c.jid))).clicked() {
                                if !fmsg.media_path.is_empty() && !fmsg.media_path.ends_with(".webp") {
                                    let cap = if fmsg.text == "[Gambar]" { String::new() } else { fmsg.text.clone() };
                                    self.controller.send_image(c.jid.clone(), fmsg.media_path.clone(), cap);
                                } else {
                                    self.controller.send_text(c.jid.clone(), fmsg.text.clone());
                                }
                                self.selected_jid = Some(c.jid.clone());
                                self.reload_selected_messages();
                                self.forward_msg = None;
                                self.forward_filter.clear();
                                break;
                            }
                        }
                    });
                });
            if !open {
                self.forward_msg = None;
            }
        }

        // Media Preview Modal (Image / Video / Document + Reveal in Finder)
        if let Some(mpath) = self.media_modal_path.clone() {
            let mut open = true;
            let fname = std::path::Path::new(&mpath)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Media")
                .to_string();
            let lower = mpath.to_ascii_lowercase();
            let is_img = lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".png")
                || lower.ends_with(".webp");
            let modal_tex = if is_img {
                self.get_or_load_media(ctx, &mpath)
            } else {
                None
            };
            let max_w = (ctx.screen_rect().width() - 36.0).clamp(260.0, 680.0);
            let max_h = (ctx.screen_rect().height() - 160.0).clamp(200.0, 520.0);
            egui::Window::new(&fname)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .fixed_size(Vec2::new(max_w, 0.0))
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        if let Some((tid, orig_sz)) = modal_tex {
                            let view_w = max_w - 20.0;
                            let view_h = max_h;
                            let base_scale = (view_w / orig_sz.x).min(view_h / orig_sz.y).min(1.0);
                            let sz = orig_sz * base_scale * self.media_modal_zoom;
                            let box_h = sz.y.clamp(120.0, view_h);
                            egui::ScrollArea::both()
                                .id_salt("media_modal_scroll")
                                .max_width(view_w)
                                .max_height(box_h)
                                .show(ui, |ui| {
                                    ui.centered_and_justified(|ui| {
                                        let (r, img_resp) =
                                            ui.allocate_exact_size(sz, egui::Sense::click());
                                        ui.painter().image(
                                            tid,
                                            r,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                        if img_resp.double_clicked() {
                                            self.media_modal_zoom = if self.media_modal_zoom > 1.1 {
                                                1.0
                                            } else {
                                                2.0
                                            };
                                        }
                                        if img_resp.hovered() {
                                            let zd = ui.input(|i| i.zoom_delta());
                                            if (zd - 1.0).abs() > 0.001 {
                                                self.media_modal_zoom =
                                                    (self.media_modal_zoom * zd).clamp(0.5, 5.0);
                                            }
                                        }
                                    });
                                });
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if quiet_btn(ui, " − ", INK, FIELD_BG, 26.0).clicked() {
                                    self.media_modal_zoom =
                                        (self.media_modal_zoom / 1.25).clamp(0.5, 5.0);
                                }
                                ui.label(
                                    RichText::new(format!("{:.0}%", self.media_modal_zoom * 100.0))
                                        .size(12.0)
                                        .color(INK_2),
                                );
                                if quiet_btn(ui, " + ", INK, FIELD_BG, 26.0).clicked() {
                                    self.media_modal_zoom =
                                        (self.media_modal_zoom * 1.25).clamp(0.5, 5.0);
                                }
                                if (self.media_modal_zoom - 1.0).abs() > 0.01
                                    && quiet_btn(ui, "Reset", INK, FIELD_BG, 26.0).clicked()
                                {
                                    self.media_modal_zoom = 1.0;
                                }
                            });
                            ui.add_space(6.0);
                        } else {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&fname).strong().size(14.0).color(INK));
                            ui.label(RichText::new(&mpath).size(11.0).color(MUTED));
                            ui.add_space(12.0);
                        }
                        ui.horizontal(|ui| {
                            if quiet_btn(ui, "Buka File", SHEET, ACCENT, 30.0).clicked() {
                                let _ = Command::new("open").arg(&mpath).spawn();
                            }
                            if quiet_btn(ui, "Buka di Finder", INK, FIELD_BG, 30.0).clicked() {
                                let _ = Command::new("open").args(["-R", &mpath]).spawn();
                            }
                        });
                    });
                });
            if !open {
                self.media_modal_path = None;
                self.media_modal_zoom = 1.0;
            }
        }

        if !self.health_written && !self.chats.is_empty() {
            self.health_written = true;
            let active = self.chats.iter().filter(|c| !c.archived).count();
            let archived = self.chats.iter().filter(|c| c.archived).count();
            let pinned = self.chats.iter().filter(|c| c.pinned > 0).count();
            let report = format!(
                "{{\"frame_rendered\":true,\"chats\":{},\"active\":{},\"archived\":{},\"pinned\":{},\"selected_jid\":\"{}\",\"messages\":{}}}\n",
                self.chats.len(),
                active,
                archived,
                pinned,
                self.selected_jid.as_deref().unwrap_or(""),
                self.messages.len()
            );
            let _ = fs::write(self.store.data_dir().join("ui_health.json"), report);
        }
    }
}

fn trigger_mac_notification(title: &str, body: &str, sound_path: &str) {
    let t = title.replace('\\', "\\\\").replace('"', "\\\"");
    let b = body.replace('\\', "\\\\").replace('"', "\\\"");
    let b_short: String = b.chars().take(120).collect();
    let snd = sound_path.to_string();
    std::thread::spawn(move || {
        let _ = Command::new("/usr/bin/afplay")
            .arg(&snd)
            .spawn();
        let script = format!(
            "display notification \"{b_short}\" with title \"wa-lite-rs\" subtitle \"{t}\""
        );
        let _ = Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(script)
            .output();
    });
}

fn is_emoji_start(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x231A..=0x231B
            | 0x23E9..=0x23FA
            | 0x25AA..=0x25AB
            | 0x25B6
            | 0x25C0
            | 0x25FB..=0x25FE
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B07
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1FAFF
    )
}

fn emoji_hex_key(s: &str) -> String {
    s.chars()
        .map(|c| format!("{:x}", c as u32))
        .collect::<Vec<_>>()
        .join("_")
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--self-test") {
        match run_store_self_test() {
            Ok(msg) => {
                println!("{msg}");
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("SELF_TEST_FAIL: {err}");
                std::process::exit(1);
            }
        }
    }

fn load_app_icon() -> egui::IconData {
    let bytes = include_bytes!("../../../assets/logo_256.png");
    let img = image::load_from_memory(bytes)
        .expect("invalid app icon")
        .into_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("wa-lite-rs")
            .with_icon(load_app_icon())
            .with_inner_size([480.0, 760.0])
            .with_min_inner_size([360.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "wa-lite-rs",
        options,
        Box::new(|cc| Ok(Box::new(WaLiteApp::new(cc)))),
    )
}
