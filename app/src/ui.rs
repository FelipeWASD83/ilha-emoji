//! The one screen: the state, the two previews (the emoji Windows draws now, and the font Apply would install), the
//! buttons and the Twemoji credit. Painting is a plain function of the state; it runs again only when something
//! changes (a click, the mouse over another button, an answer from a worker thread).

use crate::atlas;
use crate::elevate::{self, Action, Done};
use crate::fontinfo::{self, MemFont};
use crate::gfx::{pal, Face, Gfx, Icon, Surface, C, R, T};
use crate::i18n::{t, Lang, K};
use crate::settings::{self, Settings};
use crate::system::{self, Env, Kind, Status};
use std::path::PathBuf;
use std::sync::Mutex;

pub const TWEMOJI_URL: &str = "https://github.com/jdecked/twemoji";
pub const LICENSE_URL: &str = "https://creativecommons.org/licenses/by/4.0/";
pub const TITLE_H: f32 = 44.0;

pub const BIG: &[&str] = &["😂", "❤️", "👍🏽", "🔥", "🥹", "🇧🇷"];
pub const GRID: &[&str] = &[
    "😀", "😃", "😁", "😅", "🤣", "😊", "😇", "🙂", "😉", "😍", "🥰", "😘", "😋", "😜", "🤪", "🤨", "🧐", "🤓", "😎", "🥳", "😏",
    "😒", "😢", "😭", "😤", "😡", "🤯", "😳", "🥶", "😱", "🤔", "🤫", "🫠", "🫡", "🫣", "😴", "🤤", "😷", "🤠", "🤡", "👻", "💀",
    "👽", "🤖", "😺", "🙈", "💩", "🫩", "👋🏻", "👌🏼", "✌️", "🤞🏾", "🤙🏿", "👏", "🙏🏽", "💪🏻", "🫶🏼", "🤝", "👀", "🧠", "👶🏽",
    "👩‍💻", "👨🏾‍🍳", "🧑‍🚀", "🧙‍♀️", "🧜🏻‍♂️", "💃🏽", "🏃‍♀️", "👨‍👩‍👧‍👦", "👩🏻‍❤️‍👨🏿", "🐶", "🐱", "🦊", "🐼", "🐸", "🐵", "🦄",
    "🐝", "🦋", "🐢", "🐙", "🐳", "🐦‍🔥", "🌵", "🌸", "🌻", "🍀", "🍁", "🪾", "🌈", "☀️", "⭐", "⚡", "❄️", "🌊", "🍕", "🍔", "🌮",
    "🍣", "🍩", "🍰", "🍋‍🟩", "☕", "🍺", "🍷", "⚽", "🏀", "🎮", "🎧", "🎸", "🪉", "🚀", "🚗", "✈️", "🏠", "⏰", "💡", "📱",
    "💻", "🎁", "🎉", "💯", "✅", "❌", "⚠️", "♻️", "🫆", "🏳️‍🌈", "🏳️‍⚧️", "🏴‍☠️", "🇵🇹", "🇺🇸", "🇯🇵", "🇦🇷", "🇺🇦", "#️⃣",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Min,
    Max,
    Close,
    Lang(Lang),
    Apply,
    Revert,
    Import,
    UseTwemoji,
    Twemoji,
    License,
    Update,
}

