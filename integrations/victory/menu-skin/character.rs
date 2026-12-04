//! SixM: the player's character, found among the draws and hidden; the F1 menu's "Personnage" page
//! (MIT, written for SixM; not part of VIctory). SixM adds this file to the port's source as
//! `crates/victory-gpu/src/sixm_character.rs` (for Darner, `crates/darner-gpu/…`) while it builds the port.
//!
//! The layer knows no characters: only draws. A part of a character is told by what it draws,
//! not by where: a hash of the first indices of its index buffer and their count (addresses change
//! from one run to the next, the mesh does not), or for a mesh dispatch its pipeline and group
//! count. Only draws into a depth target with many triangles are looked at (a body part is
//! thousands of triangles); the same part in the shadow pass has the same indices, so its shadow
//! goes too.
//!
//! Finding: the player walks and turns the camera for [`CAPTURE`] (the menu closed); the parts
//! drawn in nearly every frame of that time are the candidates (the player's character is always
//! there, the street goes by). On the page, each candidate is hidden while it is picked: the player
//! ticks those whose picking makes the character vanish, and saves. Then they stay hidden while
//! "Masquer le personnage" is on, in every run, until the game changes the mesh (another outfit).
//!
//! Capture ("Capturer pour SixM"): three seconds after the line is chosen (the menu closed, the camera on
//! the character), every draw into a depth target of one frame is written to `sixm-capture-<seconds>.jsonl`
//! beside the settings: pipeline, input layout, vertex views, the first indices and vertices, the constant
//! buffers its shaders read, and whether it is a part the player ticked. It is what SixM needs to learn
//! how the title draws its characters (where their bones, position and the camera are), on the way to a
//! character of the player's choice drawn by the game itself.
//!
//! Launch: [`world_drawn`] tells SixM when the world is drawn (its loading screen goes, the presses of
//! A that pass the title's screens stop).
//!
//! Saved in `SIXM_CHARACTER_FILE` (SixM sets it), else `sixm-character.txt` beside the menu's
//! settings: `hide=1`, `parts=<hex>,...`, `model=`, `scale=` (percent), `color=`. SixM reads the
//! model, scale and colour (the avatar others see).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How long the player moves about while the parts are counted.
pub(crate) const CAPTURE: Duration = Duration::from_secs(20);
/// Indices a draw has at least to be looked at (about 600 triangles).
const MIN_INDICES: u32 = 1800;
/// Groups a mesh dispatch has at least to be looked at.
const MIN_GROUPS: u32 = 4;
/// Share of the frames of the capture a candidate was drawn in, at least.
const PRESENT: f64 = 0.85;
const MAX_CANDIDATES: usize = 40;
const MAX_PARTS: usize = 64;
/// Indices read for a part's hash.
const SAMPLE: usize = 96;

/// Something is to be looked at in the draws (hidden parts, a capture, a review): else the draws
/// pay one atomic load.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The candidate hidden while it is picked on the page (0: none).
static PREVIEW: AtomicU64 = AtomicU64::new(0);
/// The page is shown.
static PAGE: AtomicBool = AtomicBool::new(false);
/// The frame the capture writes down (`u64::MAX`: none), and what it wrote so far.
static SNAP_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);
static SNAP: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Seconds between the capture's line and the frame written down.
const SNAP_DELAY: Duration = Duration::from_secs(3);
const SNAP_MAX: usize = 8000;

#[derive(Clone, Copy)]
struct Seen {
    frames: u32,
    last: u64,
    size: u32,
    mesh: bool,
}

#[derive(Default)]
struct Character {
    loaded: bool,
    hide: bool,
    parts: Vec<u64>,
    model: String,
    scale: u32,
    color: usize,
    /// The capture under way: when it began, the frames seen, what was drawn.
    capture: Option<(Instant, u64, u64, HashMap<u64, Seen>)>,
    /// The parts found by the last capture, biggest first, and which are ticked.
    review: Vec<(u64, Seen, bool)>,
    /// Hashes of index ranges already read: (address, first, count) → hash; emptied now and then.
    cache: HashMap<(u64, u32, u32), u64>,
    cache_frame: u64,
    /// The capture asked: when, and the frame it writes down once chosen.
    snap: Option<(Instant, Option<u64>)>,
    at: usize,
    note: String,
}

