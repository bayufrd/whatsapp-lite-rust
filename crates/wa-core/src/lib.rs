pub mod store;

use chrono::Utc;
use std::fs;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
pub use store::{
    display_jid_fallback, normalize_phone_to_jid, run_store_self_test, ChatMessage, ChatStore,
    ChatSummary,
};
use wacore::download::MediaType;
use wacore::proto_helpers::MessageExt;
use wacore::types::events::Event;
use wacore::types::presence::ReceiptType;
use wacore_binary::Jid;
use waproto::protobuf::MessageField;
use waproto::whatsapp as wa;
use whatsapp_rust::bot::EventDelivery;
use whatsapp_rust::download::DownloadLimits;
use whatsapp_rust::http::UreqHttpClient;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust::{
    AppStateResyncMode, ProfilePictureLookup, ProfilePictureRequest, ProfilePictureTarget,
    ProfilePictureType, RevokeType, UploadOptions, WAPatchName,
};

#[derive(Debug, Clone)]
pub enum WaEvent {
    Connecting,
    QrCode(String),
    PairCode(String),
    Connected,
    LoggedOut,
    ChatsUpdated,
    NewMessage { chat_jid: String },
    IncomingNotify { chat_jid: String, sender: String, text: String },
    Error(String),
}

#[derive(Debug, Clone)]
pub enum WaCommand {
    SendText { chat_jid: String, text: String },
    SendReply {
        chat_jid: String,
        text: String,
        reply_id: String,
        reply_text: String,
    },
    SendImage { chat_jid: String, path: String, caption: String },
    SendSticker { chat_jid: String, path: String },
    RevokeMessage { chat_jid: String, message_id: String },
    DeleteLocalMessage { chat_jid: String, message_id: String },
    PinChat { chat_jid: String, pinned: bool },
    ArchiveChat { chat_jid: String, archived: bool },
    StartWithPhone(Option<String>),
    FetchAvatars(Vec<String>),
    ResetSession,
}

pub struct WaController {
    cmd_tx: Sender<WaCommand>,
    pub ev_rx: Receiver<WaEvent>,
}