/// What the window has to do after a click, outside the app's borrow (dialogs run their own message loop).
pub enum Effect {
    Minimize,
    ToggleMax,
    Close,
    Import,
    Open(&'static str),
}

pub enum Msg {
    Action(bool, Done),
    Checked(Result<crate::update::Available, String>),
    Downloaded(Result<PathBuf, String>),
    Atlas(Option<atlas::Pictures>),
}

pub static INBOX: Mutex<Vec<Msg>> = Mutex::new(Vec::new());

#[derive(Clone, PartialEq)]
enum Upd {
    Idle,
    Checking,
    UpToDate,
    Newer(String),
    Downloading,
    Saved,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Good,
    Bad,
    Info,
}

struct Imported {
    path: PathBuf,
    name: String,
    font: MemFont,
}

pub struct App {
    pub g: Gfx,
    pub surface: Option<Surface>,
    pub lang: Lang,
    pub w: f32,
    pub h: f32,
    status: Result<Status, String>,
    twemoji: Option<MemFont>,
    imported: Option<Imported>,
    busy: Option<K>,
    note: Option<(String, Tone)>,
    upd: Upd,
    hover: Option<Hit>,
    press: Option<Hit>,
    hits: Vec<(R, Hit)>,
    settings: Settings,
    /// the "Now" emoji as pictures, drawn by the helper process
    now_pics: Option<atlas::Pictures>,
    /// those pictures at the size the window shows them now
    now_bmp: std::cell::RefCell<Option<atlas::Bitmaps>>,
    atlas_pending: bool,
    /// screenshots only (`--now-font`): draws the "Now" card with this font instead of the installed one, so a
    /// picture of the app never shows an emoji font that someone put in place of Segoe UI Emoji
    pub now_font: Option<MemFont>,
}

/// Window notifier: the window module sets this to wake the UI thread when a worker is done.
pub static WAKE: Mutex<Option<fn()>> = Mutex::new(None);

fn send(m: Msg) {
    INBOX.lock().unwrap().push(m);
    if let Some(f) = *WAKE.lock().unwrap() {
        f();
    }
}

impl App {
    pub fn new(g: Gfx, lang_arg: Option<Lang>) -> App {
        let settings = settings::load();
        let lang = lang_arg.or_else(|| settings.language.as_deref().and_then(Lang::parse)).unwrap_or_else(Lang::system);
        let twemoji = fontinfo::load_mem(&g.dw, crate::TWEMOJI).ok();
        let mut app = App {
            g,
            surface: None,
            lang,
            w: 1180.0,
            h: 780.0,
            status: Err(String::new()),
            twemoji,
            imported: None,
            busy: None,
            note: None,
            upd: Upd::Idle,
            hover: None,
            press: None,
            hits: Vec::new(),
            settings,
            now_pics: None,
            now_bmp: Default::default(),
            atlas_pending: false,
            now_font: None,
        };
        if let Some(p) = app.settings.imported.clone() {
            if app.load_import(&p).is_err() {
                app.settings.imported = None;
                settings::save(&app.settings);
            }
        }
        app.refresh();
        app
    }

    pub fn refresh(&mut self) {
        self.status = system::status(&Env::get());
    }

    fn load_import(&mut self, p: &std::path::Path) -> Result<(), String> {
        let data = std::fs::read(p).map_err(|e| e.to_string())?;
        let (face, _) = crate::merge::pick_face(&data)?;
        let font = fontinfo::load_mem(&self.g.dw, &face.serialize()).map_err(|e| e.message())?;
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.imported = Some(Imported { path: p.to_path_buf(), name, font });
        Ok(())
    }

    /// The file dialog's answer (or None when cancelled).
    pub fn imported_file(&mut self, p: Option<PathBuf>) {
        let Some(p) = p else { return };
        match self.load_import(&p) {
            Ok(()) => {
                self.settings.imported = Some(p);
                settings::save(&self.settings);
                self.note = None;
            }
            Err(e) => self.note = Some((format!("{} {e}", t(self.lang, K::ImportBad)), Tone::Bad)),
        }
    }

    pub fn drain(&mut self) -> bool {
        let msgs: Vec<Msg> = std::mem::take(&mut *INBOX.lock().unwrap());
        let any = !msgs.is_empty();
        for m in msgs {
            match m {
                Msg::Action(apply, done) => {
                    self.busy = None;
                    self.note = Some(match done {
                        Done::Ok(_) => (t(self.lang, if apply { K::DoneApplied } else { K::DoneReverted }).to_string(), Tone::Good),
                        Done::Cancelled => (t(self.lang, K::Cancelled).to_string(), Tone::Info),
                        Done::Failed(e) => (format!("{} {e}", t(self.lang, K::Failed)), Tone::Bad),
                    });
                    self.refresh();
                    self.start_atlas();
                }
                Msg::Checked(r) => {
                    self.upd = match r {
                        Ok(a) if a.newer => Upd::Newer(a.latest.unwrap_or_default()),
                        Ok(_) => Upd::UpToDate,
                        Err(e) => Upd::Failed(e),
                    }
                }
                Msg::Atlas(p) => {
                    self.atlas_pending = false;
                    self.now_pics = p;
                    self.now_bmp.replace(None);
                }
                Msg::Downloaded(r) => {
                    self.upd = match r {
                        Ok(_) => Upd::Saved,
                        Err(e) => Upd::Failed(e),
                    }
                }
            }
        }
        any
    }

