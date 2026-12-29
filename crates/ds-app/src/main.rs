//! Native Rust 2017 Discord client — full chat frontend on GPUI 0.3 (no Electron, no WebView).
//!
//! Features implemented end-to-end against the Go REST v6 / Gateway v6 backend:
//!  - Login screen + session persistence (token file) + logout
//!  - Text editing fields with cursor, Home/End/Left/Right/Delete, Shift+Enter newlines,
//!    Ctrl+A/C/X/V clipboard support (composer, search, login fields, modal inputs)
//!  - Guilds: switch, create server (`+`), rename via header dropdown, server dropdown menu
//!  - Channels: text & voice channels, create channel, unread markers, DM channels
//!  - DMs / Home view: home icon opens Direct Messages, member profiles -> "Message @user" opens DM
//!  - Messages: grouped history with scrollback, Edit / Delete / Pin / Unpin, quick reactions
//!    (fire, heart, thumbs up, laugh) with live chips, NEW MESSAGES divider
//!  - Emoji picker popover (inserts into composer)
//!  - Search in channel with results view and clear
//!  - Presence: online / idle / dnd / invisible status selector + PRESENCE_UPDATE sync, member grouping
//!  - Typing indicator (send throttle + receive display)
//!  - Voice channel lobby UI: join voice channels, connected-users list, mute/deafen/disconnect
//!    (audio media transport itself is a separate milestone — this is the full voice lobby frontend)
//!  - Settings modal (compact messages, 24h timestamps, status, logout)

mod ui;

use ds_client::{GatewayEncoding, GatewaySession, RestClient, SessionConfig};
use ds_core::gateway::{opcode, GatewayPayload};
use ds_core::model;
use ds_core::permissions::channel_type;
use ds_ui::theme::DARK;
use gpui::{
    prelude::*, App, Bounds, ClipboardItem, Context, FocusHandle, KeyDownEvent, ScrollHandle, Window,
    WindowBounds, WindowOptions, px, size,
};
use gpui_platform::application;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) const FONT: &str = "Segoe UI";
pub(crate) const ONLINE_COLOR: u32 = 0x43b581;
pub(crate) const IDLE_COLOR: u32 = 0xfaa61a;
pub(crate) const DND_COLOR: u32 = 0xf04747;
pub(crate) const OFFLINE_COLOR: u32 = 0x747f8d;

pub(crate) const QUICK_REACTIONS: &[&str] = &["🔥", "❤️", "👍", "😂", "🎉"];

pub(crate) const EMOJIS: &[&str] = &[
    "😀", "😁", "😂", "🤣", "😃", "😄", "😅", "😆", "😉", "😊", "😋", "😎", "😍", "😘", "😗", "🤔",
    "😏", "😌", "😴", "😷", "🤒", "🤕", "🤢", "🙃", "🙄", "😬", "😤", "😢", "😭", "😱", "😳", "😵",
    "😡", "🤬", "👍", "👎", "👏", "🙌", "🤝", "🙏", "💪", "🤙", "👌", "✌️", "❤️", "💔", "💯", "💢",
    "🔥", "✨", "🎉", "🎊", "🚀", "💀", "💩", "👀", "🧠", "🤖", "👻", "🐸", "🍕", "🍔", "☕", "🍺",
];

pub(crate) const GUILD_COLORS: [u32; 4] = [0x7289da, 0x43b581, 0xf04747, 0xfaa61a];

// ---------------------------------------------------------------------------
// Small model helpers
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct AppUser {
    pub id: String,
    pub name: String,
    pub discriminator: String,
    pub color: u32,
    pub bot: bool,
    pub presence: String,
    pub joined: String,
}

#[derive(Clone)]
pub(crate) struct AppChannel {
    pub id: String,
    pub name: String,
    pub kind: u8,
    pub topic: String,
    pub unread: bool,
}

#[derive(Clone)]
pub(crate) struct AppGuild {
    pub id: String,
    pub name: String,
    pub channels: Vec<AppChannel>,
    pub members: Vec<AppUser>,
}

#[derive(Clone)]
pub(crate) struct AppDm {
    pub channel: AppChannel,
    pub recipient: AppUser,
}

#[derive(Clone)]
pub(crate) struct AppMessage {
    pub id: String,
    pub channel_id: String,
    pub author_id: String,
    pub author: String,
    pub color: u32,
    pub timestamp12: String,
    pub timestamp24: String,
    pub minutes: u32,
    pub reactions: Vec<(String, u32)>,
    pub content: String,
    pub pinned: bool,
}

pub(crate) fn hash_color(name: &str) -> u32 {
    if name == "retro" {
        return DARK.blurple;
    }
    let sum: u32 = name.bytes().map(|b| b as u32).sum();
    [0x43b581, 0xf04747, 0xfaa61a, 0x9b59b6, 0xe67e22][(sum as usize) % 5]
}

pub(crate) fn color_for(name: &str, bot: bool) -> u32 {
    if bot {
        DARK.blurple
    } else {
        hash_color(name)
    }
}

pub(crate) fn presence_color(p: &str) -> u32 {
    match p {
        "online" => ONLINE_COLOR,
        "idle" => IDLE_COLOR,
        "dnd" => DND_COLOR,
        _ => OFFLINE_COLOR,
    }
}

pub(crate) fn presence_text(p: &str) -> String {
    match p {
        "online" => "Online".to_string(),
        "idle" => "Idle".to_string(),
        "dnd" => "Do Not Disturb".to_string(),
        "invisible" => "Invisible".to_string(),
        _ => "Offline".to_string(),
    }
}

pub(crate) fn fmt_time12(iso: &str) -> String {
    if iso.len() >= 16 && iso.as_bytes()[4] == b'-' {
        let h: u32 = iso[11..13].parse().unwrap_or(0);
        let m = &iso[14..16];
        let h12 = match h % 12 {
            0 => 12,
            x => x,
        };
        let ampm = if h < 12 { "AM" } else { "PM" };
        return format!("Today at {}:{} {}", h12, m, ampm);
    }
    iso.to_string()
}

pub(crate) fn fmt_time24(iso: &str) -> String {
    if iso.len() >= 16 && iso.as_bytes()[4] == b'-' {
        return format!("Today at {}", &iso[11..16]);
    }
    iso.to_string()
}

pub(crate) fn minutes_of(iso_or_label: &str) -> u32 {
    let b = iso_or_label.as_bytes();
    if b.len() >= 16 && b[4] == b'-' {
        let h: u32 = iso_or_label[11..13].parse().unwrap_or(0);
        let m: u32 = iso_or_label[14..16].parse().unwrap_or(0);
        return h * 60 + m;
    }
    0
}