fn state() -> &'static Mutex<Character> {
    static STATE: OnceLock<Mutex<Character>> = OnceLock::new();
    STATE.get_or_init(|| {
        let mut c = Character { scale: 100, ..Default::default() };
        c.load();
        Mutex::new(c)
    })
}

fn lock() -> std::sync::MutexGuard<'static, Character> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

/// The colours offered (SixM's avatar colours): value, name.
const COLOURS: [(&str, &str); 8] = [
    ("", "Par défaut"),
    ("#3e63dd", "Bleu"),
    ("#e5484d", "Rouge"),
    ("#30a46c", "Vert"),
    ("#f5a524", "Or"),
    ("#8e4ec6", "Violet"),
    ("#f0f0f0", "Blanc"),
    ("#202020", "Noir"),
];

fn file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("SIXM_CHARACTER_FILE")
        .or_else(|| set("VICTORY_MENU_FILE").and_then(|f| f.parent().map(|d| d.join("sixm-character.txt"))))
        .or_else(|| set("DARNER_MENU_FILE").and_then(|f| f.parent().map(|d| d.join("sixm-character.txt"))))
        .or_else(|| set("VICTORY_HOME").map(|h| h.join("sixm-character.txt")))
        .or_else(|| set("DARNER_HOME").map(|h| h.join("sixm-character.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|b| b.join("victory").join("sixm-character.txt")))
}

/// The models SixM offers (`SIXM_MODELS`, comma separated).
fn models() -> Vec<String> {
    let mut out: Vec<String> = std::env::var("SIXM_MODELS")
        .unwrap_or_default()
        .split(',')
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty() && m.len() <= 32)
        .take(32)
        .collect();
    if out.is_empty() {
        out.push("sixm:humain".to_owned());
    }
    out
}

impl Character {
    fn load(&mut self) {
        self.loaded = true;
        let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim())) {
            match k {
                "hide" => self.hide = v == "1",
                "parts" => self.parts = v.split(',').filter_map(|p| u64::from_str_radix(p.trim(), 16).ok()).take(MAX_PARTS).collect(),
                "model" => self.model = v.chars().take(32).collect(),
                "scale" => self.scale = v.parse().ok().filter(|s| (25..=300).contains(s)).unwrap_or(100),
                "color" => self.color = COLOURS.iter().position(|(c, _)| *c == v).unwrap_or(0),
                _ => {}
            }
        }
        self.parts.sort_unstable();
        self.update();
    }

    fn save(&mut self) {
        let Some(path) = file() else {
            self.note = "Aucun dossier pour enregistrer".to_owned();
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let parts: Vec<String> = self.parts.iter().map(|p| format!("{p:016x}")).collect();
        let text = format!(
            "# Saved by the F1 menu (SixM): the player's character.\r\nhide={}\r\nparts={}\r\nmodel={}\r\nscale={}\r\ncolor={}\r\n",
            u8::from(self.hide),
            parts.join(","),
            self.model,
            self.scale,
            COLOURS[self.color].0
        );
        if std::fs::write(&path, text).is_err() {
            self.note = "Impossible d'enregistrer".to_owned();
        }
    }

    fn update(&self) {
        let on = (self.hide && !self.parts.is_empty()) || self.capture.is_some() || !self.review.is_empty();
        ACTIVE.store(on, Ordering::Relaxed);
    }

    /// Whether the part `key` is drawn now.
    fn hidden(&self, key: u64) -> bool {
        if PREVIEW.load(Ordering::Relaxed) == key {
            return true;
        }
        if !self.review.is_empty() {
            return self.review.iter().any(|(k, _, ticked)| *k == key && *ticked);
        }
        self.hide && self.parts.binary_search(&key).is_ok()
    }

    fn seen(&mut self, key: u64, size: u32, mesh: bool) {
        let frame = crate::frame::current();
        if let Some((_, _, _, seen)) = &mut self.capture {
            if seen.len() >= 200_000 && !seen.contains_key(&key) {
                return;
            }
            let s = seen.entry(key).or_insert(Seen { frames: 0, last: u64::MAX, size, mesh });
            if s.last != frame {
                s.last = frame;
                s.frames += 1;
            }
            s.size = s.size.max(size);
        }
    }

    /// The capture is over: the candidates.
    fn finish(&mut self) {
        let Some((_, first, _, seen)) = self.capture.take() else { return };
        let frames = crate::frame::current().saturating_sub(first).max(1);
        let found = candidates(seen, frames, &self.parts);
        tracing::info!(frames, candidates = found.len(), "SixM: parts drawn all through the capture");
        self.note = if found.is_empty() {
            "Rien de constant trouvé : recommencez en bougeant moins vite".to_owned()
        } else {
            "Cochez (Entrée) les pièces qui font disparaître le personnage".to_owned()
        };
        self.review = found;
        self.at = 0;
        self.preview();
    }

    fn preview(&self) {
        let key = self.review.get(self.at).map_or(0, |r| r.0);
        PREVIEW.store(key, Ordering::Relaxed);
    }
}