impl WaController {
    pub fn start(data_dir: std::path::PathBuf) -> Self {
        let (ev_tx, ev_rx) = mpsc::channel();
        let (cmd_tx, cmd_rx) = mpsc::channel();

        std::thread::spawn(move || {
            let mut runtime = tokio::runtime::Builder::new_multi_thread();
            runtime.worker_threads(2);
            let rt = runtime
                .enable_all()
                .build()
                .expect("Tokio runtime failed");

            rt.block_on(async move {
                let mut client_holder: Option<Arc<whatsapp_rust::Client>> = None;

                let (c_tx, mut c_rx) = tokio::sync::mpsc::unbounded_channel::<Arc<whatsapp_rust::Client>>();
                let mut current_task = Some(spawn_bot_session(
                    data_dir.clone(),
                    None,
                    ev_tx.clone(),
                    c_tx.clone(),
                ));

                loop {
                    while let Ok(client) = c_rx.try_recv() {
                        client_holder = Some(client);
                    }
                    match cmd_rx.try_recv() {
                        Ok(WaCommand::SendText { chat_jid, text }) => {
                            if let Some(client) = client_holder.clone() {
                                let tx_ev = ev_tx.clone();
                                let dir = data_dir.clone();
                                tokio::spawn(async move {
                                    let Ok(jid) = chat_jid.parse::<Jid>() else {
                                        let _ = tx_ev.send(WaEvent::Error(format!(
                                            "JID tidak valid: {chat_jid}"
                                        )));
                                        return;
                                    };
                                    let temp_id = format!("pending-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0));
                                    if let Ok(store) = ChatStore::new(dir.clone()) {
                                        let msg = ChatMessage {
                                            id: temp_id.clone(),
                                            chat_jid: chat_jid.clone(),
                                            sender_name: "Saya".into(),
                                            text: text.clone(),
                                            timestamp: Utc::now().timestamp(),
                                            from_me: true,
                                            media_path: String::new(),
                                            status: 0,
                                        };
                                        let _ = store.insert_message(&msg, None, false);
                                    }
                                    let _ = tx_ev.send(WaEvent::NewMessage { chat_jid: chat_jid.clone() });

                                    match client.send_text(jid, text.clone()).await {
                                        Ok(res) => {
                                            if let Ok(store) = ChatStore::new(dir) {
                                                let _ = store.delete_message(&temp_id);
                                                let msg = ChatMessage {
                                                    id: res.message_id.to_string(),
                                                    chat_jid: chat_jid.clone(),
                                                    sender_name: "Saya".into(),
                                                    text,
                                                    timestamp: Utc::now().timestamp(),
                                                    from_me: true,
                                                    media_path: String::new(),
                                                    status: 1,
                                                };
                                                let _ = store.insert_message(&msg, None, false);
                                            }
                                            let _ = tx_ev.send(WaEvent::NewMessage { chat_jid });
                                        }
                                        Err(e) => {
                                            let err_msg = format!("Gagal kirim ke {chat_jid}: {e}");
                                            let _ = fs::write(dir.join("last_send_error.txt"), &err_msg);
                                            let _ = tx_ev.send(WaEvent::Error(err_msg));
                                        }
                                    }
                                });
                            } else {
                                let _ = ev_tx.send(WaEvent::Error(
                                    "Belum terhubung ke WhatsApp.".into(),
                                ));
                            }
                        }
                        Ok(WaCommand::SendReply {
                            chat_jid,
                            text,
                            reply_id,
                            reply_text,
                        }) => {
                            if let Some(client) = client_holder.clone() {
                                let tx_ev = ev_tx.clone();
                                let dir = data_dir.clone();
                                tokio::spawn(async move {
                                    let Ok(jid) = chat_jid.parse::<Jid>() else {
                                        return;
                                    };
                                    let temp_id = format!("pending-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0));
                                    let display_text = format!("> {reply_text}\n{text}");
                                    if let Ok(store) = ChatStore::new(dir.clone()) {
                                        let msg = ChatMessage {
                                            id: temp_id.clone(),
                                            chat_jid: chat_jid.clone(),
                                            sender_name: "Saya".into(),
                                            text: display_text.clone(),
                                            timestamp: Utc::now().timestamp(),
                                            from_me: true,
                                            media_path: String::new(),
                                            status: 0,
                                        };
                                        let _ = store.insert_message(&msg, None, false);
                                    }
                                    let _ = tx_ev.send(WaEvent::NewMessage { chat_jid: chat_jid.clone() });

                                    let mut quoted = wa::Message::default();
                                    quoted.conversation = Some(reply_text);
                                    let mut ctx_info = wa::ContextInfo::default();
                                    ctx_info.stanza_id = Some(reply_id);
                                    ctx_info.quoted_message = MessageField::some(quoted);

                                    let mut ext = wa::message::ExtendedTextMessage::default();
                                    ext.text = Some(text);
                                    ext.context_info = MessageField::some(ctx_info);

                                    let mut msg_proto = wa::Message::default();
                                    msg_proto.extended_text_message = MessageField::some(ext);

                                    match client.send_message(jid, msg_proto).await {
                                        Ok(res) => {
                                            if let Ok(store) = ChatStore::new(dir) {
                                                let _ = store.delete_message(&temp_id);
                                                let msg = ChatMessage {
                                                    id: res.message_id.to_string(),
                                                    chat_jid: chat_jid.clone(),
                                                    sender_name: "Saya".into(),
                                                    text: display_text,
                                                    timestamp: Utc::now().timestamp(),
                                                    from_me: true,
                                                    media_path: String::new(),
                                                    status: 1,
                                                };
                                                let _ = store.insert_message(&msg, None, false);
                                            }
                                            let _ = tx_ev.send(WaEvent::NewMessage { chat_jid });
                                        }
                                        Err(e) => {
                                            let _ = tx_ev.send(WaEvent::Error(format!("Gagal balas: {e}")));
                                        }
                                    }
                                });
                            }
                        }
                        Ok(WaCommand::RevokeMessage { chat_jid, message_id }) => {
                            if let Ok(store) = ChatStore::new(data_dir.clone()) {
                                let _ = store.mark_message_revoked(&message_id);
                                let _ = ev_tx.send(WaEvent::NewMessage { chat_jid: chat_jid.clone() });
                            }
                            if let Some(client) = client_holder.clone() {
                                let tx_ev = ev_tx.clone();
                                tokio::spawn(async move {
                                    if let Ok(jid) = chat_jid.parse::<Jid>() {
                                        if let Err(e) = client
                                            .revoke_message_raw(jid, message_id, RevokeType::Sender)
                                            .await
                                        {
                                            let _ = tx_ev.send(WaEvent::Error(format!(
                                                "Gagal tarik pesan: {e}"
                                            )));
                                        }
                                    }
                                });
                            }
                        }
                        Ok(WaCommand::DeleteLocalMessage { chat_jid, message_id }) => {
                            if let Ok(store) = ChatStore::new(data_dir.clone()) {
                                let _ = store.delete_message(&message_id);
                                let _ = ev_tx.send(WaEvent::NewMessage { chat_jid });
                            }
                        }
                        Ok(WaCommand::SendImage {
                            chat_jid,
                            path,
                            caption,
                        }) => {
                            if let Some(client) = client_holder.clone() {
                                let tx_ev = ev_tx.clone();
                                let dir = data_dir.clone();
                                tokio::spawn(async move {
                                    let Ok(jid) = chat_jid.parse::<Jid>() else {
                                        let _ = tx_ev.send(WaEvent::Error(format!(
                                            "JID tidak valid: {chat_jid}"
                                        )));
                                        return;
                                    };
                                    let Ok(bytes) = fs::read(&path) else {
                                        let _ = tx_ev.send(WaEvent::Error(
                                            "Gagal membaca file gambar.".into(),
                                        ));
                                        return;
                                    };
                                    let ext = std::path::Path::new(&path)
                                        .extension()
                                        .and_then(|e| e.to_str())
                                        .unwrap_or("png")
                                        .to_ascii_lowercase();
                                    let mime = if ext == "jpg" || ext == "jpeg" {
                                        "image/jpeg"
                                    } else if ext == "webp" {
                                        "image/webp"
                                    } else {
                                        "image/png"
                                    };
                                    let up = match client
                                        .upload(bytes, MediaType::Image, UploadOptions::default())
                                        .await
                                    {
                                        Ok(u) => u,
                                        Err(e) => {
                                            let _ = tx_ev.send(WaEvent::Error(format!(
                                                "Gagal upload gambar: {e}"
                                            )));
                                            return;
                                        }
                                    };
                                    let cap_opt = if caption.trim().is_empty() {
                                        None
                                    } else {
                                        Some(caption.clone())
                                    };
                                    let mut img_msg = wa::message::ImageMessage::default();
                                    img_msg.url = Some(up.url);
                                    img_msg.direct_path = Some(up.direct_path);
                                    img_msg.mimetype = Some(mime.to_string());
                                    img_msg.caption = cap_opt.clone();
                                    img_msg.file_sha256 = Some(up.file_sha256.to_vec());
                                    img_msg.file_enc_sha256 = Some(up.file_enc_sha256.to_vec());
                                    img_msg.media_key = Some(up.media_key.to_vec());
                                    img_msg.file_length = Some(up.file_length);
                                    img_msg.media_key_timestamp = Some(up.media_key_timestamp);

                                    let mut msg_proto = wa::Message::default();
                                    msg_proto.image_message = MessageField::some(img_msg);

                                    match client.send_message(jid, msg_proto).await {
                                        Ok(res) => {
                                            if let Ok(store) = ChatStore::new(dir) {
                                                let msg = ChatMessage {
                                                    id: res.message_id.to_string(),
                                                    chat_jid: chat_jid.clone(),
                                                    sender_name: "Saya".into(),
                                                    text: cap_opt
                                                        .unwrap_or_else(|| "[Gambar]".to_string()),
                                                    timestamp: Utc::now().timestamp(),
                                                    from_me: true,
                                                    media_path: path,
                                                    status: 1,
                                                };
                                                let _ = store.insert_message(&msg, None, false);
                                            }
                                            let _ = tx_ev.send(WaEvent::NewMessage { chat_jid });
                                        }
                                        Err(e) => {
                                            let _ = tx_ev.send(WaEvent::Error(format!(
                                                "Gagal kirim gambar: {e}"
                                            )));
                                        }
                                    }
                                });
                            } else {
                                let _ = ev_tx.send(WaEvent::Error(
                                    "Belum terhubung ke WhatsApp.".into(),
                                ));
                            }
                        }
                        Ok(WaCommand::SendSticker { chat_jid, path }) => {
                            if let Some(client) = client_holder.clone() {
                                let tx_ev = ev_tx.clone();
                                let dir = data_dir.clone();
                                tokio::spawn(async move {
                                    let Ok(jid) = chat_jid.parse::<Jid>() else {
                                        return;
                                    };
                                    let Ok(bytes) = fs::read(&path) else {
                                        let _ = tx_ev.send(WaEvent::Error(
                                            "Gagal membaca file stiker.".into(),
                                        ));
                                        return;
                                    };
                                    let up = match client
                                        .upload(bytes, MediaType::Sticker, UploadOptions::default())
                                        .await
                                    {
                                        Ok(u) => u,
                                        Err(e) => {
                                            let _ = tx_ev.send(WaEvent::Error(format!(
                                                "Gagal upload stiker: {e}"
                                            )));
                                            return;
                                        }
                                    };
                                    let mut stk_msg = wa::message::StickerMessage::default();
                                    stk_msg.url = Some(up.url);
                                    stk_msg.direct_path = Some(up.direct_path);
                                    stk_msg.mimetype = Some("image/webp".to_string());
                                    stk_msg.file_sha256 = Some(up.file_sha256.to_vec());
                                    stk_msg.file_enc_sha256 = Some(up.file_enc_sha256.to_vec());
                                    stk_msg.media_key = Some(up.media_key.to_vec());
                                    stk_msg.file_length = Some(up.file_length);
                                    stk_msg.media_key_timestamp = Some(up.media_key_timestamp);

                                    let mut msg_proto = wa::Message::default();
                                    msg_proto.sticker_message = MessageField::some(stk_msg);

                                    match client.send_message(jid, msg_proto).await {
                                        Ok(res) => {
                                            if let Ok(store) = ChatStore::new(dir) {
                                                let msg = ChatMessage {
                                                    id: res.message_id.to_string(),
                                                    chat_jid: chat_jid.clone(),
                                                    sender_name: "Saya".into(),
                                                    text: "[Stiker]".to_string(),
                                                    timestamp: Utc::now().timestamp(),
                                                    from_me: true,
                                                    media_path: path,
                                                    status: 1,
                                                };
                                                let _ = store.insert_message(&msg, None, false);
                                            }
                                            let _ = tx_ev.send(WaEvent::NewMessage { chat_jid });
                                        }
                                        Err(e) => {
                                            let _ = tx_ev.send(WaEvent::Error(format!(
                                                "Gagal kirim stiker: {e}"
                                            )));
                                        }
                                    }
                                });
                            } else {
                                let _ = ev_tx.send(WaEvent::Error(
                                    "Belum terhubung ke WhatsApp.".into(),
                                ));
                            }
                        }
                        Ok(WaCommand::FetchAvatars(jids)) => {
                            if let Some(client) = client_holder.clone() {
                                let tx_ev = ev_tx.clone();
                                let dir = data_dir.clone();
                                tokio::spawn(async move {
                                    let Ok(store) = ChatStore::new(dir) else {
                                        return;
                                    };
                                    let mut any = false;
                                    for jid_str in jids.into_iter().take(25) {
                                        let Ok(jid) = jid_str.parse::<Jid>() else {
                                            continue;
                                        };
                                        let target = if jid_str.ends_with("@g.us") {
                                            ProfilePictureTarget::Group(&jid)
                                        } else {
                                            ProfilePictureTarget::Contact(&jid)
                                        };
                                        let req = ProfilePictureRequest::new(
                                            target,
                                            ProfilePictureType::Preview,
                                        );
                                        if let Ok(ProfilePictureLookup::Found(pic)) =
                                            client.pictures().lookup(req).await
                                        {
                                            let safe: String = jid_str
                                                .chars()
                                                .map(|c| {
                                                    if c.is_ascii_alphanumeric() { c } else { '_' }
                                                })
                                                .collect();
                                            let dest = store.avatars_dir().join(format!("{safe}.jpg"));
                                            let url = pic.url.clone();
                                            let dest_str = dest.to_string_lossy().to_string();
                                            let ok = tokio::task::spawn_blocking(move || {
                                                Command::new("/usr/bin/curl")
                                                    .args(["-sSL", "--max-time", "12", "-o", &dest_str, &url])
                                                    .status()
                                                    .map(|s| s.success())
                                                    .unwrap_or(false)
                                            })
                                            .await
                                            .unwrap_or(false);
                                            if ok && dest.exists() {
                                                let _ = store.set_avatar_path(
                                                    &jid_str,
                                                    dest.to_string_lossy().as_ref(),
                                                );
                                                any = true;
                                            }
                                        }
                                    }
                                    if any {
                                        let _ = tx_ev.send(WaEvent::ChatsUpdated);
                                    }
                                });
                            }
                        }
                        Ok(WaCommand::PinChat { chat_jid, pinned }) => {
                            if let Ok(cache) = ChatStore::new(data_dir.clone()) {
                                let ts = if pinned { Utc::now().timestamp().max(1) } else { 0 };
                                let _ = cache.set_pinned(&chat_jid, ts);
                                let _ = ev_tx.send(WaEvent::ChatsUpdated);
                            }
                            if let Some(client) = client_holder.clone() {
                                tokio::spawn(async move {
                                    if let Ok(jid) = chat_jid.parse::<Jid>() {
                                        if pinned {
                                            let _ = client.chat_actions().pin_chat(&jid).await;
                                        } else {
                                            let _ = client.chat_actions().unpin_chat(&jid).await;
                                        }
                                    }
                                });
                            }
                        }
                        Ok(WaCommand::ArchiveChat { chat_jid, archived }) => {
                            if let Ok(cache) = ChatStore::new(data_dir.clone()) {
                                let _ = cache.set_archived(&chat_jid, archived);
                                let _ = ev_tx.send(WaEvent::ChatsUpdated);
                            }
                            if let Some(client) = client_holder.clone() {
                                tokio::spawn(async move {
                                    if let Ok(jid) = chat_jid.parse::<Jid>() {
                                        if archived {
                                            let _ = client.chat_actions().archive_chat(&jid, None).await;
                                        } else {
                                            let _ = client.chat_actions().unarchive_chat(&jid, None).await;
                                        }
                                    }
                                });
                            }
                        }
                        Ok(WaCommand::StartWithPhone(phone)) => {
                            if let Some(handle) = current_task.take() {
                                handle.abort();
                            }
                            client_holder = None;
                            current_task = Some(spawn_bot_session(
                                data_dir.clone(),
                                phone,
                                ev_tx.clone(),
                                c_tx.clone(),
                            ));
                        }
                        Ok(WaCommand::ResetSession) => {
                            if let Some(handle) = current_task.take() {
                                handle.abort();
                            }
                            client_holder = None;
                            let _ = fs::remove_file(data_dir.join("wa_session.db"));
                            let _ = fs::remove_file(data_dir.join("wa_session.db-wal"));
                            let _ = fs::remove_file(data_dir.join("wa_session.db-shm"));
                            let _ = ev_tx.send(WaEvent::LoggedOut);
                            current_task = Some(spawn_bot_session(
                                data_dir.clone(),
                                None,
                                ev_tx.clone(),
                                c_tx.clone(),
                            ));
                        }
                        Err(mpsc::TryRecvError::Empty) => {
                            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
                        }
                        Err(mpsc::TryRecvError::Disconnected) => break,
                    }
                }
            });
        });

        Self { cmd_tx, ev_rx }
    }

    pub fn send_text(&self, chat_jid: String, text: String) {
        let _ = self.cmd_tx.send(WaCommand::SendText { chat_jid, text });
    }

    pub fn send_reply(&self, chat_jid: String, text: String, reply_id: String, reply_text: String) {
        let _ = self.cmd_tx.send(WaCommand::SendReply {
            chat_jid,
            text,
            reply_id,
            reply_text,
        });
    }

    pub fn revoke_message(&self, chat_jid: String, message_id: String) {
        let _ = self.cmd_tx.send(WaCommand::RevokeMessage {
            chat_jid,
            message_id,
        });
    }

    pub fn delete_local_message(&self, chat_jid: String, message_id: String) {
        let _ = self.cmd_tx.send(WaCommand::DeleteLocalMessage {
            chat_jid,
            message_id,
        });
    }

    pub fn send_image(&self, chat_jid: String, path: String, caption: String) {
        let _ = self.cmd_tx.send(WaCommand::SendImage {
            chat_jid,
            path,
            caption,
        });
    }

    pub fn send_sticker(&self, chat_jid: String, path: String) {
        let _ = self.cmd_tx.send(WaCommand::SendSticker { chat_jid, path });
    }

    pub fn fetch_avatars(&self, jids: Vec<String>) {
        if !jids.is_empty() {
            let _ = self.cmd_tx.send(WaCommand::FetchAvatars(jids));
        }
    }

    pub fn set_pinned(&self, chat_jid: String, pinned: bool) {
        let _ = self.cmd_tx.send(WaCommand::PinChat { chat_jid, pinned });
    }

    pub fn set_archived(&self, chat_jid: String, archived: bool) {
        let _ = self.cmd_tx.send(WaCommand::ArchiveChat { chat_jid, archived });
    }

    pub fn start_pair_code(&self, phone: String) {
        let _ = self.cmd_tx.send(WaCommand::StartWithPhone(Some(phone)));
    }

    pub fn reset_session(&self) {
        let _ = self.cmd_tx.send(WaCommand::ResetSession);
    }
}

fn spawn_bot_session(
    data_dir: std::path::PathBuf,
    phone_number: Option<String>,
    ev_tx: Sender<WaEvent>,
    client_tx: tokio::sync::mpsc::UnboundedSender<Arc<whatsapp_rust::Client>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let _ = ev_tx.send(WaEvent::Connecting);
        let session_path = data_dir.join("wa_session.db");
        let store = match SqliteStore::open(session_path.to_string_lossy().as_ref()).await {
            Ok(s) => s,
            Err(e) => {
                let _ = ev_tx.send(WaEvent::Error(format!("SQLite session error: {e}")));
                return;
            }
        };

        let ev_qr = ev_tx.clone();
        let ev_pc = ev_tx.clone();
        let ev_conn = ev_tx.clone();
        let ev_out = ev_tx.clone();
        let ev_all = ev_tx.clone();
        let dir_all = data_dir.clone();
        let c_tx = client_tx.clone();

        let http_agent: ureq::Agent = ureq::Agent::config_builder()
            .ip_family(ureq::config::IpFamily::Ipv4Only)
            .tls_config(UreqHttpClient::tls_config_builder().build())
            .build()
            .into();
        let mut builder = Bot::builder()
            .with_backend(store)
            .with_http_client(UreqHttpClient::with_agent(http_agent))
            .with_event_delivery(EventDelivery::Ordered { capacity: 16384 })
            .on_qr_code(move |code, _timeout| {
                let tx = ev_qr.clone();
                async move {
                    let _ = tx.send(WaEvent::QrCode(code));
                }
            })
            .on_pair_code(move |code, _timeout| {
                let tx = ev_pc.clone();
                async move {
                    let _ = tx.send(WaEvent::PairCode(code));
                }
            })
            .on_connected(move |client| {
                let tx = ev_conn.clone();
                let ctx = c_tx.clone();
                let dir_conn = data_dir.clone();
                let sess_conn = session_path.clone();
                async move {
                    let _ = ctx.send(client.clone());
                    let _ = tx.send(WaEvent::Connected);

                    tokio::spawn(async move {
                        let log_path = dir_conn.join("sync.log");
                        let mut log_buf = String::from("on_connected fired\n");
                        let _ = fs::write(&log_path, &log_buf);

                        match tokio::time::timeout(
                            std::time::Duration::from_secs(15),
                            client.groups().list_participating(),
                        )
                        .await
                        {
                            Ok(Ok(groups)) => {
                                let pairs: Vec<(String, String)> = groups
                                    .into_iter()
                                    .filter_map(|g| {
                                        let subj = g.subject?.trim().to_string();
                                        if subj.is_empty() {
                                            None
                                        } else {
                                            Some((g.id.to_string(), subj))
                                        }
                                    })
                                    .collect();
                                log_buf.push_str(&format!("groups Ok: {}\n", pairs.len()));
                                if !pairs.is_empty() {
                                    if let Ok(cache) = ChatStore::new(dir_conn.clone()) {
                                        let _ = cache.upsert_contacts_batch(&pairs);
                                    }
                                }
                            }
                            Ok(Err(e)) => {
                                log_buf.push_str(&format!("groups Err: {e}\n"));
                            }
                            Err(_) => {
                                log_buf.push_str("groups Timeout\n");
                            }
                        }
                        let _ = fs::write(&log_path, &log_buf);

                        let should_resync_appstate = match ChatStore::new(dir_conn.clone()) {
                            Ok(cache) => {
                                let _ = cache.resolve_lid_names_from_session(&sess_conn);
                                cache.contact_count() == 0 || cache.get_meta("archive_v4").is_none()
                            }
                            Err(e) => {
                                log_buf.push_str(&format!("ChatStore::new Err: {e}\n"));
                                true
                            }
                        };
                        log_buf.push_str(&format!("should_resync={should_resync_appstate}\n"));
                        let _ = fs::write(&log_path, &log_buf);
                        let _ = tx.send(WaEvent::ChatsUpdated);

                        if should_resync_appstate {
                            log_buf.push_str("starting appstate resync\n");
                            let _ = fs::write(&log_path, &log_buf);
                            let mut all_ok = true;
                            let mut retry_cols: Vec<WAPatchName> = Vec::new();
                            for col in [
                                WAPatchName::CriticalUnblockLow,
                                WAPatchName::Regular,
                                WAPatchName::RegularLow,
                            ] {
                                let res = tokio::time::timeout(
                                    std::time::Duration::from_secs(20),
                                    client.resync_app_state([col], AppStateResyncMode::Snapshot),
                                )
                                .await;
                                match res {
                                    Ok(Ok(rep)) => {
                                        if !rep.retryable.is_empty() {
                                            retry_cols.extend(rep.retryable.iter().copied());
                                            all_ok = false;
                                        }
                                        log_buf.push_str(&format!("{col:?} Ok: {rep:?}\n"));
                                    }
                                    Ok(Err(e)) => {
                                        all_ok = false;
                                        log_buf.push_str(&format!("{col:?} Err: {e}\n"));
                                    }
                                    Err(_) => {
                                        all_ok = false;
                                        log_buf.push_str(&format!("{col:?} Timeout\n"));
                                    }
                                }
                                let _ = fs::write(&log_path, &log_buf);
                                if let Ok(cache) = ChatStore::new(dir_conn.clone()) {
                                    let _ = cache.resolve_lid_names_from_session(&sess_conn);
                                }
                                let _ = tx.send(WaEvent::ChatsUpdated);
                            }

                            if !retry_cols.is_empty() {
                                tokio::time::sleep(std::time::Duration::from_secs(8)).await;
                                if let Ok(Ok(rep)) = tokio::time::timeout(
                                    std::time::Duration::from_secs(20),
                                    client.resync_app_state(retry_cols, AppStateResyncMode::Snapshot),
                                )
                                .await
                                {
                                    log_buf.push_str(&format!("retry Ok: {rep:?}\n"));
                                    let _ = fs::write(&log_path, &log_buf);
                                    if rep.retryable.is_empty() && rep.fatal.is_empty() {
                                        all_ok = true;
                                    }
                                }
                            }

                            if let Ok(cache) = ChatStore::new(dir_conn.clone()) {
                                let unresolved = cache.list_unresolved_user_jids(60);
                                let jids: Vec<Jid> = unresolved
                                    .iter()
                                    .filter_map(|s| s.parse::<Jid>().ok())
                                    .collect();
                                if !jids.is_empty() {
                                    if let Ok(info_map) = client.contacts().get_user_info(&jids).await {
                                        let pairs: Vec<(String, String)> = info_map
                                            .into_iter()
                                            .filter_map(|(j, info)| {
                                                let vn = info.verified_name?.name?.trim().to_string();
                                                if vn.is_empty() {
                                                    None
                                                } else {
                                                    Some((j.to_string(), vn))
                                                }
                                            })
                                            .collect();
                                        if !pairs.is_empty() {
                                            let _ = cache.upsert_contacts_batch(&pairs);
                                        }
                                    }
                                }
                                let _ = cache.resolve_lid_names_from_session(&sess_conn);
                                if all_ok {
                                    let _ = cache.set_meta("archive_v4", "1");
                                }
                            }
                            let _ = tx.send(WaEvent::ChatsUpdated);
                        }
                    });
                }
            })
            .on_logged_out(move |_| {
                let tx = ev_out.clone();
                async move {
                    let _ = tx.send(WaEvent::LoggedOut);
                }
            })
            .on_event(move |event, client| {
                let tx = ev_all.clone();
                let dir = dir_all.clone();
                async move {
                    match &*event {
                        Event::Messages(batch) => {
                            if let Ok(cache) = ChatStore::new(dir.clone()) {
                                for m in batch.messages.iter() {
                                    let raw_chat_jid = m.info.source.chat.to_string();
                                    if raw_chat_jid == "status@broadcast" {
                                        continue;
                                    }
                                    let base_msg = m.message.get_base_message();
                                    let text = extract_message_text(base_msg);
                                    if text.is_empty() {
                                        continue;
                                    }
                                    let chat_jid = cache.canonical_chat_jid(&raw_chat_jid);
                                    let sender_name = if m.info.source.is_from_me {
                                        "Saya".to_string()
                                    } else if !m.info.push_name.is_empty() {
                                        m.info.push_name.to_string()
                                    } else {
                                        cache
                                            .lookup_contact_name(&m.info.source.sender.to_string())
                                            .unwrap_or_else(|| {
                                                display_jid_fallback(&m.info.source.sender.to_string())
                                            })
                                    };
                                    let chat_name = if m.info.source.is_from_me {
                                        None
                                    } else if !m.info.push_name.is_empty() && !chat_jid.ends_with("@g.us") {
                                        Some(m.info.push_name.as_str())
                                    } else {
                                        None
                                    };
                                    let msg_id = m.info.id.to_string();
                                    let msg = ChatMessage {
                                        id: msg_id.clone(),
                                        chat_jid: chat_jid.clone(),
                                        sender_name,
                                        text,
                                        timestamp: m.info.timestamp.as_secs(),
                                        from_me: m.info.source.is_from_me,
                                        media_path: String::new(),
                                        status: 1,
                                    };
                                    let _ = cache.insert_message(&msg, chat_name, true);
                                    let _ = tx.send(WaEvent::NewMessage {
                                        chat_jid: chat_jid.clone(),
                                    });
                                    if !msg.from_me {
                                        let _ = tx.send(WaEvent::IncomingNotify {
                                            chat_jid: chat_jid.clone(),
                                            sender: msg.sender_name.clone(),
                                            text: msg.text.clone(),
                                        });
                                    }

                                    // Async download incoming image, sticker, document, video, or audio (unwrapping ephemeral/device-sent)
                                    if let Some(img) = base_msg.image_message.as_option().cloned() {
                                        let c = client.clone();
                                        let d = dir.clone();
                                        let t = tx.clone();
                                        let cj = chat_jid.clone();
                                        let mid = msg_id.clone();
                                        tokio::spawn(async move {
                                            if let Ok(bytes) = c.download(&img, DownloadLimits::default()).await {
                                                if let Ok(st) = ChatStore::new(d) {
                                                    let p = st.media_dir().join(format!("{mid}.jpg"));
                                                    if fs::write(&p, &bytes).is_ok() {
                                                        let _ = st.set_message_media(&mid, p.to_string_lossy().as_ref());
                                                        let _ = t.send(WaEvent::NewMessage { chat_jid: cj });
                                                    }
                                                }
                                            }
                                        });
                                    } else if let Some(stk) = base_msg.sticker_message.as_option().cloned() {
                                        let c = client.clone();
                                        let d = dir.clone();
                                        let t = tx.clone();
                                        let cj = chat_jid.clone();
                                        let mid = msg_id.clone();
                                        tokio::spawn(async move {
                                            if let Ok(bytes) = c.download(&stk, DownloadLimits::default()).await {
                                                if let Ok(st) = ChatStore::new(d) {
                                                    let p = st.media_dir().join(format!("{mid}.webp"));
                                                    if fs::write(&p, &bytes).is_ok() {
                                                        let _ = st.set_message_media(&mid, p.to_string_lossy().as_ref());
                                                        let _ = t.send(WaEvent::NewMessage { chat_jid: cj });
                                                    }
                                                }
                                            }
                                        });
                                    } else if let Some(doc) = base_msg.document_message.as_option().cloned() {
                                        let c = client.clone();
                                        let d = dir.clone();
                                        let t = tx.clone();
                                        let cj = chat_jid.clone();
                                        let mid = msg_id.clone();
                                        let fname = doc
                                            .file_name
                                            .clone()
                                            .unwrap_or_else(|| format!("{mid}.bin"))
                                            .replace('/', "_");
                                        tokio::spawn(async move {
                                            if let Ok(bytes) = c.download(&doc, DownloadLimits::default()).await {
                                                if let Ok(st) = ChatStore::new(d) {
                                                    let p = st.media_dir().join(format!("{mid}_{fname}"));
                                                    if fs::write(&p, &bytes).is_ok() {
                                                        let _ = st.set_message_media(&mid, p.to_string_lossy().as_ref());
                                                        let _ = t.send(WaEvent::NewMessage { chat_jid: cj });
                                                    }
                                                }
                                            }
                                        });
                                    } else if let Some(vid) = base_msg.video_message.as_option().cloned() {
                                        let c = client.clone();
                                        let d = dir.clone();
                                        let t = tx.clone();
                                        let cj = chat_jid.clone();
                                        let mid = msg_id.clone();
                                        tokio::spawn(async move {
                                            if let Ok(bytes) = c.download(&vid, DownloadLimits::default()).await {
                                                if let Ok(st) = ChatStore::new(d) {
                                                    let p = st.media_dir().join(format!("{mid}.mp4"));
                                                    if fs::write(&p, &bytes).is_ok() {
                                                        let _ = st.set_message_media(&mid, p.to_string_lossy().as_ref());
                                                        let _ = t.send(WaEvent::NewMessage { chat_jid: cj });
                                                    }
                                                }
                                            }
                                        });
                                    } else if let Some(aud) = base_msg.audio_message.as_option().cloned() {
                                        let c = client.clone();
                                        let d = dir.clone();
                                        let t = tx.clone();
                                        let cj = chat_jid.clone();
                                        let mid = msg_id.clone();
                                        tokio::spawn(async move {
                                            if let Ok(bytes) = c.download(&aud, DownloadLimits::default()).await {
                                                if let Ok(st) = ChatStore::new(d) {
                                                    let p = st.media_dir().join(format!("{mid}.ogg"));
                                                    if fs::write(&p, &bytes).is_ok() {
                                                        let _ = st.set_message_media(&mid, p.to_string_lossy().as_ref());
                                                        let _ = t.send(WaEvent::NewMessage { chat_jid: cj });
                                                    }
                                                }
                                            }
                                        });
                                    }
                                }
                            }
                        }
                        Event::Connected(_) => {
                            let _ = tx.send(WaEvent::Connected);
                        }
                        Event::Disconnected(_) => {
                            let _ = tx.send(WaEvent::Connecting);
                        }
                        Event::Receipt(r) => {
                            let st = match r.r#type {
                                ReceiptType::Read
                                | ReceiptType::ReadSelf
                                | ReceiptType::Played
                                | ReceiptType::PlayedSelf => 3,
                                ReceiptType::Delivered => 2,
                                _ => 1,
                            };
                            if let Ok(cache) = ChatStore::new(dir) {
                                let ids: Vec<String> = r.message_ids.iter().map(|id| id.to_string()).collect();
                                let _ = cache.update_message_status(&ids, st);
                                let chat_jid = cache.canonical_chat_jid(&r.source.chat.to_string());
                                let _ = tx.send(WaEvent::NewMessage { chat_jid });
                            }
                        }
                        Event::ContactUpdate(cu) => {
                            if let Ok(cache) = ChatStore::new(dir) {
                                let name = cu
                                    .action
                                    .full_name
                                    .as_deref()
                                    .or(cu.action.first_name.as_deref())
                                    .unwrap_or("")
                                    .trim();
                                if !name.is_empty() {
                                    let mut pairs = vec![(cu.jid.to_string(), name.to_string())];
                                    if let Some(lid) = cu.action.lid_jid.as_deref() {
                                        pairs.push((lid.to_string(), name.to_string()));
                                    }
                                    if let Some(pn) = cu.action.pn_jid.as_deref() {
                                        pairs.push((pn.to_string(), name.to_string()));
                                    }
                                    let _ = cache.upsert_contacts_batch(&pairs);
                                    let _ = tx.send(WaEvent::ChatsUpdated);
                                }
                            }
                        }
                        Event::PinUpdate(pu) => {
                            if let Ok(cache) = ChatStore::new(dir) {
                                let pin_val = if pu.action.pinned.unwrap_or(false) {
                                    pu.timestamp.as_secs().max(1)
                                } else {
                                    0
                                };
                                let _ = cache.set_pinned(&pu.jid.to_string(), pin_val);
                                let _ = tx.send(WaEvent::ChatsUpdated);
                            }
                        }
                        Event::ArchiveUpdate(au) => {
                            let is_arch = au.action.archived.unwrap_or(false);
                            let jid_str = au.jid.to_string();
                            if let Ok(mut f) = std::fs::OpenOptions::new()
                                .create(true)
                                .append(true)
                                .open(dir.join("archive_qa.log"))
                            {
                                use std::io::Write;
                                let _ = writeln!(f, "ArchiveUpdate jid={jid_str} archived={is_arch}");
                            }
                            if let Ok(cache) = ChatStore::new(dir) {
                                let canon = cache.canonical_chat_jid(&jid_str);
                                let _ = cache.ensure_archived_chat(&canon, is_arch);
                                let _ = tx.send(WaEvent::ChatsUpdated);
                            }
                        }
                        Event::HistorySync(sync) => {
                            let sync_clone = (**sync).clone();
                            let dir_bg = dir.clone();
                            let tx_bg = tx.clone();
                            let dir_media = dir.clone();
                            let tx_media = tx.clone();
                            let client_media = client.clone();
                            let jobs = tokio::task::spawn_blocking(move || -> Vec<(String, String, wa::Message)> {
                                let mut media_jobs: Vec<(String, String, wa::Message)> = Vec::new();
                                if let Some(hs) = sync_clone.get() {
                                    if let Ok(cache) = ChatStore::new(dir_bg) {
                                        // 1. Save pushnames to contacts table
                                        let push_pairs: Vec<(String, String)> = hs
                                            .pushnames
                                            .iter()
                                            .filter_map(|p| {
                                                let id = p.id.as_deref()?.trim();
                                                let name = p.pushname.as_deref()?.trim();
                                                if id.is_empty() || name.is_empty() {
                                                    None
                                                } else {
                                                    Some((id.to_string(), name.to_string()))
                                                }
                                            })
                                            .collect();
                                        let _ = cache.upsert_contacts_batch(&push_pairs);

                                        // 2. Save conversations + pinned + messages
                                        for conv in &hs.conversations {
                                            let raw_jid = conv.id.clone();
                                            if raw_jid.is_empty() || raw_jid == "status@broadcast" {
                                                continue;
                                            }
                                            let jid = cache.canonical_chat_jid(&raw_jid);
                                            let resolved_name = conv
                                                .name
                                                .as_deref()
                                                .or(conv.display_name.as_deref())
                                                .map(str::trim)
                                                .filter(|s| !s.is_empty())
                                                .map(str::to_string)
                                                .or_else(|| cache.lookup_contact_name(&jid))
                                                .or_else(|| {
                                                    conv.pn_jid
                                                        .as_deref()
                                                        .and_then(|pn| cache.lookup_contact_name(pn))
                                                })
                                                .or_else(|| {
                                                    conv.pn_jid
                                                        .as_deref()
                                                        .map(display_jid_fallback)
                                                })
                                                .unwrap_or_default();

                                            let pinned = conv.pinned.unwrap_or(0) as i64;
                                            let mut msgs = Vec::new();
                                            for hm in conv.messages.iter().rev().take(250).rev() {
                                                if let Some(web_msg) = hm.message.as_option() {
                                                    let Some(key) = web_msg.key.as_option() else {
                                                        continue;
                                                    };
                                                    let id = key.id.clone().unwrap_or_default();
                                                    let from_me = key.from_me.unwrap_or(false);
                                                    let ts = web_msg
                                                        .message_timestamp
                                                        .unwrap_or(0)
                                                        as i64;
                                                    let sender = if from_me {
                                                        "Saya".to_string()
                                                    } else {
                                                        web_msg
                                                            .push_name
                                                            .clone()
                                                            .unwrap_or_else(|| {
                                                                if !resolved_name.is_empty() {
                                                                    resolved_name.clone()
                                                                } else {
                                                                    display_jid_fallback(&jid)
                                                                }
                                                            })
                                                    };
                                                    let text = web_msg
                                                        .message
                                                        .as_option()
                                                        .map(extract_message_text)
                                                        .unwrap_or_default();
                                                    if !id.is_empty() && !text.is_empty() {
                                                        if let Some(m_body) = web_msg.message.as_option() {
                                                            let bm = m_body.get_base_message();
                                                            if bm.image_message.is_set()
                                                                || bm.sticker_message.is_set()
                                                                || bm.document_message.is_set()
                                                                || bm.video_message.is_set()
                                                            {
                                                                media_jobs.push((jid.clone(), id.clone(), bm.clone()));
                                                            }
                                                        }
                                                        msgs.push(ChatMessage {
                                                            id,
                                                            chat_jid: jid.clone(),
                                                            sender_name: sender,
                                                            text,
                                                            timestamp: ts,
                                                            from_me,
                                                            media_path: String::new(),
                                                            status: 2,
                                                        });
                                                    }
                                                }
                                            }
                                            let _ = cache.insert_batch(
                                                &jid,
                                                &resolved_name,
                                                pinned,
                                                &msgs,
                                            );
                                            if conv.archived.unwrap_or(false) {
                                                let _ = cache.set_archived(&jid, true);
                                            }
                                        }
                                        let _ = cache.merge_lid_duplicate_chats(&cache.session_db_path());
                                        let _ = tx_bg.send(WaEvent::ChatsUpdated);
                                    }
                                }
                                media_jobs
                            })
                            .await
                            .unwrap_or_default();

                            if !jobs.is_empty() {
                                tokio::spawn(async move {
                                    let sem = Arc::new(tokio::sync::Semaphore::new(4));
                                    for (cj, mid, bm) in jobs.into_iter().rev().take(150) {
                                        let Ok(permit) = sem.clone().acquire_owned().await else {
                                            break;
                                        };
                                        let c = client_media.clone();
                                        let d = dir_media.clone();
                                        let t = tx_media.clone();
                                        tokio::spawn(async move {
                                            let _p = permit;
                                            download_base_media(&c, &d, &t, &cj, &mid, &bm).await;
                                        });
                                    }
                                });
                            }
                        }
                        _ => {}
                    }
                }
            });

        if let Some(phone) = phone_number {
            let digits: String = phone.chars().filter(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                builder = builder.with_pair_code(PairCodeOptions {
                    phone_number: digits,
                    ..Default::default()
                });
            }
        }

        match builder.build().await {
            Ok(bot) => {
                let _ = client_tx.send(bot.client());
                let reason = bot.run().await;
                let _ = ev_tx.send(WaEvent::Error(format!(
                    "Koneksi terputus ({reason:?}), mencoba sambung ulang…"
                )));
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let is_logged_out = format!("{reason:?}").contains("LoggedOut");
                if !is_logged_out {
                    let _ = ev_tx.send(WaEvent::Connecting);
                }
            }
            Err(e) => {
                let _ = ev_tx.send(WaEvent::Error(format!("Gagal build sesi WA: {e}")));
            }
        }
    })
}