pub(crate) fn initial_of(name: &str) -> String {
    name.chars().next().unwrap_or('?').to_uppercase().to_string()
}

pub(crate) fn guild_initials(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace().take(2) {
        if let Some(c) = word.chars().next() {
            out.extend(c.to_uppercase());
        }
    }
    if out.is_empty() {
        "?".into()
    } else {
        out
    }
}

pub(crate) fn app_user(u: &model::User, is_me: bool) -> AppUser {
    AppUser {
        id: u.id.to_string(),
        name: u.username.clone(),
        discriminator: u.discriminator.clone(),
        color: if is_me {
            DARK.blurple
        } else {
            color_for(&u.username, u.bot)
        },
        bot: u.bot,
        presence: if is_me { "online".into() } else { "online".into() },
        joined: "2017".into(),
    }
}

pub(crate) fn app_member(m: &model::Member) -> Option<AppUser> {
    m.user.as_ref().map(|u| {
        let mut au = app_user(u, u.username == "retro");
        if m.joined_at.len() >= 10 {
            au.joined = m.joined_at[..10].to_string();
        }
        au
    })
}

pub(crate) fn app_channel(c: &model::Channel) -> AppChannel {
    AppChannel {
        id: c.id.to_string(),
        name: c.name.clone().unwrap_or_else(|| "unknown".into()),
        kind: c.kind,
        topic: c.topic.clone().unwrap_or_default(),
        unread: false,
    }
}

pub(crate) fn app_message(m: &model::Message) -> AppMessage {
    AppMessage {
        id: m.id.to_string(),
        channel_id: m.channel_id.to_string(),
        author_id: m.author.id.to_string(),
        author: m.author.username.clone(),
        color: if m.author.username == "retro" {
            DARK.blurple
        } else {
            color_for(&m.author.username, m.author.bot)
        },
        timestamp12: fmt_time12(&m.timestamp),
        timestamp24: fmt_time24(&m.timestamp),
        minutes: minutes_of(&m.timestamp),
        reactions: m
            .reactions
            .iter()
            .map(|r| (r.emoji.name.clone(), r.count.max(0) as u32))
            .collect(),
        content: m.content.clone(),
        pinned: m.pinned,
    }
}

pub(crate) fn dm_from_model(c: &model::Channel) -> Option<AppDm> {
    let r = c.recipients.as_ref()?.first()?.clone();
    Some(AppDm {
        channel: app_channel(c),
        recipient: app_user(&r, false),
    })
}

// ---------------------------------------------------------------------------
// Text field model
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FieldId {
    Composer,
    Search,
    ModalInput,
    Email,
    Password,
}

impl FieldId {
    pub fn id_str(self) -> &'static str {
        match self {
            FieldId::Composer => "field-composer",
            FieldId::Search => "field-search",
            FieldId::ModalInput => "field-modal",
            FieldId::Email => "field-email",
            FieldId::Password => "field-password",
        }
    }
}

pub(crate) struct TextField {
    pub text: String,
    pub cursor: usize,
    pub multiline: bool,
    pub password: bool,
    pub select_all: bool,
}

impl TextField {
    pub fn new(multiline: bool, password: bool) -> Self {
        TextField { text: String::new(), cursor: 0, multiline, password, select_all: false }
    }

    pub fn with_text(s: &str, multiline: bool) -> Self {
        TextField {
            text: s.to_string(),
            cursor: s.len(),
            multiline,
            password: false,
            select_all: false,
        }
    }

    fn prev_boundary(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        let mut p = pos - 1;
        while p > 0 && !self.text.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    fn next_boundary(&self, pos: usize) -> usize {
        let mut p = (pos + 1).min(self.text.len());
        while p < self.text.len() && !self.text.is_char_boundary(p) {
            p += 1;
        }
        p
    }

    pub fn insert_str(&mut self, s: &str) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
        }
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    pub fn backspace(&mut self) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return;
        }
        if self.cursor > 0 {
            let prev = self.prev_boundary(self.cursor);
            self.text.replace_range(prev..self.cursor, "");
            self.cursor = prev;
        }
    }

    pub fn delete(&mut self) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return;
        }
        if self.cursor < self.text.len() {
            let next = self.next_boundary(self.cursor);
            self.text.replace_range(self.cursor..next, "");
        }
    }

    /// Text with a visual caret bar at the cursor.
    pub fn display(&self, focused: bool) -> String {
        if self.password {
            return "•".repeat(self.text.chars().count());
        }
        if !focused {
            return self.text.clone();
        }
        if self.select_all {
            return self.text.clone();
        }
        let c = self.cursor.min(self.text.len());
        format!("{}│{}", &self.text[..c], &self.text[c..])
    }
}

pub(crate) enum KeyOutcome {
    None,
    Submit,
    Escape,
}

pub(crate) fn edit_field_key(field: &mut TextField, ev: &KeyDownEvent, cx: &mut Context<RetroApp>) -> KeyOutcome {
    let ks = &ev.keystroke;
    let ctrl = ks.modifiers.control || ks.modifiers.platform;
    if ctrl {
        match ks.key.as_str() {
            "a" => {
                field.select_all = true;
                return KeyOutcome::None;
            }
            "c" => {
                cx.write_to_clipboard(ClipboardItem::new_string(field.text.clone()));
                return KeyOutcome::None;
            }
            "x" => {
                cx.write_to_clipboard(ClipboardItem::new_string(field.text.clone()));
                field.text.clear();
                field.cursor = 0;
                field.select_all = false;
                return KeyOutcome::None;
            }
            "v" => {
                if let Some(t) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let t = if field.multiline { t } else { t.replace('\n', " ").replace('\r', "") };
                    field.insert_str(&t);
                }
                return KeyOutcome::None;
            }
            _ => {}
        }
    }
    match ks.key.as_str() {
        "enter" => {
            if field.multiline && ks.modifiers.shift {
                field.insert_str("\n");
                return KeyOutcome::None;
            }
            return KeyOutcome::Submit;
        }
        "escape" => return KeyOutcome::Escape,
        "backspace" => {
            field.backspace();
            return KeyOutcome::None;
        }
        "delete" => {
            field.delete();
            return KeyOutcome::None;
        }
        "left" => {
            field.select_all = false;
            if field.cursor > 0 {
                field.cursor = field.prev_boundary(field.cursor);
            }
            return KeyOutcome::None;
        }
        "right" => {
            field.select_all = false;
            if field.cursor < field.text.len() {
                field.cursor = field.next_boundary(field.cursor);
            }
            return KeyOutcome::None;
        }
        "home" => {
            field.select_all = false;
            field.cursor = 0;
            return KeyOutcome::None;
        }
        "end" => {
            field.select_all = false;
            field.cursor = field.text.len();
            return KeyOutcome::None;
        }
        _ => {}
    }
    if !ks.modifiers.alt && !ks.modifiers.control {
        if let Some(ch) = &ks.key_char {
            if ch == "\r" || ch == "\n" {
                if field.multiline {
                    field.insert_str("\n");
                }
            } else if ch != "\t" {
                field.insert_str(ch);
            }
        }
    }
    KeyOutcome::None
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct VoiceJoin {
    pub guild_id: String,
    pub channel_id: String,
    pub name: String,
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Clone)]
pub(crate) enum ModalKind {
    CreateServer,
    CreateChannel,
    Invite,
    RenameGuild,
    Settings,
    Profile(AppUser),
}