/// The parts drawn in nearly all of `frames` frames, biggest first; those in `parts` ticked.
fn candidates(seen: HashMap<u64, Seen>, frames: u64, parts: &[u64]) -> Vec<(u64, Seen, bool)> {
    let mut found: Vec<(u64, Seen, bool)> = seen
        .into_iter()
        .filter(|(_, s)| f64::from(s.frames) >= PRESENT * frames as f64)
        .map(|(k, s)| (k, s, parts.binary_search(&k).is_ok()))
        .collect();
    found.sort_by(|a, b| b.1.size.cmp(&a.1.size).then(a.0.cmp(&b.0)));
    found.truncate(MAX_CANDIDATES);
    found
}

/// A hash of `bytes` and `count` (FNV-1a, 64 bits; never 0).
fn hash(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for &b in *p {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        h = (h ^ 0xff).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h.max(1)
}

/// An indexed draw (`format`: the DXGI index format): whether to leave it out. `depth`: it draws
/// into a depth target.
pub(crate) fn skip_indexed(address: u64, first: u32, count: u32, format: u32, depth: bool) -> bool {
    if !ACTIVE.load(Ordering::Relaxed) || !depth || count < MIN_INDICES || address == 0 {
        return false;
    }
    let size: u64 = if format == 42 { 4 } else { 2 };
    let mut c = lock();
    let frame = crate::frame::current();
    if frame.wrapping_sub(c.cache_frame) > 120 || c.cache.len() > 50_000 {
        c.cache.clear();
        c.cache_frame = frame;
    }
    let Some(key) = c.key(address, first, count, size) else { return false };
    c.seen(key, count / 3, false);
    c.hidden(key)
}

impl Character {
    /// The part an index range draws (`size`: bytes an index), read once and kept a while.
    fn key(&mut self, address: u64, first: u32, count: u32, size: u64) -> Option<u64> {
        if let Some(&k) = self.cache.get(&(address, first, count)) {
            return Some(k);
        }
        let mut sample = vec![0u8; SAMPLE.min(count as usize) * size as usize];
        let from = address.checked_add(u64::from(first) * size)?;
        if !crate::host::read_into(from as *const u8, &mut sample) {
            return None;
        }
        let k = hash(&[&sample, &count.to_le_bytes()]);
        self.cache.insert((address, first, count), k);
        Some(k)
    }
}

/// During the capture's frame: whether draws are written down.
pub(crate) fn snapping() -> bool {
    SNAP_FRAME.load(Ordering::Relaxed) == crate::frame::current()
}

/// A part's key and whether the player ticked it, for the capture (indexed draws).
pub(crate) fn snap_part(address: u64, first: u32, count: u32, format: u32) -> Option<(u64, bool)> {
    let mut c = lock();
    let key = c.key(address, first, count, if format == 42 { 4 } else { 2 })?;
    Some((key, c.parts.binary_search(&key).is_ok()))
}

/// Whether a mesh dispatch is a part the player ticked, and its key.
pub(crate) fn snap_mesh(pipeline: &str, groups: u32) -> (u64, bool) {
    let key = hash(&[pipeline.as_bytes(), &groups.to_le_bytes(), b"mesh"]);
    (key, lock().parts.binary_search(&key).is_ok())
}

/// A draw written down by the capture (one JSON object).
pub(crate) fn snap(line: String) {
    let mut lines = SNAP.lock().unwrap_or_else(|e| e.into_inner());
    if lines.len() < SNAP_MAX {
        lines.push(line);
    }
}

/// Bytes as hexadecimal digits, for the capture.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes the capture down: the file's name, or why not.
fn write_snap(frame: u64) -> Result<(String, usize), String> {
    let lines = std::mem::take(&mut *SNAP.lock().unwrap_or_else(|e| e.into_inner()));
    let dir = file().and_then(|f| f.parent().map(std::path::Path::to_path_buf)).ok_or("aucun dossier")?;
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let name = format!("sixm-capture-{seconds}.jsonl");
    let head = format!(
        "{{\"sixm_capture\":1,\"frame\":{frame},\"draws\":{},\"parts\":[{}],\"models\":\"{}\"}}",
        lines.len(),
        lock().parts.iter().map(|p| format!("\"{p:016x}\"")).collect::<Vec<_>>().join(","),
        std::env::var("SIXM_MODELS").unwrap_or_default().replace(['"', '\\'], "")
    );
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(dir.join(&name), format!("{head}\n{}\n", lines.join("\n"))).map_err(|e| e.to_string())?;
    tracing::info!(file = %dir.join(&name).display(), draws = lines.len(), "SixM: capture written");
    Ok((name, lines.len()))
}

/// A mesh dispatch of `groups` groups with the pipeline named `pipeline`: whether to leave it out.
pub(crate) fn skip_mesh(pipeline: Option<&str>, groups: u32, depth: bool) -> bool {
    if !ACTIVE.load(Ordering::Relaxed) || !depth || groups < MIN_GROUPS {
        return false;
    }
    let Some(name) = pipeline else { return false };
    let key = hash(&[name.as_bytes(), &groups.to_le_bytes(), b"mesh"]);
    let mut c = lock();
    c.seen(key, groups, true);
    c.hidden(key)
}

/// The Tab key, watched on a thread of its own (as the menu's keys are).
fn tab_pressed() -> bool {
    static PRESSED: AtomicBool = AtomicBool::new(false);
    static THREAD: OnceLock<()> = OnceLock::new();
    THREAD.get_or_init(|| {
        let _ = std::thread::Builder::new().name("sixm character keys".into()).spawn(|| {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_TAB};
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
            let mut was = false;
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                // SAFETY: a plain query.
                let down = process == std::process::id() && unsafe { GetAsyncKeyState(i32::from(VK_TAB)) } < 0;
                if down && !was {
                    PRESSED.store(true, Ordering::Relaxed);
                }
                was = down;
            }
        });
    });
    PRESSED.swap(false, Ordering::Relaxed)
}