    /// Window: the helper draws the "Now" emoji (see atlas.rs) while the window opens.
    pub fn start_atlas(&mut self) {
        self.atlas_pending = true;
        std::thread::spawn(|| send(Msg::Atlas(atlas::from_helper())));
    }

    /// Screenshots: the same pictures, drawn in this process.
    pub fn atlas_here(&mut self) {
        let face = match &self.now_font {
            Some(m) => Face::Mem(m),
            None => Face::System(crate::merge::FAMILY),
        };
        self.now_pics = atlas::render(&self.g, face, BIG, GRID);
        self.now_bmp.replace(None);
    }

    fn start(&mut self, apply: bool) {
        if self.busy.is_some() {
            return;
        }
        let env = Env::get();
        self.busy = Some(if env.test || elevate::is_elevated() { K::Working } else { K::WorkingUac });
        self.note = None;
        let action = if apply { Action::Apply(self.imported.as_ref().map(|i| i.path.clone())) } else { Action::Revert };
        std::thread::spawn(move || send(Msg::Action(apply, elevate::run(action))));
    }

    fn set_lang(&mut self, l: Lang) {
        self.lang = l;
        self.settings.language = Some(l.code().into());
        settings::save(&self.settings);
    }

    // ------------------------------------------------------------ input

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
    }

    pub fn is_caption(&self, x: f32, y: f32) -> bool {
        y < TITLE_H && self.hit(x, y).is_none()
    }

    pub fn has_hit(&self, x: f32, y: f32) -> bool {
        self.hit(x, y).is_some()
    }