impl ModalKind {
    pub fn needs_input(&self) -> bool {
        matches!(self, ModalKind::CreateServer | ModalKind::CreateChannel | ModalKind::RenameGuild)
    }

    pub fn title(&self) -> String {
        match self {
            ModalKind::CreateServer => "Create Your Server".into(),
            ModalKind::CreateChannel => "Create Channel".into(),
            ModalKind::Invite => "Invite People".into(),
            ModalKind::RenameGuild => "Server Settings".into(),
            ModalKind::Settings => "User Settings".into(),
            ModalKind::Profile(u) => format!("{}'s Profile", u.name),
        }
    }
}

pub(crate) enum BackendEvent {
    Connected,
    Disconnected(String),
    Dispatch(GatewayPayload),
}

pub(crate) struct RetroApp {
    pub rest: Option<RestClient>,
    pub tx: Sender<BackendEvent>,
    pub status: String,
    pub online: bool,
    pub logged_in: bool,
    pub token: Option<String>,

    pub login_email: TextField,
    pub login_password: TextField,
    pub login_focus: usize,
    pub login_error: String,
    pub login_email_focus: FocusHandle,
    pub login_password_focus: FocusHandle,

    pub composer: TextField,
    pub composer_focus: FocusHandle,
    pub search: TextField,
    pub search_focus: FocusHandle,
    pub modal_input: TextField,
    pub modal_focus: FocusHandle,
    pub focused_field: FieldId,

    pub scroll: ScrollHandle,
    pub me: AppUser,
    pub guilds: Vec<AppGuild>,
    pub active_guild: usize,
    pub active_channel: usize,
    pub dms: Vec<AppDm>,
    pub home: bool,
    pub active_dm: usize,
    pub new_marker: Option<String>,
    pub messages: Vec<AppMessage>,
    pub presences: HashMap<String, String>,

    pub voice_members: HashMap<String, HashMap<String, (bool, bool)>>,
    pub voice: Option<VoiceJoin>,
    pub cmd_tx: std::sync::mpsc::Sender<GatewayPayload>,
    pub cmd_rx: Arc<Mutex<std::sync::mpsc::Receiver<GatewayPayload>>>,
    pub session_id: String,
    pub voice_engine: Option<ds_voice::VoiceHandle>,
    pub gen: u64,
    pub gen_shared: Arc<std::sync::atomic::AtomicU64>,

    pub compact: bool,
    pub time24: bool,
    pub emoji_open: bool,
    pub pins_open: bool,
    pub search_results: Option<Vec<AppMessage>>,
    pub guild_menu_open: bool,
    pub modal: Option<ModalKind>,

    pub editing_id: Option<String>,
    pub typing: Option<(String, Instant)>,
    pub last_typing_sent: Option<Instant>,
}

fn session_path() -> std::path::PathBuf {
    let base = std::env::var("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default());
    base.join("discord2017").join("session.txt")
}

fn load_session() -> Option<(String, String)> {
    let text = std::fs::read_to_string(session_path()).ok()?;
    let mut lines = text.lines();
    let token = lines.next()?.trim().to_string();
    let email = lines.next().unwrap_or("").trim().to_string();
    if token.is_empty() { None } else { Some((token, email)) }
}

fn save_session(token: &str, email: &str) {
    let path = session_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("{token}\n{email}\n"));
}

fn clear_session() {
    let _ = std::fs::remove_file(session_path());
}