fn menu_open() -> bool {
    crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
}

/// Draws a frame has at least once the title's screens are passed (its logos and title screen: about ten;
/// its own loading screen: a few hundred; a scene or the world: more), and frames in a row of them.
const WORLD_DRAWS: u64 = 250;
const WORLD_FRAMES: u32 = 60;

/// SixM's launch: once the game draws scenes (its title's screens passed), the file `SIXM_READY_FILE` is
/// written (SixM closes its loading screen) and `SIXM_AUTOSTART` goes to 0 (the presses of A that passed
/// the title's screens stop, before they skip anything in a scene). Draws a frame are logged now and then,
/// to tell from a run's log where a title stands.
fn world_drawn() {
    static DONE: AtomicBool = AtomicBool::new(false);
    static LAST: AtomicU64 = AtomicU64::new(0);
    static RUN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    if DONE.load(Ordering::Relaxed) {
        return;
    }
    let ever = crate::list::draws_ever();
    let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
    if FRAMES.fetch_add(1, Ordering::Relaxed).is_multiple_of(150) {
        tracing::info!(draws = this_frame, "SixM: draws in this frame (the title's screens passed from {WORLD_DRAWS} on)");
    }
    let run = if this_frame >= WORLD_DRAWS {
        RUN.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        RUN.store(0, Ordering::Relaxed);
        0
    };
    if run < WORLD_FRAMES {
        return;
    }
    DONE.store(true, Ordering::Relaxed);
    tracing::info!("SixM: the title's screens are passed, scenes are drawn");
    // SAFETY: read by the input thread with std::env::var, as the menu's live settings are.
    unsafe { std::env::set_var("SIXM_AUTOSTART", "0") };
    if let Some(file) = std::env::var_os("SIXM_READY_FILE").filter(|f| !f.is_empty()) {
        let _ = std::fs::write(file, "world\r\n");
    }
}