    /// True when the hover changed (the window repaints).
    pub fn mouse_move(&mut self, x: f32, y: f32) -> bool {
        let h = self.hit(x, y);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    pub fn mouse_leave(&mut self) -> bool {
        let changed = self.hover.is_some();
        self.hover = None;
        changed
    }

    pub fn mouse_down(&mut self, x: f32, y: f32) {
        self.press = self.hit(x, y);
    }

    pub fn mouse_up(&mut self, x: f32, y: f32) -> Option<Effect> {
        let p = self.press.take();
        let h = self.hit(x, y);
        if p.is_none() || p != h {
            return None;
        }
        match h? {
            Hit::Min => Some(Effect::Minimize),
            Hit::Max => Some(Effect::ToggleMax),
            Hit::Close => Some(Effect::Close),
            Hit::Lang(l) => {
                self.set_lang(l);
                None
            }
            Hit::Apply => {
                self.start(true);
                None
            }
            Hit::Revert => {
                self.start(false);
                None
            }
            Hit::Import if self.busy.is_none() => Some(Effect::Import),
            Hit::Import => None,
            Hit::UseTwemoji => {
                self.imported = None;
                self.settings.imported = None;
                settings::save(&self.settings);
                None
            }
            Hit::Twemoji => Some(Effect::Open(TWEMOJI_URL)),
            Hit::License => Some(Effect::Open(LICENSE_URL)),
            Hit::Update => {
                match &self.upd {
                    Upd::Checking | Upd::Downloading => {}
                    Upd::Newer(_) => {
                        self.upd = Upd::Downloading;
                        std::thread::spawn(|| send(Msg::Downloaded(crate::update::download())));
                    }
                    _ => {
                        self.upd = Upd::Checking;
                        std::thread::spawn(|| send(Msg::Checked(crate::update::check())));
                    }
                }
                None
            }
        }
    }

    // ------------------------------------------------------------ window drawing

    pub fn resize(&mut self, hwnd: windows::Win32::Foundation::HWND, wpx: u32, hpx: u32, scale: f32) {
        self.g.set_scale(scale);
        self.w = wpx as f32 / scale;
        self.h = hpx as f32 / scale;
        match &mut self.surface {
            Some(s) => s.resize(&self.g, wpx, hpx),
            None => self.surface = Surface::new(&self.g, hwnd, wpx, hpx).ok(),
        }
    }

    pub fn render(&mut self) {
        let Some(mut s) = self.surface.take() else { return };
        if let Some(target) = s.target(&self.g) {
            unsafe {
                self.g.dc.SetTarget(&target);
                self.g.dc.BeginDraw();
            }
            self.paint();
            unsafe {
                let _ = self.g.dc.EndDraw(None, None);
                self.g.dc.SetTarget(None);
            }
            s.present();
        }
        self.surface = Some(s);
    }

    // ------------------------------------------------------------ the screen

    fn status_look(&self) -> (C, K, K) {
        match self.status.as_ref().map(|s| s.state) {
            Ok(Kind::Original) => (pal::GRAY, K::StOriginal, K::StOriginalD),
            Ok(Kind::Applied) => (pal::GREEN, K::StApplied, K::StAppliedD),
            Ok(Kind::AppliedPendingLogon) => (pal::AMBER, K::StPending, K::StPendingD),
            Ok(Kind::RevertedPendingLogon) => (pal::AMBER, K::StRevPending, K::StRevPendingD),
            Ok(Kind::UndoneByWindows) => (pal::AMBER, K::StUndone, K::StUndoneD),
            Ok(Kind::Broken) | Err(_) => (pal::RED, K::StBroken, K::StBrokenD),
        }
    }

    pub fn paint(&mut self) {
        let mut hits = Vec::new();
        let g = &self.g;
        let l = self.lang;
        let (w, h) = (self.w, self.h);
        g.clear(pal::BG);

        // ---- title bar
        g.icon(Icon::Logo, R::new(16.0, 13.0, 18.0, 18.0), pal::TEXT, 1.8);
        g.text(t(l, K::AppName), &T::ui(13.0, 600, pal::TEXT), R::new(42.0, 0.0, 300.0, TITLE_H));
        let mut x = w;
        for (hit, icon) in [(Hit::Close, Icon::Close), (Hit::Max, Icon::Max), (Hit::Min, Icon::Min)] {
            x -= 46.0;
            let r = R::new(x, 0.0, 46.0, TITLE_H - 8.0);
            if self.hover == Some(hit) {
                g.fill(r, if hit == Hit::Close { C::hex(0xc42b1c) } else { pal::CARD_2 });
            }
            g.icon(icon, R::new(x + 17.0, (TITLE_H - 8.0) / 2.0 - 6.0, 12.0, 12.0), pal::TEXT_2, 1.1);
            hits.push((r, hit));
        }
        // language switch
        x -= 16.0;
        for lang in [Lang::En, Lang::Pt] {
            let label = lang.code().to_uppercase();
            let r = R::new(x - 38.0, 8.0, 36.0, 26.0);
            x -= 40.0;
            let on = self.lang == lang;
            if on {
                g.rrect(r, 13.0, pal::RAISED);
            } else if self.hover == Some(Hit::Lang(lang)) {
                g.rrect(r, 13.0, pal::CARD_2);
            }
            g.text(&label, &T::ui(12.0, 600, if on { pal::TEXT } else { pal::TEXT_3 }).center(), r);
            hits.push((r, Hit::Lang(lang)));
        }
        if self.status.as_ref().is_ok_and(|s| s.test) {
            let tag = t(l, K::TestMode);
            let tw = g.measure(tag, &T::ui(11.0, 600, pal::AMBER), 0.0).0 + 20.0;
            let r = R::new(x - tw - 8.0, 10.0, tw, 22.0);
            g.stroke(r, 11.0, pal::AMBER.a(0.6), 1.0);
            g.text(tag, &T::ui(11.0, 600, pal::AMBER).center(), r);
        }

        // ---- content column
        let pad = (w * 0.035).clamp(28.0, 72.0);
        let cw = w - 2.0 * pad;
        let mut y = TITLE_H + (h * 0.025).clamp(12.0, 40.0);

        let head = T::display(30.0, 650, pal::TEXT);
        g.text(t(l, K::Headline), &head, R::new(pad, y, cw, 40.0));
        y += 44.0;
        let sub = T::ui(15.0, 400, pal::TEXT_2).wrap();
        let sub_w = cw.min(900.0);
        let sh = g.measure(t(l, K::Sub), &sub, sub_w).1;
        g.text(t(l, K::Sub), &sub, R::new(pad, y, sub_w, sh + 4.0));
        y += sh + 20.0;

        // status pill and its explanation
        let (sc, sk, sd) = self.status_look();
        let st = T::ui(14.0, 600, pal::TEXT);
        let label = t(l, sk);
        let pw = g.measure(label, &st, 0.0).0 + 46.0;
        let pill = R::new(pad, y, pw, 34.0);
        g.rrect(pill, 17.0, pal::CARD_2);
        g.stroke(pill, 17.0, pal::LINE, 1.0);
        g.circle(pad + 18.0, y + 17.0, 5.0, sc);
        g.text(label, &st, R::new(pad + 30.0, y, pw - 30.0, 34.0));
        let detail = match &self.status {
            Ok(s) if matches!(s.state, Kind::Applied | Kind::AppliedPendingLogon) && s.source.as_deref() == Some("imported") => {
                format!("{} ({})", t(l, sd), s.source_name.clone().unwrap_or_default())
            }
            Err(e) if !e.is_empty() => e.clone(),
            _ => t(l, sd).to_string(),
        };
        g.text(&detail, &T::ui(14.0, 400, pal::TEXT_2), R::new(pad + pw + 14.0, y, cw - pw - 14.0, 34.0));
        y += 34.0 + 24.0;

        // ---- footer and action row (from the bottom up)
        let foot_h = 52.0;
        let foot_y = h - foot_h;
        g.fill(R::new(0.0, foot_y, w, 1.0), pal::LINE);
        let small = T::ui(13.0, 400, pal::TEXT_3);
        let credit = t(l, K::Credit);
        let cw1 = g.measure(credit, &small, 0.0).0;
        let cr = R::new(pad, foot_y, cw1, foot_h);
        g.text(credit, &small.clone_with(if self.hover == Some(Hit::Twemoji) { pal::TEXT } else { pal::TEXT_3 }), cr);
        hits.push((cr, Hit::Twemoji));
        let dot = R::new(pad + cw1, foot_y, 18.0, foot_h);
        g.text("·", &small.center(), dot);
        let lic = t(l, K::License);
        let lw = g.measure(lic, &small, 0.0).0;
        let lr = R::new(dot.right(), foot_y, lw, foot_h);
        g.text(lic, &small.clone_with(if self.hover == Some(Hit::License) { pal::TEXT } else { pal::TEXT_2 }), lr);
        g.fill(R::new(lr.x, foot_y + foot_h / 2.0 + 9.0, lw, 1.0), pal::TEXT_3.a(0.5));
        hits.push((lr, Hit::License));

        let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
        let (ulabel, ucolor) = match &self.upd {
            Upd::Idle => (t(l, K::CheckUpdate).to_string(), pal::TEXT_2),
            Upd::Checking => (t(l, K::Checking).to_string(), pal::TEXT_3),
            Upd::UpToDate => (t(l, K::UpToDate).to_string(), pal::TEXT_3),
            Upd::Newer(v) => (format!("{} {v}", t(l, K::Download)), pal::GREEN),
            Upd::Downloading => (t(l, K::Downloading).to_string(), pal::TEXT_3),
            Upd::Saved => (t(l, K::Downloaded).to_string(), pal::GREEN),
            Upd::Failed(_) => (t(l, K::UpdateFailed).to_string(), pal::RED),
        };
        let ut = T::ui(13.0, 500, ucolor);
        let uw = g.measure(&ulabel, &ut, 0.0).0 + 28.0;
        let ur = R::new(w - pad - uw, foot_y + 10.0, uw, foot_h - 20.0);
        if self.hover == Some(Hit::Update) {
            g.rrect(ur, 16.0, pal::CARD_2);
        }
        g.stroke(ur, 16.0, pal::LINE, 1.0);
        g.text(&ulabel, &ut.center(), ur);
        hits.push((ur, Hit::Update));
        let vw = g.measure(&ver, &small, 0.0).0;
        g.text(&ver, &small, R::new(ur.x - vw - 16.0, foot_y, vw, foot_h));

        let act_h = 46.0;
        let notes_h = 44.0;
        let act_y = foot_y - 22.0 - act_h;
        let mut bx = pad;
        let applied = matches!(self.status.as_ref().map(|s| s.state), Ok(Kind::Applied | Kind::AppliedPendingLogon | Kind::Broken | Kind::UndoneByWindows));
        let can_revert = self.status.as_ref().is_ok_and(|s| s.state != Kind::Original || s.has_backup);
        let busy = self.busy.is_some();
        let buttons: Vec<(Hit, String, Option<Icon>, u8, bool)> = {
            let mut v = vec![
                (Hit::Apply, t(l, if applied { K::ApplyAgain } else { K::Apply }).to_string(), Some(Icon::Shield), 0u8, !busy),
                (Hit::Revert, t(l, K::Revert).to_string(), Some(Icon::Shield), 1, !busy && can_revert),
                (Hit::Import, t(l, K::Import).to_string(), Some(Icon::Folder), 2, !busy),
            ];
            if self.imported.is_some() {
                v.push((Hit::UseTwemoji, t(l, K::UseTwemoji).to_string(), None, 2, !busy));
            }
            v
        };
        for (hit, label, icon, kind, enabled) in buttons {
            let bt = T::ui(14.0, 600, pal::TEXT);
            let tw = g.measure(&label, &bt, 0.0).0;
            let bw = tw + if icon.is_some() { 64.0 } else { 40.0 };
            let r = R::new(bx, act_y, bw, act_h);
            let hov = enabled && self.hover == Some(hit);
            let (bg, fg) = match kind {
                0 => (if hov { C::hex(0xffffff) } else { C::hex(0xe9e9ec) }, pal::BLACK),
                1 => (if hov { C::hex(0x323237) } else { pal::RAISED }, pal::TEXT),
                _ => (if hov { pal::CARD_2 } else { pal::BG }, pal::TEXT),
            };
            let (bg, fg) = if enabled { (bg, fg) } else { (bg.a(0.35), fg.a(0.4)) };
            g.rrect(r, act_h / 2.0, bg);
            if kind == 2 {
                g.stroke(r, act_h / 2.0, pal::LINE_2, 1.0);
            }
            let mut tx = r.x + 20.0;
            if let Some(ic) = icon {
                g.icon(ic, R::new(tx, act_y + 14.0, 18.0, 18.0), fg, 1.8);
                tx += 26.0;
            }
            g.text(&label, &bt.clone_with(fg), R::new(tx, act_y, tw + 4.0, act_h));
            if enabled {
                hits.push((r, hit));
            }
            bx += bw + 12.0;
        }
        // the line next to the buttons: what is happening, or the two warnings
        let nx = bx + 12.0;
        let nw = (w - pad - nx).max(0.0);
        if let Some(k) = self.busy {
            g.text(t(l, k), &T::ui(14.0, 500, pal::AMBER), R::new(nx, act_y, nw, act_h));
        } else if let Some((msg, tone)) = &self.note {
            let c = match tone {
                Tone::Good => pal::GREEN,
                Tone::Bad => pal::RED,
                Tone::Info => pal::TEXT_2,
            };
            g.text(msg, &T::ui(14.0, 500, c).wrap_middle(), R::new(nx, act_y, nw, act_h));
        }
        let notes_y = act_y - 12.0 - notes_h;
        let note_t = T::ui(13.0, 400, pal::TEXT_3);
        g.text(t(l, K::NoteLogon), &note_t, R::new(pad, notes_y, cw, notes_h / 2.0));
        g.text(t(l, K::NoteApps), &note_t, R::new(pad, notes_y + notes_h / 2.0, cw, notes_h / 2.0));

        // ---- the two previews
        let cards_y = y;
        let cards_h = (notes_y - 18.0 - cards_y).max(120.0);
        let gap = 20.0;
        let card_w = (cw - gap) / 2.0;
        let now_face = match &self.now_font {
            Some(m) => Face::Mem(m),
            None => Face::System(crate::merge::FAMILY),
        };
        let now_name = match &self.status {
            Ok(s) => match &s.active_file {
                Some(f) => format!("{} ({})", t(l, K::NowFont), f.to_lowercase()),
                None => t(l, K::NowFont).to_string(),
            },
            Err(_) => t(l, K::NowFont).to_string(),
        };
        if self.now_pics.is_some() || !self.atlas_pending {
            self.preview(R::new(pad, cards_y, card_w, cards_h), t(l, K::Now), &now_name, now_face, false, self.now_pics.as_ref());
        } else {
            let r = R::new(pad, cards_y, card_w, cards_h);
            g.rrect(r, 20.0, pal::CARD);
            g.stroke(r, 20.0, pal::LINE, 1.0);
        }
        let (after_name, after_face) = match (&self.imported, &self.twemoji) {
            (Some(i), _) => (format!("{}: {}", t(l, K::AfterImported), i.name), Some(Face::Mem(&i.font))),
            (None, Some(tw)) => (t(l, K::AfterTwemoji).to_string(), Some(Face::Mem(tw))),
            (None, None) => (t(l, K::AfterTwemoji).to_string(), None),
        };
        if let Some(f) = after_face {
            self.preview(R::new(pad + card_w + gap, cards_y, card_w, cards_h), t(l, K::After), &after_name, f, true, None);
        }
        self.hits = hits;
    }

    /// `pics`: the emoji as pictures (the "Now" card, see atlas.rs); None draws them live.
    fn preview(&self, r: R, title: &str, name: &str, face: Face, accent: bool, pics: Option<&atlas::Pictures>) {
        let g = &self.g;
        g.rrect(r, 20.0, pal::CARD);
        g.stroke(r, 20.0, if accent { pal::LINE_2 } else { pal::LINE }, 1.0);
        let inner = r.inset(24.0, 20.0);
        g.text(&title.to_uppercase(), &T::ui(12.0, 700, pal::TEXT_3), R::new(inner.x, inner.y, inner.w, 18.0));
        g.text(name, &T::ui(15.0, 600, pal::TEXT), R::new(inner.x, inner.y + 20.0, inner.w, 24.0));
        let mut y = inner.y + 58.0;
        let bottom = inner.bottom();
        // the sentence at 20 px sits at the bottom
        let sentence_h = 34.0;
        let sent = t(self.lang, K::Sentence);
        let st = T::ui(20.0, 400, pal::TEXT);
        g.fill(R::new(inner.x, bottom - sentence_h - 10.0, inner.w, 1.0), pal::LINE);
        g.clip(R::new(inner.x, bottom - sentence_h, inner.w, sentence_h));
        g.text_with_emoji(sent, &st, face, R::new(inner.x, bottom - sentence_h, inner.w, sentence_h));
        g.unclip();
        let area_bottom = bottom - sentence_h - 22.0;
        // the big row, then the grid fills what is left: the biggest size (up to 72) at which the whole list fits; a
        // small window shows the first rows at 30
        let big = ((area_bottom - y) * 0.30).clamp(40.0, 150.0).min(inner.w / BIG.len() as f32 * 0.72);
        let grid_y = y + big * 1.35 + 10.0;
        let grid_h = area_bottom - grid_y;
        let size = (15..=36)
            .rev()
            .map(|k| k as f32 * 2.0)
            .find(|s| {
                let st = s * 1.45;
                (inner.w / st).floor() * (grid_h / st).floor() >= GRID.len() as f32
            })
            .unwrap_or(30.0);
        // the pictures at this size (made again only when the size changes)
        let sc = g.scale;
        let (bc, gc) = ((big * 1.5 * sc).round() as u32, (size * 1.5 * sc).round() as u32);
        if let Some(p) = pics {
            let stale = self.now_bmp.borrow().as_ref().is_none_or(|b| b.big_cell != bc || b.grid_cell != gc);
            if stale {
                self.now_bmp.replace(atlas::bitmaps(g, p, bc, gc));
            }
        }
        let bmp = self.now_bmp.borrow();
        let bmp = if pics.is_some() { bmp.as_ref() } else { None };
        let cell = inner.w / BIG.len() as f32;
        for (i, e) in BIG.iter().enumerate() {
            let r = R::new(inner.x + i as f32 * cell, y, cell, big * 1.35);
            match bmp {
                Some(b) => g.bitmap_centered(&b.big[i], r),
                None => g.text(e, &T::emoji(face, big), r),
            }
        }
        y = grid_y;
        let step = size * 1.45;
        let cols = (inner.w / step).floor().max(1.0) as usize;
        let colw = inner.w / cols as f32;
        let rows = (grid_h / step).floor().max(0.0) as usize;
        for (i, e) in GRID.iter().take(cols * rows).enumerate() {
            let (cx, cy) = (i % cols, i / cols);
            let r = R::new(inner.x + cx as f32 * colw, y + cy as f32 * step, colw, step);
            match bmp {
                Some(b) => g.bitmap_centered(&b.grid[i], r),
                None => g.text(e, &T::emoji(face, size), r),
            }
        }
    }
}

trait TExt {
    fn clone_with(&self, c: C) -> Self;
    fn wrap_middle(self) -> Self;
}

impl TExt for T<'_> {
    fn clone_with(&self, c: C) -> Self {
        let mut t = *self;
        t.color = c;
        t
    }
    fn wrap_middle(mut self) -> Self {
        self.wrap = true;
        self.middle = true;
        self
    }
}