impl RetroApp {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<BackendEvent>();
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<GatewayPayload>();
        let cmd_rx = Arc::new(Mutex::new(cmd_rx));
        let rx = Arc::new(Mutex::new(rx));
        let saved = load_session();
        let (email, pass) = match &saved {
            Some((_, e)) if !e.is_empty() => (e.clone(), String::new()),
            _ => ("retro@discord2017.local".into(), "hunter2".into()),
        };
        let mut app = RetroApp {
            rest: None,
            tx,
            status: "logged out".into(),
            online: false,
            logged_in: false,
            token: None,
            login_email: TextField::with_text(&email, false),
            login_password: {
                let mut f = TextField::with_text(&pass, false);
                f.password = true;
                f
            },
            login_focus: 1,
            login_error: String::new(),
            login_email_focus: cx.focus_handle(),
            login_password_focus: cx.focus_handle(),
            composer: TextField::new(true, false),
            composer_focus: cx.focus_handle(),
            search: TextField::new(false, false),
            search_focus: cx.focus_handle(),
            modal_input: TextField::new(false, false),
            modal_focus: cx.focus_handle(),
            focused_field: FieldId::Email,
            scroll: ScrollHandle::new(),
            me: AppUser {
                id: "150000000000000001".into(),
                name: "retro".into(),
                discriminator: "0001".into(),
                color: DARK.blurple,
                bot: false,
                presence: "online".into(),
                joined: "2017".into(),
            },
            guilds: Vec::new(),
            active_guild: 0,
            active_channel: 0,
            dms: Vec::new(),
            home: false,
            active_dm: 0,
            new_marker: None,
            messages: Vec::new(),
            presences: HashMap::new(),
            voice_members: HashMap::new(),
            voice: None,
            cmd_tx,
            cmd_rx,
            session_id: String::new(),
            voice_engine: None,
            gen: 1,
            gen_shared: Arc::new(std::sync::atomic::AtomicU64::new(1)),
            compact: false,
            time24: false,
            emoji_open: false,
            pins_open: false,
            search_results: None,
            guild_menu_open: false,
            modal: None,
            editing_id: None,
            typing: None,
            last_typing_sent: None,
        };
        app.setup_pump(cx, rx);
        if let Some((token, email)) = saved {
            let rest = RestClient::with_token(ds_core::rest::LOCAL_API_BASE, token.clone());
            if rest.me().is_ok() {
                app.login_email = TextField::with_text(&email, false);
                app.start_session(rest, token, cx);
            }
        }
        app
    }

    fn setup_pump(&self, cx: &mut Context<Self>, rx: Arc<Mutex<Receiver<BackendEvent>>>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            let events: Vec<BackendEvent> = {
                let guard = rx.lock().unwrap();
                let mut v = Vec::new();
                while let Ok(ev) = guard.try_recv() {
                    v.push(ev);
                }
                v
            };
            if this
                .update(cx, |this, cx| {
                    let mut changed = this.handle_events(events);
                    changed = this.poll_voice() || changed;
                    if changed || this.tick_typing() {
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
    }

    // --- fields / focus ---
    pub(crate) fn focus_for(&self, f: FieldId) -> FocusHandle {
        match f {
            FieldId::Composer => self.composer_focus.clone(),
            FieldId::Search => self.search_focus.clone(),
            FieldId::ModalInput => self.modal_focus.clone(),
            FieldId::Email => self.login_email_focus.clone(),
            FieldId::Password => self.login_password_focus.clone(),
        }
    }

    pub(crate) fn field(&self, f: FieldId) -> &TextField {
        match f {
            FieldId::Composer => &self.composer,
            FieldId::Search => &self.search,
            FieldId::ModalInput => &self.modal_input,
            FieldId::Email => &self.login_email,
            FieldId::Password => &self.login_password,
        }
    }

    pub(crate) fn field_mut(&mut self, f: FieldId) -> &mut TextField {
        match f {
            FieldId::Composer => &mut self.composer,
            FieldId::Search => &mut self.search,
            FieldId::ModalInput => &mut self.modal_input,
            FieldId::Email => &mut self.login_email,
            FieldId::Password => &mut self.login_password,
        }
    }

    pub(crate) fn focus_field(&mut self, f: FieldId, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_field = f;
        if f == FieldId::Email {
            self.login_focus = 0;
        } else if f == FieldId::Password {
            self.login_focus = 1;
        }
        let fh = self.focus_for(f);
        window.focus(&fh, cx);
        cx.notify();
    }

    pub(crate) fn on_field_key(&mut self, fid: FieldId, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_field = fid;
        // Login: Tab switches between email and password
        if (fid == FieldId::Email || fid == FieldId::Password) && ev.keystroke.key == "tab" {
            let next = if fid == FieldId::Email { FieldId::Password } else { FieldId::Email };
            self.focus_field(next, window, cx);
            return;
        }
        let outcome = edit_field_key(self.field_mut(fid), ev, cx);
        match outcome {
            KeyOutcome::Submit => match fid {
                FieldId::Composer => self.send_composer(cx),
                FieldId::Search => self.run_search(cx),
                FieldId::ModalInput => self.run_modal_primary(cx),
                FieldId::Email | FieldId::Password => self.login_submit(cx),
            },
            KeyOutcome::Escape => match fid {
                FieldId::Composer => {
                    self.editing_id = None;
                    self.composer.clear_field();
                    self.emoji_open = false;
                    cx.notify();
                }
                FieldId::Search => {
                    self.search.clear_field();
                    self.search_results = None;
                    cx.notify();
                }
                _ => {
                    self.modal = None;
                    cx.notify();
                }
            },
            KeyOutcome::None => {
                if fid == FieldId::Composer {
                    self.ping_typing();
                }
                cx.notify();
            }
        }
    }

    // --- session ---
    pub(crate) fn start_session(&mut self, rest: RestClient, token: String, cx: &mut Context<Self>) {
        self.rest = Some(rest.clone());
        if let Ok(user) = rest.me() {
            self.me = app_user(&user, true);
        }
        self.reload_guilds_and_dms();
        self.active_guild = 0;
        self.active_channel = 0;
        self.active_dm = 0;
        self.home = false;
        self.new_marker = None;
        self.typing = None;
        self.editing_id = None;
        self.modal = None;
        self.composer.clear_field();
        self.token = Some(token.clone());
        self.online = true;
        self.logged_in = true;
        self.status = "connecting gateway...".into();
        self.load_active_messages();
        self.apply_presences();
        if let Some(old) = self.voice_engine.take() {
            old.stop();
        }
        self.voice = None;
        self.gen += 1;
        let my_gen = self.gen;
        self.gen_shared.store(my_gen, std::sync::atomic::Ordering::SeqCst);
        match rest.gateway() {
            Ok(info) => spawn_gateway_thread(
                info.url,
                token,
                self.tx.clone(),
                self.cmd_rx.clone(),
                self.gen_shared.clone(),
                my_gen,
            ),
            Err(e) => self.status = format!("gateway discovery failed: {e}"),
        }
        cx.notify();
    }

    fn reload_guilds_and_dms(&mut self) {
        let Some(rest) = self.rest.clone() else { return };
        let mut loaded = Vec::new();
        if let Ok(summaries) = rest.my_guilds() {
            for gs in summaries {
                let gid = gs.id.to_string();
                let channels = rest
                    .guild_channels(&gid)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| c.kind != channel_type::GUILD_CATEGORY)
                    .map(|c| app_channel(&c))
                    .collect::<Vec<_>>();
                let members = rest
                    .guild_members(&gid)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(app_member)
                    .collect::<Vec<_>>();
                loaded.push(AppGuild { id: gid, name: gs.name, channels, members });
            }
        }
        self.guilds = loaded;
        self.dms = rest
            .dm_channels()
            .unwrap_or_default()
            .iter()
            .filter_map(dm_from_model)
            .collect();
    }

    pub(crate) fn login_submit(&mut self, cx: &mut Context<Self>) {
        self.login_error.clear();
        let email = self.login_email.text.trim().to_string();
        let password = self.login_password.text.clone();
        let mut rest = RestClient::new(ds_core::rest::LOCAL_API_BASE);
        match rest.login(&email, &password) {
            Ok(resp) => {
                save_session(&resp.token, &email);
                self.start_session(rest, resp.token, cx);
            }
            Err(e) => {
                self.login_error = format!("Login failed: {e}");
                cx.notify();
            }
        }
    }

    pub(crate) fn logout(&mut self, cx: &mut Context<Self>) {
        clear_session();
        self.logged_in = false;
        self.rest = None;
        self.token = None;
        self.online = false;
        self.guilds.clear();
        self.dms.clear();
        self.messages.clear();
        if let Some(old) = self.voice_engine.take() {
            old.stop();
        }
        self.voice = None;
        self.gen += 1;
        self.gen_shared.store(self.gen, std::sync::atomic::Ordering::SeqCst);
        self.modal = None;
        self.composer.clear_field();
        self.editing_id = None;
        self.typing = None;
        self.status = "logged out".into();
        self.login_password = TextField::new(false, true);
        self.login_password.text.clear();
        self.focused_field = FieldId::Password;
        cx.notify();
    }

    // --- navigation ---
    pub(crate) fn active_channel(&self) -> Option<AppChannel> {
        if self.home {
            return self.dms.get(self.active_dm).map(|d| d.channel.clone());
        }
        self.guilds.get(self.active_guild)?.channels.get(self.active_channel).cloned()
    }

    pub(crate) fn load_active_messages(&mut self) {
        self.search_results = None;
        self.pins_open = false;
        self.emoji_open = false;
        self.editing_id = None;
        self.composer.clear_field();
        let Some(ch) = self.active_channel() else {
            self.messages.clear();
            return;
        };
        if let Some(rest) = &self.rest {
            if let Ok(mut list) = rest.messages(&ch.id, 100) {
                list.reverse();
                self.messages = list.iter().map(app_message).collect();
                self.scroll.scroll_to_bottom();
                return;
            }
        }
        self.messages.clear();
        self.scroll.scroll_to_bottom();
    }

    pub(crate) fn select_channel(&mut self, gi: usize, ci: usize, cx: &mut Context<Self>) {
        self.guild_menu_open = false;
        if !self.home && self.active_guild == gi && self.active_channel == ci {
            cx.notify();
            return;
        }
        self.home = false;
        if let Some(c) = self.guilds.get_mut(gi).and_then(|g| g.channels.get_mut(ci)) {
            c.unread = false;
        }
        self.active_guild = gi;
        self.active_channel = ci;
        self.load_active_messages();
        cx.notify();
    }

    pub(crate) fn select_guild(&mut self, gi: usize, cx: &mut Context<Self>) {
        if gi >= self.guilds.len() {
            return;
        }
        self.guild_menu_open = false;
        if self.home || self.active_guild != gi {
            self.home = false;
            self.active_guild = gi;
            self.active_channel = self
                .guilds
                .get(gi)
                .and_then(|g| g.channels.iter().position(|c| c.kind == channel_type::GUILD_TEXT))
                .unwrap_or(0);
            self.load_active_messages();
        }
        cx.notify();
    }

    pub(crate) fn select_home(&mut self, cx: &mut Context<Self>) {
        self.guild_menu_open = false;
        if !self.home {
            self.home = true;
            self.active_dm = 0;
            self.load_active_messages();
        }
        cx.notify();
    }

    pub(crate) fn select_dm(&mut self, di: usize, cx: &mut Context<Self>) {
        if di >= self.dms.len() {
            return;
        }
        self.guild_menu_open = false;
        if !self.home || self.active_dm != di {
            self.home = true;
            self.active_dm = di;
            self.load_active_messages();
        }
        cx.notify();
    }

    // --- messages ---
    pub(crate) fn send_composer(&mut self, cx: &mut Context<Self>) {
        let content = self.composer.text.trim().to_string();
        if content.is_empty() {
            return;
        }
        let Some(ch) = self.active_channel() else { return };
        if let Some(rest) = &self.rest {
            if let Some(edit_id) = self.editing_id.clone() {
                match rest.edit_message(&ch.id, &edit_id, &content) {
                    Ok(m) => {
                        if let Some(existing) = self.messages.iter_mut().find(|x| x.id == m.id.to_string()) {
                            existing.content = m.content.clone();
                        }
                        self.editing_id = None;
                        self.composer.clear_field();
                        self.status = format!("edited message {edit_id}");
                    }
                    Err(e) => self.status = format!("edit failed: {e}"),
                }
                cx.notify();
                return;
            }
            match rest.send_message(&ch.id, &content) {
                Ok(m) => {
                    self.composer.clear_field();
                    self.status = format!("sent message {}", m.id);
                    if !self.messages.iter().any(|x| x.id == m.id.to_string()) {
                        if self.new_marker.is_none() {
                            self.new_marker = Some(m.id.to_string());
                        }
                        self.messages.push(app_message(&m));
                        self.scroll.scroll_to_bottom();
                    }
                }
                Err(e) => self.status = format!("send failed: {e}"),
            }
        }
        cx.notify();
    }

    pub(crate) fn edit_message_action(&mut self, msg: &AppMessage, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_id = Some(msg.id.clone());
        self.composer = TextField::with_text(&msg.content, true);
        self.focus_field(FieldId::Composer, window, cx);
        cx.notify();
    }

    pub(crate) fn delete_message_action(&mut self, message_id: &str, cx: &mut Context<Self>) {
        if let (Some(rest), Some(ch)) = (self.rest.clone(), self.active_channel()) {
            if rest.delete_message(&ch.id, message_id).is_ok() {
                self.messages.retain(|m| m.id != message_id);
                if self.editing_id.as_deref() == Some(message_id) {
                    self.editing_id = None;
                    self.composer.clear_field();
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn react_action(&mut self, message_id: &str, emoji: &str, cx: &mut Context<Self>) {
        if let (Some(rest), Some(ch)) = (self.rest.clone(), self.active_channel()) {
            let _ = rest.add_reaction(&ch.id, message_id, emoji);
        }
        cx.notify();
    }

    pub(crate) fn pin_action(&mut self, message_id: &str, pin: bool, cx: &mut Context<Self>) {
        if let (Some(rest), Some(ch)) = (self.rest.clone(), self.active_channel()) {
            let _ = rest.pin_message(&ch.id, message_id, pin);
        }
        if let Some(m) = self.messages.iter_mut().find(|x| x.id == message_id) {
            m.pinned = pin;
        }
        cx.notify();
    }

    pub(crate) fn insert_emoji(&mut self, emoji: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.insert_str(emoji);
        self.emoji_open = false;
        self.focus_field(FieldId::Composer, window, cx);
        cx.notify();
    }

    fn ping_typing(&mut self) {
        let Some(ch) = self.active_channel() else { return };
        let now = Instant::now();
        if self.last_typing_sent.map_or(true, |t| now.duration_since(t) >= Duration::from_secs(4)) {
            if let Some(rest) = &self.rest {
                let _ = rest.typing(&ch.id);
                self.last_typing_sent = Some(now);
            }
        }
    }

    pub(crate) fn run_search(&mut self, cx: &mut Context<Self>) {
        let q = self.search.text.trim().to_string();
        if q.is_empty() {
            self.search_results = None;
            cx.notify();
            return;
        }
        if let (Some(rest), Some(ch)) = (self.rest.clone(), self.active_channel()) {
            match rest.search_messages(&ch.id, &q) {
                Ok(list) => {
                    self.search_results = Some(list.iter().map(app_message).collect());
                    self.status = format!("search: {} results", self.search_results.as_ref().map(|v| v.len()).unwrap_or(0));
                }
                Err(e) => self.status = format!("search failed: {e}"),
            }
        }
        cx.notify();
    }

    pub(crate) fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search.clear_field();
        self.search_results = None;
        cx.notify();
    }

    // --- presence ---
    pub(crate) fn set_my_status(&mut self, status: &str, cx: &mut Context<Self>) {
        self.me.presence = status.to_string();
        self.presences.insert(self.me.id.clone(), status.to_string());
        if let Some(rest) = &self.rest {
            let _ = rest.set_status(status);
        }
        cx.notify();
    }

    pub(crate) fn cycle_status(&mut self, cx: &mut Context<Self>) {
        let next = match self.me.presence.as_str() {
            "online" => "idle",
            "idle" => "dnd",
            "dnd" => "invisible",
            _ => "online",
        };
        self.set_my_status(next, cx);
    }

    fn apply_presences(&mut self) {
        for g in &mut self.guilds {
            for m in &mut g.members {
                if let Some(p) = self.presences.get(&m.id) {
                    m.presence = p.clone();
                }
            }
        }
        for d in &mut self.dms {
            if let Some(p) = self.presences.get(&d.recipient.id) {
                d.recipient.presence = p.clone();
            }
        }
        if let Some(p) = self.presences.get(&self.me.id) {
            self.me.presence = p.clone();
        }
    }

    // --- modals ---
    pub(crate) fn open_modal(&mut self, kind: ModalKind, prefill: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.modal_input = TextField::with_text(prefill, false);
        self.modal = Some(kind);
        self.guild_menu_open = false;
        self.emoji_open = false;
        self.pins_open = false;
        self.focused_field = if self.modal.as_ref().map(|m| m.needs_input()).unwrap_or(false) {
            FieldId::ModalInput
        } else {
            self.focused_field
        };
        if self.focused_field == FieldId::ModalInput {
            let fh = self.modal_focus.clone();
            window.focus(&fh, cx);
        }
        cx.notify();
    }

    pub(crate) fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.modal = None;
        cx.notify();
    }

    pub(crate) fn run_modal_primary(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.modal.clone() else { return };
        let text = self.modal_input.text.trim().to_string();
        match kind {
            ModalKind::CreateServer => {
                if let Some(rest) = self.rest.clone() {
                    match rest.create_guild(&text) {
                        Ok(g) => {
                            self.modal = None;
                            self.upsert_guild(&g);
                            if let Some(i) = self.guilds.iter().position(|x| x.id == g.id.to_string()) {
                                self.select_guild(i, cx);
                            }
                        }
                        Err(e) => self.status = format!("create server failed: {e}"),
                    }
                }
            }
            ModalKind::CreateChannel => {
                if let Some(gid) = self.guilds.get(self.active_guild).map(|g| g.id.clone()) {
                    if let Some(rest) = self.rest.clone() {
                        match rest.create_channel(&gid, &text, channel_type::GUILD_TEXT) {
                            Ok(ch) => {
                                self.modal = None;
                                self.add_channel_to_guild(&ch);
                            }
                            Err(e) => self.status = format!("create channel failed: {e}"),
                        }
                    }
                }
            }
            ModalKind::RenameGuild => {
                if let Some(gid) = self.guilds.get(self.active_guild).map(|g| g.id.clone()) {
                    if let Some(rest) = self.rest.clone() {
                        match rest.rename_guild(&gid, &text) {
                            Ok(g) => {
                                self.modal = None;
                                if let Some(local) = self.guilds.iter_mut().find(|x| x.id == g.id.to_string()) {
                                    local.name = g.name;
                                }
                            }
                            Err(e) => self.status = format!("rename failed: {e}"),
                        }
                    }
                }
            }
            _ => {
                self.modal = None;
            }
        }
        cx.notify();
    }

    pub(crate) fn copy_invite(&mut self, cx: &mut Context<Self>) {
        let link = format!("https://discord.gg/retro-{}", self.guilds.get(self.active_guild).map(|g| g.id.clone()).unwrap_or_default());
        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
        self.status = "invite link copied to clipboard".into();
        cx.notify();
    }

    pub(crate) fn open_dm_with(&mut self, user_id: &str, cx: &mut Context<Self>) {
        if user_id == self.me.id {
            return;
        }
        if let Some(existing) = self.dms.iter().position(|d| d.recipient.id == user_id) {
            self.modal = None;
            self.select_dm(existing, cx);
            return;
        }
        if let Some(rest) = self.rest.clone() {
            if let Ok(ch) = rest.open_dm(user_id) {
                if let Some(dm) = dm_from_model(&ch) {
                    self.dms.push(dm);
                }
            }
        }
        self.modal = None;
        self.home = true;
        if let Some(idx) = self.dms.iter().position(|d| d.recipient.id == user_id) {
            self.select_dm(idx, cx);
        }
        self.apply_presences();
        cx.notify();
    }

    fn send_voice_state_op(&self, channel_id: Option<&str>, self_mute: bool, self_deaf: bool) {
        let guild_id = self.voice.as_ref().map(|v| v.guild_id.clone()).unwrap_or_else(|| {
            self.guilds.get(self.active_guild).map(|g| g.id.clone()).unwrap_or_default()
        });
        let ch_json = match channel_id {
            Some(c) => serde_json::json!(c),
            None => serde_json::Value::Null,
        };
        let payload = GatewayPayload::new(4, serde_json::json!({
            "guild_id": guild_id,
            "channel_id": ch_json,
            "self_mute": self_mute,
            "self_deaf": self_deaf,
            "self_video": false
        }));
        let _ = self.cmd_tx.send(payload);
    }

    pub(crate) fn join_voice(&mut self, gi: usize, ci: usize, cx: &mut Context<Self>) {
        let Some(ch) = self.guilds.get(gi).and_then(|g| g.channels.get(ci)).cloned() else { return };
        if ch.kind != channel_type::GUILD_VOICE {
            return;
        }
        let guild_id = self.guilds[gi].id.clone();
        // Already connected to this voice channel -> no-op.
        if self.voice.as_ref().map(|v| v.channel_id == ch.id).unwrap_or(false) {
            return;
        }
        if let Some(old) = self.voice_engine.take() {
            old.stop();
        }
        self.voice_members.entry(ch.id.clone()).or_default().insert(self.me.id.clone(), (false, false));
        self.voice = Some(VoiceJoin {
            guild_id,
            channel_id: ch.id.clone(),
            name: ch.name.clone(),
            muted: false,
            deafened: false,
        });
        // Authentic flow: gateway op 4 -> gateway replies VOICE_SERVER_UPDATE -> voice WS session.
        self.send_voice_state_op(Some(&ch.id), false, false);
        cx.notify();
    }

    pub(crate) fn toggle_voice_mute(&mut self, cx: &mut Context<Self>) {
        if let Some(v) = self.voice.as_mut() {
            v.muted = !v.muted;
            if let Some(eng) = &self.voice_engine {
                eng.set_muted(v.muted);
            }
            let ch = v.channel_id.clone();
            let m = v.muted;
            let d = v.deafened;
            if let Some(mem) = self.voice_members.get_mut(&ch) {
                mem.insert(self.me.id.clone(), (m, d));
            }
            self.send_voice_state_op(Some(&ch), m, d);
        }
        cx.notify();
    }

    pub(crate) fn toggle_voice_deafen(&mut self, cx: &mut Context<Self>) {
        if let Some(v) = self.voice.as_mut() {
            v.deafened = !v.deafened;
            if let Some(eng) = &self.voice_engine {
                eng.set_deafened(v.deafened);
            }
            let ch = v.channel_id.clone();
            let m = v.muted;
            let d = v.deafened;
            if let Some(mem) = self.voice_members.get_mut(&ch) {
                mem.insert(self.me.id.clone(), (m, d));
            }
            self.send_voice_state_op(Some(&ch), m, d);
        }
        cx.notify();
    }

    pub(crate) fn disconnect_voice(&mut self, cx: &mut Context<Self>) {
        if let Some(old) = self.voice_engine.take() {
            old.stop();
        }
        if let Some(v) = self.voice.take() {
            self.send_voice_state_op(None, false, false);
            self.voice_members.entry(v.channel_id).or_default().remove(&self.me.id);
        }
        cx.notify();
    }

    fn poll_voice(&mut self) -> bool {
        let mut changed = false;
        let mut events = Vec::new();
        if let Some(eng) = &self.voice_engine {
            events = eng.poll_events();
        }
        for ev in events {
            match ev {
                ds_voice::VoiceEvent::Connected { ssrc } => {
                    self.status = format!("voice media connected (ssrc {ssrc})");
                    changed = true;
                }
                ds_voice::VoiceEvent::Disconnected(msg) => {
                    self.status = format!("voice: {msg}");
                    changed = true;
                }
                ds_voice::VoiceEvent::PeerSpeaking { .. } => {}
            }
        }
        changed
    }

    // --- helpers ---
    fn upsert_guild(&mut self, g: &model::Guild) {
        let gid = g.id.to_string();
        if let Some(local) = self.guilds.iter_mut().find(|x| x.id == gid) {
            local.name = g.name.clone();
            return;
        }
        let channels = g
            .channels
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter(|c| c.kind != channel_type::GUILD_CATEGORY)
            .map(|c| app_channel(&c))
            .collect();
        let members = g.members.as_ref().map(|ms| ms.iter().filter_map(app_member).collect()).unwrap_or_default();
        self.guilds.push(AppGuild { id: gid, name: g.name.clone(), channels, members });
        self.apply_presences();
    }

    fn add_channel_to_guild(&mut self, ch: &model::Channel) {
        let Some(gid) = &ch.guild_id else { return };
        let gid_s = gid.to_string();
        if let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid_s) {
            let c = app_channel(ch);
            if !g.channels.iter().any(|x| x.id == c.id) {
                g.channels.push(c);
            }
        }
    }

    fn mark_unread(&mut self, channel_id: &str) {
        for (gi, g) in self.guilds.iter_mut().enumerate() {
            for (ci, c) in g.channels.iter_mut().enumerate() {
                if !self.home && gi == self.active_guild && ci == self.active_channel {
                    continue;
                }
                if c.id == channel_id {
                    c.unread = true;
                }
            }
        }
    }

    fn tick_typing(&mut self) -> bool {
        if let Some((_, at)) = &self.typing {
            if at.elapsed() > Duration::from_secs(8) {
                self.typing = None;
                return true;
            }
        }
        false
    }

    pub(crate) fn typing_text(&self) -> Option<String> {
        let (uid, at) = self.typing.as_ref()?;
        if at.elapsed() > Duration::from_secs(8) {
            return None;
        }
        let name = self
            .guilds
            .iter()
            .flat_map(|g| g.members.iter())
            .chain(self.dms.iter().map(|d| &d.recipient))
            .find(|u| &u.id == uid)
            .map(|u| u.name.clone())
            .unwrap_or_else(|| "someone".into());
        Some(format!("{name} is typing..."))
    }

    fn handle_events(&mut self, events: Vec<BackendEvent>) -> bool {
        if !self.logged_in {
            return false;
        }
        let mut changed = false;
        let active_id = self.active_channel().map(|c| c.id).unwrap_or_default();
        for ev in events {
            match ev {
                BackendEvent::Connected => {
                    self.status = "gateway connected (v6)".into();
                    changed = true;
                }
                BackendEvent::Disconnected(e) => {
                    self.status = format!("gateway retry: {e}");
                    changed = true;
                }
                BackendEvent::Dispatch(p) => {
                    if p.op == opcode::RECONNECT {
                        continue;
                    }
                    let event = p.t.as_deref().unwrap_or("");
                    let d = p.d.unwrap_or_default();
                    match event {
                        "READY" => {
                            if let Some(sid) = d.get("session_id").and_then(|v| v.as_str()) {
                                self.session_id = sid.to_string();
                            }
                            if let Some(list) = d.get("presences").and_then(|v| v.as_array()) {
                                for p in list {
                                    if let (Some(id), Some(st)) = (
                                        p.get("user").and_then(|u| u.get("id")).and_then(|i| i.as_str()),
                                        p.get("status").and_then(|s| s.as_str()),
                                    ) {
                                        self.presences.insert(id.to_string(), st.to_string());
                                    }
                                }
                                self.apply_presences();
                                changed = true;
                            }
                        }
                        "PRESENCE_UPDATE" => {
                            if let (Some(id), Some(st)) = (
                                d.get("user").and_then(|u| u.get("id")).and_then(|i| i.as_str()),
                                d.get("status").and_then(|s| s.as_str()),
                            ) {
                                self.presences.insert(id.to_string(), st.to_string());
                                self.apply_presences();
                                changed = true;
                            }
                        }
                        "GUILD_CREATE" => {
                            if let Ok(g) = serde_json::from_value::<model::Guild>(d) {
                                self.upsert_guild(&g);
                                changed = true;
                            }
                        }
                        "GUILD_UPDATE" => {
                            if let Ok(g) = serde_json::from_value::<model::Guild>(d) {
                                if let Some(local) = self.guilds.iter_mut().find(|x| x.id == g.id.to_string()) {
                                    local.name = g.name;
                                }
                                changed = true;
                            }
                        }
                        "VOICE_SERVER_UPDATE" => {
                            if self.voice.is_some() {
                                let endpoint = d.get("endpoint").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let token = d.get("token").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let guild_id = d.get("guild_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                if !endpoint.is_empty() && !token.is_empty() {
                                    if let Some(old) = self.voice_engine.take() {
                                        old.stop();
                                    }
                                    let sid = if self.session_id.is_empty() { "local".to_string() } else { self.session_id.clone() };
                                    self.voice_engine = Some(ds_voice::VoiceHandle::start(ds_voice::VoiceConfig {
                                        endpoint,
                                        token,
                                        guild_id,
                                        user_id: self.me.id.clone(),
                                        session_id: sid,
                                        test_tone: false,
                                    }));
                                    self.status = "starting voice media...".into();
                                    changed = true;
                                }
                            }
                        }
                        "CHANNEL_CREATE" => {
                            if let Ok(ch) = serde_json::from_value::<model::Channel>(d) {
                                self.add_channel_to_guild(&ch);
                                changed = true;
                            }
                        }
                        "VOICE_STATE_UPDATE" => {
                            let uid = d.get("user_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let ch_id = d.get("channel_id").and_then(|v| v.as_str()).map(|s| s.to_string());
                            let sm = d.get("self_mute").and_then(|v| v.as_bool()).unwrap_or(false);
                            let sd = d.get("self_deaf").and_then(|v| v.as_bool()).unwrap_or(false);
                            for m in self.voice_members.values_mut() {
                                m.remove(&uid);
                            }
                            if let Some(cid) = ch_id {
                                self.voice_members.entry(cid).or_default().insert(uid, (sm, sd));
                            }
                            changed = true;
                        }
                        "MESSAGE_CREATE" => {
                            if let Ok(m) = serde_json::from_value::<model::Message>(d) {
                                let am = app_message(&m);
                                let cid = m.channel_id.to_string();
                                if cid == active_id {
                                    if let Some(existing) = self.messages.iter_mut().find(|x| x.id == am.id) {
                                        *existing = am;
                                    } else {
                                        if self.new_marker.is_none() {
                                            self.new_marker = Some(am.id.clone());
                                        }
                                        self.messages.push(am);
                                        self.scroll.scroll_to_bottom();
                                    }
                                } else {
                                    self.mark_unread(&cid);
                                }
                                changed = true;
                            }
                        }
                        "MESSAGE_UPDATE" => {
                            if let Ok(m) = serde_json::from_value::<model::Message>(d) {
                                let am = app_message(&m);
                                if let Some(existing) = self.messages.iter_mut().find(|x| x.id == am.id) {
                                    *existing = am;
                                }
                                changed = true;
                            }
                        }
                        "MESSAGE_DELETE" => {
                            if let Some(id) = d.get("id").and_then(|v| v.as_str()) {
                                self.messages.retain(|m| m.id != id);
                                changed = true;
                            }
                        }
                        "MESSAGE_REACTION_ADD" => {
                            if let (Some(mid), Some(name)) = (
                                d.get("message_id").and_then(|v| v.as_str()),
                                d.get("emoji").and_then(|e| e.get("name")).and_then(|n| n.as_str()),
                            ) {
                                if let Some(m) = self.messages.iter_mut().find(|x| x.id == mid) {
                                    if let Some(r) = m.reactions.iter_mut().find(|(n, _)| n == name) {
                                        r.1 += 1;
                                    } else {
                                        m.reactions.push((name.to_string(), 1));
                                    }
                                    changed = true;
                                }
                            }
                        }
                        "TYPING_START" => {
                            if let (Some(uid), Some(cid)) = (
                                d.get("user_id").and_then(|v| v.as_str()),
                                d.get("channel_id").and_then(|v| v.as_str()),
                            ) {
                                if cid == active_id && uid != self.me.id {
                                    self.typing = Some((uid.to_string(), Instant::now()));
                                    changed = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        changed
    }
}

impl TextField {
    fn clear_field(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.select_all = false;
    }
}

fn spawn_gateway_thread(
    gw_url: String,
    token: String,
    tx: Sender<BackendEvent>,
    cmd_rx: Arc<Mutex<std::sync::mpsc::Receiver<GatewayPayload>>>,
    gen_shared: Arc<std::sync::atomic::AtomicU64>,
    my_gen: u64,
) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                let _ = tx.send(BackendEvent::Disconnected(format!("tokio runtime: {e}")));
                return;
            }
        };
        rt.block_on(async move {
            loop {
                if gen_shared.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                    return;
                }
                let mut cfg = SessionConfig::new(gw_url.clone(), token.clone());
                cfg.encoding = GatewayEncoding::Json;
                cfg.compress = false;
                match GatewaySession::connect(cfg).await {
                    Ok(mut sess) => {
                        sess.set_command_receiver(cmd_rx.clone());
                        let _ = tx.send(BackendEvent::Connected);
                        loop {
                            if gen_shared.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                                let _ = sess.close().await;
                                return;
                            }
                            match sess.next_event().await {
                                Ok(ev) => {
                                    if tx.send(BackendEvent::Dispatch(ev)).is_err() {
                                        return;
                                    }
                                }
                                Err(e) => {
                                    let _ = tx.send(BackendEvent::Disconnected(e.to_string()));
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(BackendEvent::Disconnected(e.to_string()));
                    }
                }
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        });
    });
}

impl gpui::Render for RetroApp {
    fn render(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        ui::render_root(self, cx)
    }
}

fn main() {
    application().run(|cx: &mut App| {
        let (w, h, display_id) = match cx.primary_display() {
            Some(d) => {
                let vis = d.visible_bounds();
                let avail_w = f32::from(vis.size.width);
                let avail_h = f32::from(vis.size.height);
                let w = (avail_w - 24.0).clamp(640.0, 1280.0);
                let h = (avail_h - 64.0).clamp(420.0, 720.0);
                (w, h, Some(d.id()))
            }
            None => (1280.0, 720.0, None),
        };
        let bounds = Bounds::centered(display_id, size(px(w), px(h)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(940.0_f32.min(w)), px(500.0_f32.min(h)))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Discord 2017".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(RetroApp::new),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