/// Each presented frame (from the menu): the capture's end, Tab. Whether the menu must be drawn again.
pub(crate) fn tick() -> bool {
    world_drawn();
    let tab = tab_pressed();
    let mut c = lock();
    let mut again = false;
    if let Some((asked, target)) = c.snap {
        match target {
            None if asked.elapsed() >= SNAP_DELAY => {
                let frame = crate::frame::current() + 1;
                SNAP.lock().unwrap_or_else(|e| e.into_inner()).clear();
                SNAP_FRAME.store(frame, Ordering::Relaxed);
                c.snap = Some((asked, Some(frame)));
            }
            Some(frame) if crate::frame::current() > frame => {
                SNAP_FRAME.store(u64::MAX, Ordering::Relaxed);
                c.snap = None;
                drop(c);
                let result = write_snap(frame);
                let mut c = lock();
                c.note = match result {
                    Ok((name, n)) => format!("Capture : {name} ({n} dessins), à envoyer à SixM"),
                    Err(e) => format!("Capture non enregistrée : {e}"),
                };
                PAGE.store(true, Ordering::Relaxed);
                crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
                return true;
            }
            // Ten seconds without a frame: given up.
            _ if asked.elapsed() > SNAP_DELAY + Duration::from_secs(10) => {
                SNAP_FRAME.store(u64::MAX, Ordering::Relaxed);
                c.snap = None;
                c.note = "Capture abandonnée : le jeu n'a pas dessiné".to_owned();
            }
            _ => {}
        }
        return true;
    }
    if let Some((began, _, shown, _)) = &mut c.capture {
        let left = CAPTURE.saturating_sub(began.elapsed()).as_secs();
        if *shown != left {
            *shown = left;
            again = true;
        }
        if began.elapsed() >= CAPTURE {
            c.finish();
            c.update();
            PAGE.store(true, Ordering::Relaxed);
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
            return true;
        }
        return again;
    }
    if tab && menu_open() {
        let now = !PAGE.load(Ordering::Relaxed);
        PAGE.store(now, Ordering::Relaxed);
        c.note.clear();
        return true;
    }
    // Closed with F1: the review stops showing its picks.
    if !menu_open() && PAGE.swap(false, Ordering::Relaxed) {
        PREVIEW.store(0, Ordering::Relaxed);
        again = true;
    }
    again
}

/// Opens the page (the menu's action line).
pub(crate) fn open_page() {
    PAGE.store(true, Ordering::Relaxed);
    let mut c = lock();
    c.note.clear();
    if !c.review.is_empty() {
        c.preview();
    }
}

/// While the page is shown with candidates: the menu goes to the side, to leave the player seen.
pub(crate) fn aside() -> bool {
    PAGE.load(Ordering::Relaxed) && PREVIEW.load(Ordering::Relaxed) != 0
}

/// The line at the top of the picture while the menu is closed (a capture): `SIXM ` and its text.
pub(crate) fn banner() -> Option<String> {
    let c = lock();
    if let Some((asked, _)) = c.snap {
        let left = SNAP_DELAY.saturating_sub(asked.elapsed()).as_secs() + 1;
        return Some(format!("SIXM Capture pour SixM dans {left} s : la caméra sur votre personnage"));
    }
    let (began, ..) = c.capture.as_ref()?;
    let left = CAPTURE.saturating_sub(began.elapsed()).as_secs() + 1;
    Some(format!("SIXM Repérage du personnage : marchez et tournez la caméra. Encore {left} s"))
}

/// The lines of the page (the skin draws it from [`view`]), or `None` when it is not shown.
pub(crate) fn lines() -> Option<Vec<String>> {
    PAGE.load(Ordering::Relaxed).then(|| vec!["SIXM CHARACTER".to_owned()])
}

/// A line of the page.
pub(crate) struct Row {
    pub(crate) label: String,
    /// A value to change with Left/Right; else an action.
    pub(crate) value: Option<String>,
    /// A tick box (candidates).
    pub(crate) ticked: Option<bool>,
    pub(crate) picked: bool,
    /// 0: plain, 1: accent, 2: danger.
    pub(crate) tone: u8,
}

/// What the page shows.
pub(crate) struct View {
    pub(crate) subtitle: String,
    pub(crate) rows: Vec<Row>,
    pub(crate) about: Vec<String>,
    pub(crate) note: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Hide,
    Find,
    Snap,
    Model,
    Scale,
    Colour,
    Forget,
    Back,
    Part(usize),
    Save,
    Cancel,
}

fn page_lines(c: &Character) -> Vec<Line> {
    if !c.review.is_empty() {
        let mut out: Vec<Line> = (0..c.review.len()).map(Line::Part).collect();
        out.extend([Line::Save, Line::Cancel]);
        return out;
    }
    let mut out = vec![Line::Hide, Line::Find, Line::Snap, Line::Model, Line::Scale, Line::Colour];
    if !c.parts.is_empty() {
        out.push(Line::Forget);
    }
    out.push(Line::Back);
    out
}