async fn download_base_media(
    client: &whatsapp_rust::Client,
    dir: &std::path::Path,
    tx: &Sender<WaEvent>,
    chat_jid: &str,
    msg_id: &str,
    base_msg: &wa::Message,
) {
    let (bytes_res, fname) = if let Some(img) = base_msg.image_message.as_option() {
        (client.download(img, DownloadLimits::default()).await, format!("{msg_id}.jpg"))
    } else if let Some(stk) = base_msg.sticker_message.as_option() {
        (client.download(stk, DownloadLimits::default()).await, format!("{msg_id}.webp"))
    } else if let Some(doc) = base_msg.document_message.as_option() {
        let f = doc
            .file_name
            .clone()
            .unwrap_or_else(|| format!("{msg_id}.bin"))
            .replace('/', "_");
        (client.download(doc, DownloadLimits::default()).await, format!("{msg_id}_{f}"))
    } else if let Some(vid) = base_msg.video_message.as_option() {
        (client.download(vid, DownloadLimits::default()).await, format!("{msg_id}.mp4"))
    } else {
        return;
    };

    if let Ok(bytes) = bytes_res {
        if let Ok(st) = ChatStore::new(dir.to_path_buf()) {
            let p = st.media_dir().join(fname);
            let ok = if p.exists() { true } else { fs::write(&p, &bytes).is_ok() };
            if ok {
                let _ = st.set_message_media(msg_id, p.to_string_lossy().as_ref());
                let _ = tx.send(WaEvent::NewMessage {
                    chat_jid: chat_jid.to_string(),
                });
            }
        }
    }
}

