use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SQLite error: {0}")]
    Sqlite(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSummary {
    pub jid: String,
    pub name: String,
    pub last_message: String,
    pub last_ts: i64,
    pub unread_count: i64,
    pub is_group: bool,
    pub pinned: i64,
    pub archived: bool,
    pub avatar_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub chat_jid: String,
    pub sender_name: String,
    pub text: String,
    pub timestamp: i64,
    pub from_me: bool,
    pub media_path: String,
    pub status: i64,
}

fn sql_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

pub struct ChatStore {
    data_dir: PathBuf,
    db_path: PathBuf,
}

impl ChatStore {
    pub fn new(data_dir: PathBuf) -> Result<Self, StoreError> {
        fs::create_dir_all(&data_dir)?;
        fs::create_dir_all(data_dir.join("avatars"))?;
        let db_path = data_dir.join("chats_cache.db");
        let store = Self { data_dir, db_path };
        store.init()?;
        Ok(store)
    }

    pub fn default_mac() -> Result<Self, StoreError> {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        let data_dir = std::env::var("WA_LITE_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(format!("{home}/Library/Application Support/wa-lite-rs")));
        Self::new(data_dir)
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn avatars_dir(&self) -> PathBuf {
        self.data_dir.join("avatars")
    }

    pub fn media_dir(&self) -> PathBuf {
        let p = self.data_dir.join("media");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn emoji_dir(&self) -> PathBuf {
        let p = self.data_dir.join("emoji_cache");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn list_saved_stickers(&self, limit: usize) -> Vec<String> {
        let dir = self.media_dir();
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("webp") {
                out.push(p.to_string_lossy().to_string());
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }

    pub fn session_db_path(&self) -> PathBuf {
        self.data_dir.join("wa_session.db")
    }

    fn exec(&self, sql: &str) -> Result<(), StoreError> {
        let out = Command::new("/usr/bin/sqlite3")
            .arg("-cmd")
            .arg(".timeout 5000")
            .arg(&self.db_path)
            .arg(sql)
            .output()?;
        if !out.status.success() {
            return Err(StoreError::Sqlite(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        Ok(())
    }

    fn query_json(&self, sql: &str) -> Result<String, StoreError> {
        let out = Command::new("/usr/bin/sqlite3")
            .arg("-cmd")
            .arg(".timeout 5000")
            .arg(&self.db_path)
            .arg("-json")
            .arg(sql)
            .output()?;
        if !out.status.success() {
            return Err(StoreError::Sqlite(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() {
            Ok("[]".to_string())
        } else {
            Ok(s)
        }
    }

    fn init(&self) -> Result<(), StoreError> {
        let schema = r#"
CREATE TABLE IF NOT EXISTS chats (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    last_message TEXT NOT NULL DEFAULT '',
    last_ts INTEGER NOT NULL DEFAULT 0,
    unread_count INTEGER NOT NULL DEFAULT 0,
    is_group INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    avatar_path TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS contacts (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    chat_jid TEXT NOT NULL,
    sender_name TEXT NOT NULL,
    text TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    from_me INTEGER NOT NULL DEFAULT 0,
    media_path TEXT NOT NULL DEFAULT '',
    status INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_msg_chat_ts ON messages(chat_jid, timestamp);
"#;
        self.exec(schema)?;
        // Safe migrations for existing DBs
        let _ = self.exec("ALTER TABLE chats ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;");
        let _ = self.exec("ALTER TABLE chats ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;");
        let _ = self.exec("ALTER TABLE chats ADD COLUMN avatar_path TEXT NOT NULL DEFAULT '';");
        let _ = self.exec("ALTER TABLE messages ADD COLUMN media_path TEXT NOT NULL DEFAULT '';");
        let _ = self.exec("ALTER TABLE messages ADD COLUMN status INTEGER NOT NULL DEFAULT 1;");
        Ok(())
    }

    pub fn upsert_contacts_batch(&self, pairs: &[(String, String)]) -> Result<(), StoreError> {
        if pairs.is_empty() {
            return Ok(());
        }
        let mut sql = String::from("BEGIN;\n");
        for (jid, name) in pairs {
            let n = name.trim();
            if jid.trim().is_empty() || n.is_empty() {
                continue;
            }
            sql.push_str(&format!(
                "INSERT INTO contacts (jid, name) VALUES ({j}, {n}) ON CONFLICT(jid) DO UPDATE SET name = excluded.name;\n",
                j = sql_quote(jid.trim()),
                n = sql_quote(n),
            ));
            sql.push_str(&format!(
                "UPDATE chats SET name = {n} WHERE jid = {j};\n",
                j = sql_quote(jid.trim()),
                n = sql_quote(n),
            ));
        }
        sql.push_str("COMMIT;");
        self.exec(&sql)
    }

    pub fn contact_count(&self) -> i64 {
        let Ok(raw) = self.query_json("SELECT COUNT(*) AS cnt FROM contacts;") else {
            return 0;
        };
        let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
            return 0;
        };
        rows.first()
            .and_then(|r| r.get("cnt"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0)
    }

    pub fn list_unresolved_user_jids(&self, limit: usize) -> Vec<String> {
        let sql = format!(
            "SELECT jid FROM chats WHERE is_group = 0 AND jid LIKE '%@s.whatsapp.net' AND (name = '' OR name GLOB '[0-9+]*') ORDER BY last_ts DESC LIMIT {limit};"
        );
        let Ok(raw) = self.query_json(&sql) else {
            return Vec::new();
        };
        let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
            return Vec::new();
        };
        rows.into_iter()
            .filter_map(|r| r.get("jid").and_then(|v| v.as_str()).map(str::to_string))
            .collect()
    }

    pub fn canonical_chat_jid(&self, jid: &str) -> String {
        if !jid.ends_with("@lid") {
            return jid.to_string();
        }
        let lid = jid.split('@').next().unwrap_or(jid);
        let session_db = self.data_dir.join("wa_session.db");
        if !session_db.exists() {
            return jid.to_string();
        }
        let sql = format!(
            "ATTACH DATABASE {s} AS sess;
SELECT phone_number || '@s.whatsapp.net' AS pn FROM sess.lid_pn_mapping WHERE lid = {l} AND phone_number != '' LIMIT 1;
DETACH DATABASE sess;",
            s = sql_quote(&session_db.to_string_lossy()),
            l = sql_quote(lid),
        );
        if let Ok(raw) = self.query_json(&sql) {
            if let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
                if let Some(pn) = rows.first().and_then(|r| r.get("pn")).and_then(|v| v.as_str()) {
                    return pn.to_string();
                }
            }
        }
        jid.to_string()
    }

    pub fn merge_lid_duplicate_chats(&self, session_db: &Path) -> Result<(), StoreError> {
        if !session_db.exists() {
            return Ok(());
        }
        let sql = format!(
            "ATTACH DATABASE {s} AS sess;
CREATE TEMP TABLE _lid_map AS
SELECT c.jid AS lid_jid, m.phone_number || '@s.whatsapp.net' AS pn_jid,
       c.name AS lid_name, c.last_message, c.last_ts, c.unread_count, c.pinned, c.archived, c.avatar_path
FROM chats c
JOIN sess.lid_pn_mapping m ON (m.lid || '@lid') = c.jid
WHERE c.jid LIKE '%@lid' AND m.phone_number != '';

INSERT OR IGNORE INTO chats (jid, name, last_message, last_ts, unread_count, is_group, pinned, archived, avatar_path)
SELECT pn_jid,
       COALESCE((SELECT ct.name FROM contacts ct WHERE ct.jid = pn_jid AND ct.name != '' LIMIT 1), lid_name),
       last_message, last_ts, unread_count, 0, pinned, archived, avatar_path
FROM _lid_map;

UPDATE chats SET
    last_message = CASE
        WHEN COALESCE((SELECT MAX(last_ts) FROM _lid_map lm WHERE lm.pn_jid = chats.jid), -1) > chats.last_ts
        THEN COALESCE((SELECT lm.last_message FROM _lid_map lm WHERE lm.pn_jid = chats.jid ORDER BY lm.last_ts DESC LIMIT 1), chats.last_message)
        ELSE chats.last_message
    END,
    last_ts = MAX(chats.last_ts, COALESCE((SELECT MAX(lm.last_ts) FROM _lid_map lm WHERE lm.pn_jid = chats.jid), 0)),
    unread_count = chats.unread_count + COALESCE((SELECT SUM(lm.unread_count) FROM _lid_map lm WHERE lm.pn_jid = chats.jid), 0),
    pinned = MAX(chats.pinned, COALESCE((SELECT MAX(lm.pinned) FROM _lid_map lm WHERE lm.pn_jid = chats.jid), 0)),
    archived = MAX(chats.archived, COALESCE((SELECT MAX(lm.archived) FROM _lid_map lm WHERE lm.pn_jid = chats.jid), 0))
WHERE jid IN (SELECT pn_jid FROM _lid_map);

UPDATE OR IGNORE messages SET chat_jid = (SELECT lm.pn_jid FROM _lid_map lm WHERE lm.lid_jid = messages.chat_jid LIMIT 1)
WHERE chat_jid IN (SELECT lid_jid FROM _lid_map);
DELETE FROM messages WHERE chat_jid IN (SELECT lid_jid FROM _lid_map);
DELETE FROM chats WHERE jid IN (SELECT lid_jid FROM _lid_map);
DROP TABLE _lid_map;
DETACH DATABASE sess;",
            s = sql_quote(&session_db.to_string_lossy()),
        );
        self.exec(&sql)
    }

    pub fn resolve_lid_names_from_session(&self, session_db: &Path) -> Result<(), StoreError> {
        if !session_db.exists() {
            return Ok(());
        }
        let _ = self.merge_lid_duplicate_chats(session_db);
        let sql = format!(
            "ATTACH DATABASE {s} AS sess;
UPDATE chats SET name = COALESCE(
    (SELECT c.name FROM sess.lid_pn_mapping m JOIN contacts c ON c.jid = (m.phone_number || '@s.whatsapp.net') WHERE (m.lid || '@lid') = chats.jid AND c.name != '' LIMIT 1),
    (SELECT '+' || m.phone_number FROM sess.lid_pn_mapping m WHERE (m.lid || '@lid') = chats.jid AND m.phone_number != '' LIMIT 1),
    chats.name
)
WHERE chats.jid LIKE '%@lid' AND (chats.name = '' OR chats.name GLOB '[0-9]*' OR chats.name LIKE '%@lid' OR chats.name LIKE 'Akun %');
UPDATE chats SET name = COALESCE(
    (SELECT c.name FROM contacts c WHERE c.jid = chats.jid AND c.name != '' LIMIT 1),
    '+' || substr(chats.jid, 1, instr(chats.jid, '@') - 1)
)
WHERE chats.jid LIKE '%@s.whatsapp.net' AND (chats.name = '' OR chats.name GLOB '[0-9]*');
UPDATE messages SET sender_name = COALESCE(
    (SELECT c.name FROM chats c WHERE c.jid = messages.chat_jid AND c.name != '' AND c.name NOT GLOB '[0-9]*' LIMIT 1),
    messages.sender_name
)
WHERE messages.from_me = 0 AND messages.sender_name GLOB '[0-9]*' AND messages.sender_name = substr(messages.chat_jid, 1, instr(messages.chat_jid, '@') - 1);
DETACH DATABASE sess;",
            s = sql_quote(&session_db.to_string_lossy()),
        );
        self.exec(&sql)
    }

    pub fn lookup_contact_name(&self, jid: &str) -> Option<String> {
        let sql = format!(
            "SELECT name FROM contacts WHERE jid = {} LIMIT 1;",
            sql_quote(jid)
        );
        let raw = self.query_json(&sql).ok()?;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&raw).ok()?;
        rows.first()
            .and_then(|r| r.get("name"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    }

    pub fn resolve_mention(&self, digits: &str) -> (String, String) {
        let lid_jid = format!("{digits}@lid");
        let pn_jid = format!("{digits}@s.whatsapp.net");
        if let Some(name) = self.lookup_contact_name(&lid_jid) {
            return (lid_jid, name);
        }
        if let Some(name) = self.lookup_contact_name(&pn_jid) {
            return (pn_jid, name);
        }
        let session_db = self.data_dir.join("wa_session.db");
        if session_db.exists() {
            let sql = format!(
                "ATTACH DATABASE {s} AS sess;
SELECT m.phone_number, COALESCE((SELECT c.name FROM contacts c WHERE c.jid = m.phone_number || '@s.whatsapp.net' LIMIT 1), '+' || m.phone_number) AS label
FROM sess.lid_pn_mapping m WHERE m.lid = {d} LIMIT 1;
DETACH DATABASE sess;",
                s = sql_quote(&session_db.to_string_lossy()),
                d = sql_quote(digits),
            );
            if let Ok(raw) = self.query_json(&sql) {
                if let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
                    if let Some(r) = rows.first() {
                        if let Some(label) = r.get("label").and_then(|v| v.as_str()) {
                            let target_jid = r
                                .get("phone_number")
                                .and_then(|v| v.as_str())
                                .map(|p| format!("{p}@s.whatsapp.net"))
                                .unwrap_or(lid_jid);
                            return (target_jid, label.to_string());
                        }
                    }
                }
            }
        }
        (lid_jid, format!("+{digits}"))
    }

    pub fn upsert_chat(&self, jid: &str, name: &str) -> Result<(), StoreError> {
        let is_group = if jid.ends_with("@g.us") { 1 } else { 0 };
        let clean_name = if name.trim().is_empty() {
            self.lookup_contact_name(jid)
                .unwrap_or_else(|| display_jid_fallback(jid))
        } else {
            name.trim().to_string()
        };
        let sql = format!(
            "INSERT INTO chats (jid, name, is_group) VALUES ({j}, {n}, {g}) ON CONFLICT(jid) DO UPDATE SET name = CASE WHEN excluded.name != '' AND excluded.name != {fb} THEN excluded.name ELSE chats.name END;",
            j = sql_quote(jid),
            n = sql_quote(&clean_name),
            g = is_group,
            fb = sql_quote(&display_jid_fallback(jid)),
        );
        self.exec(&sql)
    }

    fn update_chat_flag_with_lid_alias(&self, jid: &str, col: &str, val: i64) -> Result<(), StoreError> {
        let session_db = self.data_dir.join("wa_session.db");
        let user = jid.split('@').next().unwrap_or(jid);
        if session_db.exists() && (jid.ends_with("@s.whatsapp.net") || jid.ends_with("@lid")) {
            let sql = format!(
                "ATTACH DATABASE {s} AS sess;
UPDATE chats SET {col} = {val} WHERE jid = {j}
OR jid IN (SELECT lid || '@lid' FROM sess.lid_pn_mapping WHERE phone_number = {u})
OR jid IN (SELECT phone_number || '@s.whatsapp.net' FROM sess.lid_pn_mapping WHERE lid = {u});
DETACH DATABASE sess;",
                s = sql_quote(&session_db.to_string_lossy()),
                j = sql_quote(jid),
                u = sql_quote(user),
            );
            return self.exec(&sql);
        }
        let sql = format!(
            "UPDATE chats SET {col} = {val} WHERE jid = {j};",
            j = sql_quote(jid),
        );
        self.exec(&sql)
    }

    pub fn set_pinned(&self, jid: &str, pinned: i64) -> Result<(), StoreError> {
        self.update_chat_flag_with_lid_alias(jid, "pinned", pinned.max(0))
    }

    pub fn set_archived(&self, jid: &str, archived: bool) -> Result<(), StoreError> {
        self.update_chat_flag_with_lid_alias(jid, "archived", if archived { 1 } else { 0 })
    }

    pub fn ensure_archived_chat(&self, jid: &str, archived: bool) -> Result<(), StoreError> {
        self.set_archived(jid, archived)?;
        if !archived {
            return Ok(());
        }
        let session_db = self.data_dir.join("wa_session.db");
        let user = jid.split('@').next().unwrap_or(jid);
        let exists_sql = if session_db.exists()
            && (jid.ends_with("@s.whatsapp.net") || jid.ends_with("@lid"))
        {
            format!(
                "ATTACH DATABASE {s} AS sess;
SELECT COUNT(*) AS cnt FROM chats WHERE jid = {j}
OR jid IN (SELECT lid || '@lid' FROM sess.lid_pn_mapping WHERE phone_number = {u})
OR jid IN (SELECT phone_number || '@s.whatsapp.net' FROM sess.lid_pn_mapping WHERE lid = {u});
DETACH DATABASE sess;",
                s = sql_quote(&session_db.to_string_lossy()),
                j = sql_quote(jid),
                u = sql_quote(user),
            )
        } else {
            format!("SELECT COUNT(*) AS cnt FROM chats WHERE jid = {};", sql_quote(jid))
        };
        let raw = self.query_json(&exists_sql)?;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap_or_default();
        let cnt = rows.first().and_then(|r| r.get("cnt")).and_then(|v| v.as_i64()).unwrap_or(0);
        if cnt == 0 {
            let name = self
                .lookup_contact_name(jid)
                .unwrap_or_else(|| display_jid_fallback(jid));
            let is_group = if jid.ends_with("@g.us") { 1 } else { 0 };
            let ins = format!(
                "INSERT OR IGNORE INTO chats (jid, name, is_group, archived) VALUES ({j}, {n}, {ig}, 1);",
                j = sql_quote(jid),
                n = sql_quote(&name),
                ig = is_group,
            );
            self.exec(&ins)?;
        }
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Option<String> {
        let sql = format!("SELECT value FROM meta WHERE key = {} LIMIT 1;", sql_quote(key));
        let raw = self.query_json(&sql).ok()?;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&raw).ok()?;
        rows.first()
            .and_then(|r| r.get("value"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    }

    pub fn set_meta(&self, key: &str, val: &str) -> Result<(), StoreError> {
        let sql = format!(
            "INSERT INTO meta (key, value) VALUES ({k}, {v}) ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
            k = sql_quote(key),
            v = sql_quote(val),
        );
        self.exec(&sql)
    }

    pub fn set_avatar_path(&self, jid: &str, path: &str) -> Result<(), StoreError> {
        let sql = format!(
            "UPDATE chats SET avatar_path = {a} WHERE jid = {j};",
            a = sql_quote(path),
            j = sql_quote(jid),
        );
        self.exec(&sql)
    }

    pub fn insert_message(
        &self,
        msg: &ChatMessage,
        chat_name: Option<&str>,
        increment_unread: bool,
    ) -> Result<(), StoreError> {
        let fallback_name = chat_name
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| self.lookup_contact_name(&msg.chat_jid))
            .unwrap_or_else(|| display_jid_fallback(&msg.chat_jid));
        let is_group = if msg.chat_jid.ends_with("@g.us") { 1 } else { 0 };
        let inc = if increment_unread && !msg.from_me { 1 } else { 0 };

        let sql = format!(
            "INSERT OR IGNORE INTO messages (id, chat_jid, sender_name, text, timestamp, from_me, media_path, status) VALUES ({id}, {cj}, {sn}, {tx}, {ts}, {fm}, {mp}, {st});
INSERT INTO chats (jid, name, last_message, last_ts, unread_count, is_group) VALUES ({cj}, {cn}, {tx}, {ts}, {inc}, {ig})
ON CONFLICT(jid) DO UPDATE SET
    name = CASE WHEN chats.name = '' OR chats.name = {fb} THEN {cn} ELSE chats.name END,
    last_message = CASE WHEN {ts} >= chats.last_ts THEN {tx} ELSE chats.last_message END,
    last_ts = MAX(chats.last_ts, {ts}),
    unread_count = chats.unread_count + {inc};",
            id = sql_quote(&msg.id),
            cj = sql_quote(&msg.chat_jid),
            sn = sql_quote(&msg.sender_name),
            tx = sql_quote(&msg.text),
            ts = msg.timestamp,
            fm = if msg.from_me { 1 } else { 0 },
            mp = sql_quote(&msg.media_path),
            st = msg.status,
            cn = sql_quote(&fallback_name),
            fb = sql_quote(&display_jid_fallback(&msg.chat_jid)),
            inc = inc,
            ig = is_group,
        );
        self.exec(&sql)
    }

    pub fn set_message_media(&self, id: &str, media_path: &str) -> Result<(), StoreError> {
        let sql = format!(
            "UPDATE messages SET media_path = {mp} WHERE id = {id};",
            mp = sql_quote(media_path),
            id = sql_quote(id),
        );
        self.exec(&sql)
    }

    pub fn delete_message(&self, id: &str) -> Result<(), StoreError> {
        let sql = format!("DELETE FROM messages WHERE id = {};", sql_quote(id));
        self.exec(&sql)
    }

    pub fn mark_message_revoked(&self, id: &str) -> Result<(), StoreError> {
        let sql = format!(
            "UPDATE messages SET text = 'Pesan ini telah dihapus', media_path = '' WHERE id = {};",
            sql_quote(id)
        );
        self.exec(&sql)
    }

    pub fn update_message_status(&self, ids: &[String], status: i64) -> Result<(), StoreError> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut sql = String::from("BEGIN;\n");
        for id in ids {
            sql.push_str(&format!(
                "UPDATE messages SET status = MAX(status, {status}) WHERE id = {id};\n",
                id = sql_quote(id),
            ));
        }
        sql.push_str("COMMIT;");
        self.exec(&sql)
    }

    pub fn insert_batch(
        &self,
        chat_jid: &str,
        chat_name: &str,
        pinned: i64,
        msgs: &[ChatMessage],
    ) -> Result<(), StoreError> {
        let cname = if chat_name.trim().is_empty() {
            self.lookup_contact_name(chat_jid)
                .unwrap_or_else(|| display_jid_fallback(chat_jid))
        } else {
            chat_name.trim().to_string()
        };
        if msgs.is_empty() {
            self.upsert_chat(chat_jid, &cname)?;
            if pinned > 0 {
                self.set_pinned(chat_jid, pinned)?;
            }
            return Ok(());
        }
        let mut sql = String::from("BEGIN;\n");
        let is_group = if chat_jid.ends_with("@g.us") { 1 } else { 0 };
        let mut latest_msg = "";
        let mut latest_ts = 0i64;
        for m in msgs {
            if m.timestamp >= latest_ts {
                latest_ts = m.timestamp;
                latest_msg = &m.text;
            }
            sql.push_str(&format!(
                "INSERT OR IGNORE INTO messages (id, chat_jid, sender_name, text, timestamp, from_me, status) VALUES ({}, {}, {}, {}, {}, {}, {});\n",
                sql_quote(&m.id),
                sql_quote(&m.chat_jid),
                sql_quote(&m.sender_name),
                sql_quote(&m.text),
                m.timestamp,
                if m.from_me { 1 } else { 0 },
                m.status
            ));
        }
        sql.push_str(&format!(
            "INSERT INTO chats (jid, name, last_message, last_ts, unread_count, is_group, pinned) VALUES ({cj}, {cn}, {lm}, {lt}, 0, {ig}, {pin})
ON CONFLICT(jid) DO UPDATE SET
    name = CASE WHEN {cn} != '' AND {cn} != {fb} THEN {cn} ELSE chats.name END,
    last_message = CASE WHEN {lt} >= chats.last_ts AND {lm} != '' THEN {lm} ELSE chats.last_message END,
    last_ts = MAX(chats.last_ts, {lt}),
    pinned = CASE WHEN {pin} > 0 THEN {pin} ELSE chats.pinned END;\nCOMMIT;",
            cj = sql_quote(chat_jid),
            cn = sql_quote(&cname),
            fb = sql_quote(&display_jid_fallback(chat_jid)),
            lm = sql_quote(latest_msg),
            lt = latest_ts,
            ig = is_group,
            pin = pinned.max(0),
        ));
        self.exec(&sql)
    }

    pub fn mark_read(&self, jid: &str) -> Result<(), StoreError> {
        let sql = format!(
            "UPDATE chats SET unread_count = 0 WHERE jid = {};",
            sql_quote(jid)
        );
        self.exec(&sql)
    }

    pub fn list_chats(&self) -> Result<Vec<ChatSummary>, StoreError> {
        let raw = self.query_json(
            "SELECT jid, name, last_message, last_ts, unread_count, is_group, pinned, archived, avatar_path FROM chats ORDER BY (pinned > 0) DESC, pinned DESC, last_ts DESC LIMIT 1000;",
        )?;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&raw)?;
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                Some(ChatSummary {
                    jid: r.get("jid")?.as_str()?.to_string(),
                    name: r.get("name")?.as_str().unwrap_or("").to_string(),
                    last_message: r.get("last_message")?.as_str().unwrap_or("").to_string(),
                    last_ts: r.get("last_ts")?.as_i64().unwrap_or(0),
                    unread_count: r.get("unread_count")?.as_i64().unwrap_or(0),
                    is_group: r.get("is_group")?.as_i64().unwrap_or(0) != 0,
                    pinned: r.get("pinned").and_then(|v| v.as_i64()).unwrap_or(0),
                    archived: r.get("archived").and_then(|v| v.as_i64()).unwrap_or(0) != 0,
                    avatar_path: r
                        .get("avatar_path")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
            })
            .collect())
    }

    pub fn list_messages(&self, chat_jid: &str, limit: usize) -> Result<Vec<ChatMessage>, StoreError> {
        let sql = format!(
            "SELECT * FROM (SELECT id, chat_jid, sender_name, text, timestamp, from_me, media_path, status FROM messages WHERE chat_jid = {j} ORDER BY timestamp DESC LIMIT {limit}) ORDER BY timestamp ASC;",
            j = sql_quote(chat_jid),
        );
        let raw = self.query_json(&sql)?;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&raw)?;
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                Some(ChatMessage {
                    id: r.get("id")?.as_str()?.to_string(),
                    chat_jid: r.get("chat_jid")?.as_str()?.to_string(),
                    sender_name: r.get("sender_name")?.as_str().unwrap_or("").to_string(),
                    text: r.get("text")?.as_str().unwrap_or("").to_string(),
                    timestamp: r.get("timestamp")?.as_i64().unwrap_or(0),
                    from_me: r.get("from_me")?.as_i64().unwrap_or(0) != 0,
                    media_path: r
                        .get("media_path")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    status: r.get("status").and_then(|v| v.as_i64()).unwrap_or(1),
                })
            })
            .collect())
    }
}

pub fn display_jid_fallback(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    if jid.ends_with("@s.whatsapp.net") {
        format!("+{user}")
    } else if jid.ends_with("@g.us") {
        let short: String = user.chars().take(8).collect();
        format!("Grup {short}")
    } else if jid.ends_with("@lid") {
        let short: String = user.chars().take(8).collect();
        format!("Akun {short}")
    } else {
        user.to_string()
    }
}

pub fn normalize_phone_to_jid(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.contains('@') {
        return Some(trimmed.to_string());
    }
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 7 {
        return None;
    }
    let normalized = if let Some(rest) = digits.strip_prefix('0') {
        format!("62{rest}")
    } else {
        digits
    };
    Some(format!("{normalized}@s.whatsapp.net"))
}

pub fn run_store_self_test() -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("wa_lite_selftest_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let store = ChatStore::new(dir.clone()).map_err(|e| format!("temp init: {e}"))?;
    store
        .upsert_contacts_batch(&[("6281329970317@s.whatsapp.net".into(), "Ibu Negara 1".into())])
        .map_err(|e| format!("upsert_contacts: {e}"))?;
    if store.contact_count() != 1 {
        return Err(format!("expected contact_count=1, got {}", store.contact_count()));
    }
    let msg = ChatMessage {
        id: "m1".into(),
        chat_jid: "6281329970317@s.whatsapp.net".into(),
        sender_name: "Ibu Negara 1".into(),
        text: "Halo test".into(),
        timestamp: 1797780000,
        from_me: true,
        media_path: String::new(),
        status: 2,
    };
    store
        .insert_message(&msg, None, false)
        .map_err(|e| format!("insert_message: {e}"))?;
    store
        .set_meta("archive_v2", "1")
        .map_err(|e| format!("set_meta: {e}"))?;
    if store.get_meta("archive_v2").as_deref() != Some("1") {
        return Err("get_meta mismatch".into());
    }
    let tmp_chats = store.list_chats().map_err(|e| format!("temp list_chats: {e}"))?;
    let tmp_msgs = store
        .list_messages("6281329970317@s.whatsapp.net", 50)
        .map_err(|e| format!("temp list_messages: {e}"))?;
    let _ = fs::remove_dir_all(&dir);
    if tmp_chats.len() != 1 || tmp_msgs.len() != 1 {
        return Err("temp roundtrip count mismatch".into());
    }

    let live = ChatStore::default_mac().map_err(|e| format!("live init: {e}"))?;
    let live_chats = live.list_chats().map_err(|e| format!("live list_chats: {e}"))?;
    let active = live_chats.iter().filter(|c| !c.archived).count();
    let archived = live_chats.iter().filter(|c| c.archived).count();
    let pinned = live_chats.iter().filter(|c| c.pinned > 0).count();
    let first_msgs = if let Some(first) = live_chats.iter().find(|c| !c.archived).or_else(|| live_chats.first()) {
        live.list_messages(&first.jid, 200)
            .map_err(|e| format!("live list_messages({}): {e}", first.jid))?
            .len()
    } else {
        0
    };
    Ok(format!(
        "SELF_TEST_OK total_chats={} active={} archived={} pinned={} first_chat_msgs={} contacts={}",
        live_chats.len(),
        active,
        archived,
        pinned,
        first_msgs,
        live.contact_count()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_roundtrip_chats_messages_contacts_and_meta() {
        let dir = std::env::temp_dir().join(format!(
            "wa_lite_store_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let store = ChatStore::new(dir.clone()).expect("init store");

        store
            .upsert_contacts_batch(&[("6281329970317@s.whatsapp.net".into(), "Ibu Negara 1".into())])
            .expect("upsert contacts");
        assert_eq!(store.contact_count(), 1);
        assert_eq!(
            store.lookup_contact_name("6281329970317@s.whatsapp.net").as_deref(),
            Some("Ibu Negara 1")
        );

        let msg = ChatMessage {
            id: "m1".into(),
            chat_jid: "6281329970317@s.whatsapp.net".into(),
            sender_name: "Ibu Negara 1".into(),
            text: "Halo test".into(),
            timestamp: 1797780000,
            from_me: false,
            media_path: String::new(),
            status: 1,
        };
        store.insert_message(&msg, None, true).expect("insert msg");
        store.set_meta("archive_v2", "1").expect("set meta");
        assert_eq!(store.get_meta("archive_v2").as_deref(), Some("1"));

        let chats = store.list_chats().expect("list_chats must parse clean JSON");
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].name, "Ibu Negara 1");

        let msgs = store
            .list_messages("6281329970317@s.whatsapp.net", 50)
            .expect("list_messages must parse clean JSON");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].text, "Halo test");

        let _ = fs::remove_dir_all(&dir);
    }
}