/// The page, for the skin.
pub(crate) fn view() -> View {
    let c = lock();
    let lines = page_lines(&c);
    let at = c.at.min(lines.len().saturating_sub(1));
    let onoff = |b: bool| if b { "Activé" } else { "Désactivé" }.to_owned();
    let rows = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let (label, value, ticked, tone) = match *l {
                Line::Hide => ("Masquer le personnage du jeu".to_owned(), Some(onoff(c.hide)), None, 0),
                Line::Find => (format!("Repérer mon personnage ({} s)", CAPTURE.as_secs()), None, None, 1),
                Line::Snap => ("Capturer pour SixM (modèle 3D dans le jeu)".to_owned(), None, None, 1),
                Line::Model => ("Modèle 3D (vu par les autres joueurs)".to_owned(), Some(if c.model.is_empty() { models()[0].clone() } else { c.model.clone() }), None, 0),
                Line::Scale => ("Taille".to_owned(), Some(format!("{} %", c.scale)), None, 0),
                Line::Colour => ("Couleur".to_owned(), Some(COLOURS[c.color].1.to_owned()), None, 0),
                Line::Forget => (format!("Oublier le repérage ({} pièces)", c.parts.len()), None, None, 2),
                Line::Back => ("Retour aux réglages".to_owned(), None, None, 0),
                Line::Part(n) => {
                    let (_, s, ticked) = c.review[n];
                    let what = if s.mesh { format!("{} groupes (mesh)", s.size) } else { format!("{} triangles", s.size) };
                    (format!("Pièce {} : {what}", n + 1), None, Some(ticked), 0)
                }
                Line::Save => ("Enregistrer les pièces cochées".to_owned(), None, None, 1),
                Line::Cancel => ("Annuler".to_owned(), None, None, 0),
            };
            Row { label, value, ticked, picked: i == at, tone }
        })
        .collect();
    let about = if !c.review.is_empty() {
        vec![
            "La pièce choisie est masquée : regardez si une partie du personnage disparaît.".to_owned(),
            "Entrée coche ou décoche. Les pièces cochées restent masquées.".to_owned(),
            "Rien ne bouge ? Ce n'est pas le personnage : passez à la suivante.".to_owned(),
        ]
    } else {
        match lines.get(at) {
            Some(Line::Find) => vec![
                "Le menu se ferme : marchez et tournez la caméra pendant le repérage.".to_owned(),
                "Ce qui est dessiné tout le temps devient candidat ; vous cochez ensuite".to_owned(),
                "les pièces qui font disparaître votre personnage.".to_owned(),
            ],
            Some(Line::Snap) => vec![
                "Enregistre une image du jeu dans un fichier : comment il dessine son personnage".to_owned(),
                "(os, position, caméra). Repérez d'abord le personnage, placez la caméra sur lui,".to_owned(),
                "puis envoyez le fichier : c'est l'étape vers un modèle 3D dessiné par le jeu.".to_owned(),
            ],
            Some(Line::Hide) if c.parts.is_empty() => vec!["Aucune pièce repérée : lancez d'abord « Repérer mon personnage ».".to_owned()],
            Some(Line::Model | Line::Scale | Line::Colour) => vec![
                "Votre avatar SixM, que les autres joueurs voient à votre place.".to_owned(),
                "Sur votre écran, le dessiner à la place du personnage demande".to_owned(),
                "la position du joueur et la caméra (profil mémoire de SixM).".to_owned(),
            ],
            _ => Vec::new(),
        }
    };
    let subtitle = if c.review.is_empty() {
        format!("{} pièce(s) repérée(s) · Tab : réglages", c.parts.len())
    } else {
        format!("{} candidats trouvés · {} cochés", c.review.len(), c.review.iter().filter(|r| r.2).count())
    };
    View { subtitle, rows, about, note: c.note.clone() }
}