fn extract_message_text(msg: &wa::Message) -> String {
    let msg = msg.get_base_message();
    if let Some(t) = msg.text_content() {
        return t.to_string();
    }
    if let Some(img) = msg.image_message.as_option() {
        if let Some(cap) = img.caption.as_deref().filter(|s| !s.trim().is_empty()) {
            return format!("[Gambar] {cap}");
        }
        return "[Gambar]".to_string();
    }
    if let Some(vid) = msg.video_message.as_option() {
        if let Some(cap) = vid.caption.as_deref().filter(|s| !s.trim().is_empty()) {
            return format!("[Video] {cap}");
        }
        return "[Video]".to_string();
    }
    if msg.audio_message.is_set() {
        return "[Voice Note / Audio]".to_string();
    }
    if let Some(doc) = msg.document_message.as_option() {
        if let Some(name) = doc.file_name.as_deref().filter(|s| !s.trim().is_empty()) {
            return format!("[Dokumen] {name}");
        }
        return "[Dokumen]".to_string();
    }
    if msg.sticker_message.is_set() {
        return "[Stiker]".to_string();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_indonesian_phone_to_jid() {
        assert_eq!(
            normalize_phone_to_jid("08123456789").as_deref(),
            Some("628123456789@s.whatsapp.net")
        );
        assert_eq!(
            normalize_phone_to_jid("+62 812-3456-789").as_deref(),
            Some("628123456789@s.whatsapp.net")
        );
        assert_eq!(normalize_phone_to_jid("123"), None);
    }

    #[test]
    fn sqlite_chat_store_persists_messages_and_unread() {
        let dir = std::env::temp_dir().join(format!(
            "wa-lite-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let store = ChatStore::new(dir.clone()).unwrap();
        let msg = ChatMessage {
            id: "m1".into(),
            chat_jid: "628123456789@s.whatsapp.net".into(),
            sender_name: "Budi".into(),
            text: "Halo!".into(),
            timestamp: 1000,
            from_me: false,
            media_path: String::new(),
        };
        store.insert_message(&msg, Some("Budi"), true).unwrap();
        store.set_pinned(&msg.chat_jid, 100).unwrap();
        let chats = store.list_chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].name, "Budi");
        assert_eq!(chats[0].unread_count, 1);
        assert_eq!(chats[0].pinned, 100);

        store.mark_read(&msg.chat_jid).unwrap();
        assert_eq!(store.list_chats().unwrap()[0].unread_count, 0);
        assert_eq!(store.list_messages(&msg.chat_jid, 50).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