/// A key while the page is shown: whether it was taken (F1 is not: it closes the menu).
pub(crate) fn key(vk: u16) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP};
    if !PAGE.load(Ordering::Relaxed) || ![VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE].contains(&vk) {
        return false;
    }
    let mut c = lock();
    let lines = page_lines(&c);
    let n = lines.len().max(1);
    c.at = c.at.min(n - 1);
    let step: isize = if vk == VK_LEFT { -1 } else { 1 };
    match (vk, lines[c.at]) {
        (VK_ESCAPE, _) => {
            if c.review.is_empty() {
                PAGE.store(false, Ordering::Relaxed);
            } else {
                c.review.clear();
                c.at = 0;
            }
        }
        (VK_UP, _) => c.at = (c.at + n - 1) % n,
        (VK_DOWN, _) => c.at = (c.at + 1) % n,
        (VK_LEFT | VK_RIGHT | VK_RETURN, Line::Hide) => {
            c.hide = !c.hide;
            c.note = if c.hide && c.parts.is_empty() { "Repérez d'abord votre personnage".to_owned() } else { String::new() };
            c.save();
        }
        (VK_LEFT | VK_RIGHT | VK_RETURN, Line::Model) => {
            let list = models();
            let now = list.iter().position(|m| *m == c.model).map_or(0, |i| i as isize);
            c.model = list[(now + step).rem_euclid(list.len() as isize) as usize].clone();
            c.save();
        }
        (VK_LEFT | VK_RIGHT | VK_RETURN, Line::Scale) => {
            c.scale = (c.scale as isize + 10 * step).clamp(30, 300) as u32;
            c.save();
        }
        (VK_LEFT | VK_RIGHT | VK_RETURN, Line::Colour) => {
            c.color = (c.color as isize + step).rem_euclid(COLOURS.len() as isize) as usize;
            c.save();
        }
        (VK_RETURN, Line::Find) => {
            c.review.clear();
            c.capture = Some((Instant::now(), crate::frame::current(), u64::MAX, HashMap::new()));
            c.note.clear();
            PAGE.store(false, Ordering::Relaxed);
            crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        }
        (VK_RETURN, Line::Snap) => {
            c.snap = Some((Instant::now(), None));
            c.note.clear();
            PAGE.store(false, Ordering::Relaxed);
            crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        }
        (VK_RETURN, Line::Forget) => {
            c.parts.clear();
            c.note = "Repérage oublié".to_owned();
            c.save();
        }
        (VK_RETURN, Line::Back) => PAGE.store(false, Ordering::Relaxed),
        (VK_RETURN, Line::Part(i)) => c.review[i].2 = !c.review[i].2,
        (VK_RETURN, Line::Save) => {
            let mut parts: Vec<u64> = c.review.iter().filter(|r| r.2).map(|r| r.0).collect();
            parts.sort_unstable();
            parts.dedup();
            parts.truncate(MAX_PARTS);
            c.note = if parts.is_empty() { "Aucune pièce cochée : rien de masqué".to_owned() } else { format!("{} pièce(s) masquée(s)", parts.len()) };
            c.hide = !parts.is_empty();
            c.parts = parts;
            c.review.clear();
            c.at = 0;
            c.save();
        }
        (VK_RETURN, Line::Cancel) => {
            c.review.clear();
            c.at = 0;
        }
        _ => {}
    }
    if c.review.is_empty() {
        PREVIEW.store(0, Ordering::Relaxed);
    } else {
        c.preview();
    }
    c.update();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_told_by_its_indices_not_its_address() {
        assert_eq!(hash(&[&[1, 2, 3], &9u32.to_le_bytes()]), hash(&[&[1, 2, 3], &9u32.to_le_bytes()]));
        assert_ne!(hash(&[&[1, 2, 3], &9u32.to_le_bytes()]), hash(&[&[1, 2, 4], &9u32.to_le_bytes()]));
        assert_ne!(hash(&[&[1, 2], &[3]]), hash(&[&[1], &[2, 3]]));
    }

    #[test]
    fn the_candidates_are_the_parts_drawn_all_along() {
        let mut seen = HashMap::new();
        seen.insert(1, Seen { frames: 100, last: 0, size: 9000, mesh: false });
        seen.insert(2, Seen { frames: 30, last: 0, size: 20000, mesh: false });
        seen.insert(3, Seen { frames: 95, last: 0, size: 4000, mesh: true });
        let found = candidates(seen, 100, &[3]);
        let keys: Vec<u64> = found.iter().map(|r| r.0).collect();
        assert_eq!(keys, vec![1, 3], "drawn all along, biggest first");
        assert!(!found[0].2 && found[1].2, "the parts already kept are ticked");
    }
}
