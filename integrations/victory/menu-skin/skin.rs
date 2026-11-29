//! SixM's look for the F1 settings menu (MIT, written for SixM; not part of VIctory).
//!
//! SixM adds this file to the port's source as `host/menu/skin.rs` while it builds the port, and
//! has the menu call it in place of its own 5x7 white-on-black box: the same lines (the menu
//! still decides what they say), drawn as a rounded panel with Segoe UI text, the line picked
//! highlighted, values in pills, what is said in French, and the frame-rate line as a small pill.
//! Whatever fails here (no GDI, a format it does not know, lines it does not recognise), `paint`
//! answers `None` and the menu draws its own box, as without SixM.
//!
//! Shapes are painted here into a 32-bit BGRA picture; text is drawn into the same picture by
//! GDI (Windows' own text renderer, antialiased). The picture is then turned into the swap
//! chain's format. The box is copied onto the picture as before, but in strips that leave out
//! the corners outside the rounding ([`pieces`]).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The panel at scale 2 (1080p and 1440p), in pixels; other scales in proportion.
const PANEL: (u32, u32) = (800, 860);
const RADIUS: f32 = 16.0;
const PAD: f32 = 28.0;
const ROW: f32 = 30.0;
const ROWS_TOP: f32 = 94.0;
const MAX_ROWS: usize = 20;
/// The menu's line SixM adds: the settings it recommends for this PC.
const FOR_PC: &str = "SETTINGS FOR THIS PC (RESTARTS)";
/// The menu's first setting: another first line shown means more above.
const FIRST_SETTING: &str = "WHAT LIMITS FPS (F2)";
/// The menu's line SixM adds that opens the "Personnage" page (Tab does too).
const CHARACTER: &str = "CHARACTER (TAB)";

/// Whether the last picture was this one's (else the menu's own box, copied whole).
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The frame-rate pill's size in pixels, `w << 32 | h`, from its last picture.
static LINE: AtomicU64 = AtomicU64::new(0);

/// The box's size in pixels.
pub(super) const fn size(scale: u32) -> (u32, u32) {
    (PANEL.0 * scale / 2, PANEL.1 * scale / 2)
}

/// The frame-rate pill's size, if the last picture was this one's.
pub(super) fn line_size(_scale: u32) -> Option<(u32, u32)> {
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let v = LINE.load(Ordering::Relaxed);
    (v != 0).then_some(((v >> 32) as u32, v as u32))
}

/// Where the frame-rate pill goes: a little off the top left corner (`free`: the room there is).
pub(super) fn corner(scale: u32, free: (u32, u32)) -> (u32, u32) {
    if !ACTIVE.load(Ordering::Relaxed) {
        return (0, 0);
    }
    let m = 12 * scale / 2;
    (m.min(free.0), m.min(free.1))
}

/// The parts of a `w` x `h` box to copy, `(left, top, right, bottom)`: all of it, or with this
/// skin all but the corners outside the rounding (the game's picture stays there).
pub(super) fn pieces(w: u32, h: u32, scale: u32, line: bool) -> Vec<(u32, u32, u32, u32)> {
    if !ACTIVE.load(Ordering::Relaxed) || w == 0 || h == 0 {
        return vec![(0, 0, w, h)];
    }
    let r = if line { h as f32 / 2.0 } else { RADIUS * scale as f32 / 2.0 }.min(w.min(h) as f32 / 2.0);
    let rows = r.ceil() as u32;
    let inset = |t: u32| {
        let dy = r - (t as f32 + 0.5);
        let x = r - (r * r - dy * dy).max(0.0).sqrt();
        ((x - 0.5).ceil().max(0.0) as u32).min(w / 2)
    };
    let mut out = Vec::new();
    let mut push = |top: u32, bottom: u32, i: u32| {
        if bottom > top && w > 2 * i {
            out.push((i, top, w - i, bottom));
        }
    };
    // Top corners, row runs of the same inset.
    let mut t = 0;
    while t < rows {
        let i = inset(t);
        let mut end = t + 1;
        while end < rows && inset(end) == i {
            end += 1;
        }
        push(t, end, i);
        t = end;
    }
    push(rows, h.saturating_sub(rows), 0);
    let mut t = 0;
    while t < rows {
        let i = inset(t);
        let mut end = t + 1;
        while end < rows && inset(end) == i {
            end += 1;
        }
        push(h.saturating_sub(end), h.saturating_sub(t), i);
        t = end;
    }
    out
}

// --- colours ---------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Rgb(u8, u8, u8);

const fn hex(v: u32) -> Rgb {
    Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const BG_TOP: Rgb = hex(0x1A1D25);
const BG_BOTTOM: Rgb = hex(0x111318);
const BORDER: Rgb = hex(0x2E3440);
const DIVIDER: Rgb = hex(0x252A34);
const TEXT: Rgb = hex(0xF2F4F8);
const LABEL: Rgb = hex(0xC3C9D6);
const MUTED: Rgb = hex(0x858EA1);
const FAINT: Rgb = hex(0x5D6577);
const ACCENT: Rgb = hex(0x76B900);
const ON_ACCENT: Rgb = hex(0x0E1404);
const PILL: Rgb = hex(0x262B36);
const KEY: Rgb = hex(0x272C37);
const KEY_RIM: Rgb = hex(0x3A4252);
const INFO: Rgb = hex(0x1D212A);
const LIVE: Rgb = hex(0x4FC3F7);
const CHANGED: Rgb = hex(0xF5A623);
const DANGER: Rgb = hex(0xFF6B6B);

// --- the picture ---------------------------------------------------------------------------------

/// A BGRA picture (`0x00RRGGBB` a pixel) that GDI may also draw into: reached by pointer only.
struct Canvas {
    w: usize,
    h: usize,
    px: *mut u32,
}

impl Canvas {
    fn get(&self, x: usize, y: usize) -> Rgb {
        // SAFETY: in bounds (callers clip), and nothing else writes while this runs.
        let v = unsafe { self.px.add(y * self.w + x).read() };
        hex(v)
    }

    fn set(&mut self, x: usize, y: usize, c: Rgb) {
        // SAFETY: as in `get`.
        unsafe { self.px.add(y * self.w + x).write(u32::from(c.0) << 16 | u32::from(c.1) << 8 | u32::from(c.2)) }
    }

    fn blend(&mut self, x: usize, y: usize, c: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        if a >= 1.0 {
            return self.set(x, y, c);
        }
        let o = self.get(x, y);
        let mix = |p: u8, q: u8| (f32::from(p) + (f32::from(q) - f32::from(p)) * a).round() as u8;
        self.set(x, y, Rgb(mix(o.0, c.0), mix(o.1, c.1), mix(o.2, c.2)));
    }

    /// The pixels a shape from `x0, y0` to `x1, y1` can touch.
    fn span(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> (usize, usize, usize, usize) {
        let c = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
        (c(x0.floor(), self.w), c(y0.floor(), self.h), c(x1.ceil(), self.w), c(y1.ceil(), self.h))
    }

    /// The whole picture, from `top` at the top to `bottom` at the bottom.
    fn gradient(&mut self, top: Rgb, bottom: Rgb) {
        for y in 0..self.h {
            let t = y as f32 / self.h.max(2) as f32;
            let mix = |p: u8, q: u8| (f32::from(p) + (f32::from(q) - f32::from(p)) * t).round() as u8;
            let c = Rgb(mix(top.0, bottom.0), mix(top.1, bottom.1), mix(top.2, bottom.2));
            for x in 0..self.w {
                self.set(x, y, c);
            }
        }
    }

    /// A rounded rectangle, antialiased; `ring`: only a border that thick.
    fn rect(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, c: Rgb, a: f32, ring: Option<f32>) {
        let (cx, cy, hx, hy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let r = r.min(hx).min(hy).max(0.0);
        let (px0, py0, px1, py1) = self.span(x0, y0, x1, y1);
        for y in py0..py1 {
            for x in px0..px1 {
                let (qx, qy) = ((x as f32 + 0.5 - cx).abs() - (hx - r), (y as f32 + 0.5 - cy).abs() - (hy - r));
                let d = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r;
                let mut cover = (0.5 - d).clamp(0.0, 1.0);
                if let Some(t) = ring {
                    cover -= (0.5 - (d + t)).clamp(0.0, 1.0);
                }
                self.blend(x, y, c, cover * a);
            }
        }
    }

    /// A filled triangle, antialiased (4x4 samples a pixel).
    fn triangle(&mut self, p: [(f32, f32); 3], c: Rgb) {
        let edge = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
        let area = edge(p[0], p[1], p[2].0, p[2].1);
        if area.abs() < f32::EPSILON {
            return;
        }
        let xs = p.map(|q| q.0);
        let ys = p.map(|q| q.1);
        let (px0, py0, px1, py1) = self.span(
            xs.iter().copied().fold(f32::MAX, f32::min),
            ys.iter().copied().fold(f32::MAX, f32::min),
            xs.iter().copied().fold(f32::MIN, f32::max),
            ys.iter().copied().fold(f32::MIN, f32::max),
        );
        for y in py0..py1 {
            for x in px0..px1 {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let (fx, fy) = (x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0);
                        let e = [edge(p[0], p[1], fx, fy), edge(p[1], p[2], fx, fy), edge(p[2], p[0], fx, fy)];
                        if e.iter().all(|v| v * area >= 0.0) {
                            n += 1;
                        }
                    }
                }
                self.blend(x, y, c, n as f32 / 16.0);
            }
        }
    }
}

/// The text faces the skin uses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Title,
    Label,
    Strong,
    Value,
    Small,
    Tiny,
    Line,
}

impl Face {
    const ALL: [Face; 7] = [Face::Title, Face::Label, Face::Strong, Face::Value, Face::Small, Face::Tiny, Face::Line];

    /// Height in pixels at scale 2, and whether semibold.
    fn style(self) -> (f32, bool) {
        match self {
            Face::Title => (27.0, true),
            Face::Label => (17.0, false),
            Face::Strong => (17.0, true),
            Face::Value => (15.0, true),
            Face::Small => (14.0, false),
            Face::Tiny => (11.0, true),
            Face::Line => (15.0, true),
        }
    }
}

/// Draws text into a [`Canvas`].
trait Text {
    /// Width and height of `s`, in pixels.
    fn measure(&mut self, face: Face, s: &str) -> (f32, f32);
    /// Draws `s` with its top left corner at `x, y`.
    fn draw(&mut self, canvas: &mut Canvas, face: Face, x: f32, y: f32, s: &str, c: Rgb);
}

/// The layout, in pixels at scale 2, turned into the picture's pixels.
struct Painter<'a, T: Text> {
    canvas: &'a mut Canvas,
    text: &'a mut T,
    k: f32,
}

impl<T: Text> Painter<'_, T> {
    fn rect(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, c: Rgb, a: f32) {
        let k = self.k;
        self.canvas.rect((x0 * k, y0 * k, x1 * k, y1 * k), r * k, c, a, None);
    }

    fn ring(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, c: Rgb) {
        let k = self.k;
        self.canvas.rect((x0 * k, y0 * k, x1 * k, y1 * k), r * k, c, 1.0, Some(k.max(1.0)));
    }

    fn triangle(&mut self, p: [(f32, f32); 3], c: Rgb) {
        let k = self.k;
        self.canvas.triangle(p.map(|(x, y)| (x * k, y * k)), c);
    }

    /// A chevron pointing left (`dir` -1), right (1), up (-2) or down (2), centred on `x, y`.
    fn chevron(&mut self, x: f32, y: f32, s: f32, dir: i32, c: Rgb) {
        let p = match dir {
            -1 => [(x + s * 0.5, y - s), (x + s * 0.5, y + s), (x - s * 0.6, y)],
            1 => [(x - s * 0.5, y - s), (x - s * 0.5, y + s), (x + s * 0.6, y)],
            -2 => [(x - s, y + s * 0.5), (x + s, y + s * 0.5), (x, y - s * 0.6)],
            _ => [(x - s, y - s * 0.5), (x + s, y - s * 0.5), (x, y + s * 0.6)],
        };
        self.triangle(p, c);
    }

    fn width(&mut self, face: Face, s: &str) -> f32 {
        self.text.measure(face, s).0 / self.k
    }

    /// `s`, cut with "…" to be `room` wide at most.
    fn fit(&mut self, face: Face, s: &str, room: f32) -> String {
        if self.width(face, s) <= room {
            return s.to_owned();
        }
        let mut chars: Vec<char> = s.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let cut = format!("{}…", chars.iter().collect::<String>().trim_end());
            if self.width(face, &cut) <= room {
                return cut;
            }
        }
        String::new()
    }

    /// `lines` rewrapped word by word to be `room` wide, `most` lines at most (the last cut with "…").
    fn wrap(&mut self, face: Face, lines: &[String], room: f32, most: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for line in lines {
            let mut now = String::new();
            for word in line.split(' ') {
                let next = if now.is_empty() { word.to_owned() } else { format!("{now} {word}") };
                if !now.is_empty() && self.width(face, &next) > room {
                    out.push(std::mem::replace(&mut now, word.to_owned()));
                } else {
                    now = next;
                }
            }
            out.push(now);
        }
        if out.len() > most {
            let rest = out[most - 1..].join(" ");
            out.truncate(most - 1);
            out.push(rest);
        }
        out
    }

    /// Text from `x`, centred on `y`; its width.
    fn text(&mut self, face: Face, x: f32, y: f32, s: &str, c: Rgb) -> f32 {
        let (w, h) = self.text.measure(face, s);
        self.text.draw(self.canvas, face, (x * self.k).round(), (y * self.k - h / 2.0).round(), s, c);
        w / self.k
    }

    /// Text ending at `x`, centred on `y`; its width.
    fn text_right(&mut self, face: Face, x: f32, y: f32, s: &str, c: Rgb) -> f32 {
        let w = self.width(face, s);
        self.text(face, x - w, y, s, c)
    }

    /// A key cap from `x`, centred on `y`: its width. `arrow`: a chevron in place of text.
    fn key(&mut self, x: f32, y: f32, label: &str, arrow: Option<i32>) -> f32 {
        let w = match arrow {
            Some(_) => 24.0,
            None => (self.width(Face::Tiny, label) + 14.0).max(24.0),
        };
        self.rect((x, y - 12.0, x + w, y + 12.0), 6.0, KEY, 1.0);
        self.ring((x, y - 12.0, x + w, y + 12.0), 6.0, KEY_RIM);
        // The cap's lower lip.
        self.rect((x + 2.0, y + 10.0, x + w - 2.0, y + 12.0), 2.0, KEY_RIM, 0.6);
        match arrow {
            Some(dir) => self.chevron(x + w / 2.0, y - 0.5, 3.5, dir, LABEL),
            None => {
                let tw = self.width(Face::Tiny, label);
                self.text(Face::Tiny, x + (w - tw) / 2.0, y - 0.5, label, LABEL);
            }
        }
        w
    }

    /// A small outlined tag ending at `x`, centred on `y`: its width.
    fn tag_right(&mut self, x: f32, y: f32, label: &str, c: Rgb) -> f32 {
        let w = self.width(Face::Tiny, label) + 12.0;
        self.rect((x - w, y - 9.0, x, y + 9.0), 9.0, c, 0.14);
        self.ring((x - w, y - 9.0, x, y + 9.0), 9.0, c);
        self.text(Face::Tiny, x - w + 6.0, y, label, c);
        w
    }
}

// --- what the menu says --------------------------------------------------------------------------

/// A line of the menu's list.
enum Row<'a> {
    Setting { picked: bool, label: &'a str, value: &'a str, changed: bool, live: bool },
    Action { picked: bool, label: &'a str },
    /// A name and what it is set to, with no choice to step through (a key binding).
    Pair { picked: bool, label: &'a str, value: &'a str },
    Empty,
}

fn row(line: &str) -> Row<'_> {
    let picked = line.starts_with('>');
    let rest = line.get(2..).unwrap_or("");
    if rest.trim().is_empty() {
        return Row::Empty;
    }
    if let (Some(open), Some(close)) = (rest.find(" < "), rest.rfind(" >"))
        && close > open
    {
        let mark = &rest[close + 2..];
        return Row::Setting {
            picked,
            label: rest[..open].trim_end(),
            value: rest[open + 3..close].trim(),
            changed: mark.contains('*'),
            live: mark.contains("LIVE"),
        };
    }
    let rest = rest.trim();
    if let Some(gap) = rest.find("  ") {
        let (label, value) = (rest[..gap].trim(), rest[gap..].trim());
        if !label.is_empty() && !value.is_empty() {
            return Row::Pair { picked, label, value };
        }
    }
    Row::Action { picked, label: rest }
}

/// The French for what the menu says; else the English in sentence case.
fn fr(s: &str) -> String {
    let known = match s {
        // Settings.
        "FRAME GENERATION" => "Génération d'images",
        "FRAME GEN TYPE" => "Type de génération",
        "MFG UNLOCKER (MOD, RTX 20/30)" => "MFG Unlocker (mod, RTX 20 et 30)",
        "FRAME RATE CAP" => "Limite d'images par seconde",
        "FPS AT THE TOP" => "Compteur d'images",
        "STATS PANEL (F3)" => "Statistiques (F3)",
        "FULLSCREEN (NO BORDER)" => "Plein écran sans bordure",
        "MOUSE CAPTURE" => "Capture de la souris",
        "ENGLISH KEYBOARD" => "Clavier anglais",
        "SERIES X PICTURE" => "Image Series X",
        "DLSS MODEL" => "Modèle DLSS",
        "LIGHT ESTIMATE" => "Estimation de la lumière",
        "REFLECTION ESTIMATE" => "Estimation des reflets",
        "FOG CAP" => "Limite du brouillard",
        "RAY TRACING (SLOW, BROKEN)" => "Ray tracing (lent, instable)",
        "WATER LIGHT" => "Lumière de l'eau",
        "HEAT HAZE AND DECAL DEFRAG" => "Brume de chaleur et décalques",
        "EARLY DEPTH TEST" => "Test de profondeur anticipé",
        "SKIP BIG COPY-BACKS" => "Éviter les grosses recopies",
        "SOFT VIEWS (NO CUT FREEZES)" => "Vues souples (sans gel)",
        "TEXTURE NO WAIT" => "Textures sans attente",
        "RELAY (SPEED, TRIANGLES)" => "Relais (vitesse, triangles)",
        "CARD STEPS" => "Étapes sur la carte",
        "INDIRECT BATCH" => "Lots indirects",
        "CARD COMPARES FROM (KB)" => "Comparaisons sur la carte dès (Ko)",
        "CONSTANTS HEAP IN PLACE" => "Tas de constantes en place",
        // Values.
        "ON" => "Activé",
        "OFF" => "Désactivé",
        "NOT SET" => "Non défini",
        "QUALITY" => "Qualité",
        "BALANCED" => "Équilibré",
        "PERFORMANCE" => "Performance",
        "DLAA (NATIVE)" => "DLAA (natif)",
        "6X (MOST)" => "6× (maximum)",
        "AUTO" => "Auto",
        "FSR 3 (OLDER CARDS)" => "FSR 3 (cartes plus anciennes)",
        "NONE" => "Aucune",
        "30 (THE GAME)" => "30 (celle du jeu)",
        "SERIES X" => "Series X",
        "SERIES S (FASTER)" => "Series S (plus rapide)",
        "1080P TO 1440P" => "1080p vers 1440p",
        "DEFAULT" => "Par défaut",
        "0 OFF" => "0 (désactivé)",
        "LEFT OUT" => "Ignorés",
        "RUN (SLOWER, SMEARS)" => "Exécutés (plus lent)",
        // Actions.
        "SAVE AND RESTART NOW" => "Enregistrer et redémarrer",
        "SAVE FOR NEXT START" => "Enregistrer pour le prochain lancement",
        "PRELOAD SHADERS (RESTARTS THE GAME)" => "Précompiler les shaders (redémarre le jeu)",
        "RESET ALL TO PLAY DEFAULTS" => "Tout réinitialiser",
        "CHARACTER (TAB)" => "Personnage : repérer, masquer, avatar (Tab)",
        "SETTINGS FOR THIS PC (RESTARTS)" => "Réglages adaptés à ce PC (redémarre le jeu)",
        "CLOSE" => "Fermer",
        // About the line picked.
        "MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN." => "Compile tous les shaders à l'avance, puis relance le jeu.",
        "TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE." => "Cela peut être long, selon le matériel.",
        "A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD." => "Une mise à jour du portage peut demander de recommencer.",
        "A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS." => "Un mod tiers : la génération d'images DLSS sur RTX 20 et 30.",
        "ON: DOWNLOADED FROM ITS GITHUB AT THE NEXT START, THEN RUN." => "Activé, il est téléchargé depuis son GitHub au prochain lancement.",
        "NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF." => "NVIDIA ne le prend pas en charge : désactivez-le en cas de souci.",
        // VIctory-NVIDIA v2026.11.29 : réglages, pages et notes ajoutés.
        "SAVE AND RESTART" => "Enregistrer et redémarrer",
        "ENTER AGAIN: SAVE, CLOSE THE GAME AND CLEAR SHADERS" => "Entrée à nouveau : enregistrer, fermer le jeu et effacer les shaders",
        "BACK TO THE SETTINGS" => "Retour aux réglages",
        "ENTER AGAIN: IMPORT IT AND RESTART THE GAME" => "Entrée à nouveau : l'importer et relancer le jeu",
        "WHAT LIMITS FPS (F2)" => "Ce qui limite les FPS (F2)",
        "ULTRA PERFORMANCE" => "Ultra performance",
        "FSR 4 (EXPERIMENTAL)" => "FSR 4 (expérimental)",
        "FRAME GEN PAUSED IN MOVIES" => "Génération en pause pendant les vidéos",
        "FORCE 3X ON RTX 40 (MOD)" => "Forcer 3× sur RTX 40 (mod)",
        "CONTROLS" => "Commandes",
        "KEYBOARD" => "Clavier",
        "GAMEPAD" => "Manette",
        "DUALSENSE (NATIVE)" => "DualSense (natif)",
        "MOUSE AND KEYBOARD" => "Clavier et souris",
        "KEY BINDINGS" => "Touches",
        "ENTER OPENS" => "Entrée pour ouvrir",
        "VEHICLE AUTO-CENTER" => "Recentrage auto en véhicule",
        "GPU" => "Carte graphique",
        "SERIES S PICTURE" => "Image Series S",
        "1280X720 (THE GAME)" => "1280×720 (celle du jeu)",
        "640X360 (FASTEST)" => "640×360 (le plus rapide)",
        "AUTO (BY MODE)" => "Auto (selon le mode)",
        "GRAY SHADOW LIFT" => "Éclaircissement des ombres",
        "0% (OFF)" => "0 % (désactivé)",
        "100% (MAX)" => "100 % (maximum)",
        "NEUTRAL PROBE LIGHT" => "Lumière neutre",
        "RAY TRACING" => "Ray tracing",
        "FACE RELOCATION AND HEAT HAZE" => "Replacement des visages et brume",
        "REPAINTED TEXTURES" => "Textures repeintes",
        "EVERY FRAME" => "À chaque image",
        "EVERY 4 FRAMES" => "Toutes les 4 images",
        "CONSTANTS AFTER PLACED COPIES" => "Constantes après copies placées",
        "NARROW GPU BARRIERS" => "Barrières GPU étroites",
        "THIN LISTS" => "Listes fines",
        "JOIN PARTS" => "Regrouper les envois",
        "1 (OFF)" => "1 (désactivé)",
        "ASYNC SUBMIT (FRAME GEN WITHOUT THIN)" => "Envoi asynchrone (génération sans listes fines)",
        "CLEAR SHADER CACHE (RESTARTS THE GAME)" => "Effacer les shaders (redémarre le jeu)",
        "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)" => "Exporter la sauvegarde (dans SAVES)",
        "IMPORT SAVE (PICK FROM SAVES)" => "Importer une sauvegarde (depuis SAVES)",
        "TURN ON MOUSE AND KEYBOARD AND RESTART FIRST" => "Activez d'abord « Clavier et souris » et redémarrez",
        "COULD NOT SAVE BINDINGS.INI" => "Impossible d'enregistrer bindings.ini",
        "RESTART REQUIRED TO ENABLE FRAME GENERATION" => "Redémarrage nécessaire pour la génération d'images",
        "WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON" => "Préchauffé, mais la marque n'a pas pu être écrite : la partie continue",
        "SAVE FOLDERS NOT KNOWN IN THIS START" => "Dossiers de sauvegarde inconnus dans ce lancement",
        "NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET" => "Rien à exporter : le jeu n'a pas encore sauvegardé",
        "EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN" => "Export impossible : le dossier du jeu n'est pas modifiable",
        "NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST" => "Aucune sauvegarde à importer : mettez-en une dans SAVES",
        "IMPORT FAILED: NO SAVE IN THAT ZIP" => "Import impossible : pas de sauvegarde dans ce zip",
        "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE" => "Import impossible : zip abîmé ou qui n'est pas une sauvegarde",
        "IMPORTED, BUT THE RESTART FAILED: CLOSE THE GAME NOW" => "Importé, mais le redémarrage a échoué : fermez le jeu",
        "MOVE FORWARD" => "Avancer",
        "MOVE BACK" => "Reculer",
        "MOVE LEFT" => "Aller à gauche",
        "MOVE RIGHT" => "Aller à droite",
        "RT (SHOOT, ACCELERATE)" => "RT (tirer, accélérer)",
        "LT (AIM, BRAKE)" => "LT (viser, freiner)",
        "A (CONFIRM)" => "A (valider)",
        "B (BACK)" => "B (retour)",
        "Y (CAR IN OR OUT)" => "Y (monter ou descendre)",
        "LEFT STICK CLICK" => "Clic du stick gauche",
        "RIGHT STICK CLICK" => "Clic du stick droit",
        "MENU" => "Menu",
        "VIEW" => "Vue",
        "D-PAD UP" => "Croix haut",
        "D-PAD DOWN" => "Croix bas",
        "D-PAD LEFT" => "Croix gauche",
        "D-PAD RIGHT" => "Croix droite",
        "MOUSE SENSITIVITY" => "Sensibilité de la souris",
        // Notes.
        "SAVED. APPLIES AT THE NEXT START" => "Enregistré : appliqué au prochain lancement",
        "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME" => "Enregistré : appliqué quand victory.exe lance le jeu",
        "SAVED. ON NOW" => "Enregistré : actif tout de suite",
        "NO FOLDER FOR THE SETTINGS FILE" => "Aucun dossier pour le fichier de réglages",
        "COULD NOT SAVE THE SETTINGS FILE" => "Impossible d'enregistrer les réglages",
        "ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD" => "Entrée à nouveau : enregistrer, fermer le jeu et précompiler",
        "SAVED. START THE LAUNCHER AGAIN YOURSELF" => "Enregistré : relancez le jeu vous-même",
        "SAVED, BUT THE RESTART FAILED" => "Enregistré, mais le redémarrage a échoué",
        "NO SETTINGS FROM SIXM: START THE GAME FROM SIXM" => "Aucune recommandation : lancez le jeu depuis SixM",
        "RESET. PLAY DEFAULTS AT THE NEXT START" => "Réinitialisé : réglages par défaut au prochain lancement",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    // Picture sizes and multiples: 2560X1440, 2X.
    if s.bytes().all(|c| c.is_ascii_digit() || c == b'X') && s.contains('X') {
        return s.replace('X', "×");
    }
    sentence(s)
}

/// What the menu says of the line picked, three lines at most joined in one paragraph, in French.
const ABOUT_FR: &[(&str, &str)] = &[
    ("MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN. TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE. A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD.", "Compile tous les shaders à l'avance, puis relance le jeu. Cela peut être long selon le matériel. Une mise à jour du portage peut demander de recommencer."),
    ("DELETES THE SHADERS AND PIPELINES MADE SO FAR AND RESTARTS. THE FIRST START AFTER IT MAY MISS PARTS OF THE PICTURE: START ONCE MORE, OR PRELOAD SHADERS. SAVES ARE KEPT.", "Efface les shaders et pipelines déjà faits, puis relance. Le lancement suivant peut manquer des morceaux d'image : relancez une fois de plus, ou précompilez. Les sauvegardes sont gardées."),
    ("MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF GAME_SCARLETT_MASTER.EXE. SEND THAT ZIP TO SHARE IT. YOUR SAVE STAYS AS IT IS. GAME SETTINGS ARE LEFT OUT.", "Crée un zip de votre sauvegarde dans SAVES, à côté de game_scarlett_master.exe : envoyez-le pour la partager. Votre sauvegarde ne change pas ; les réglages du jeu ne sont pas inclus."),
    ("PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF GAME_SCARLETT_MASTER.EXE, THEN PRESS ENTER HERE AND PICK IT FROM THE LIST. YOUR GAME SETTINGS ARE KEPT.", "Mettez le zip d'une sauvegarde dans SAVES, à côté de game_scarlett_master.exe, puis Entrée ici et choisissez-le dans la liste. Vos réglages du jeu sont gardés."),
    ("THE SAVE ZIPS IN SAVES, IN THE GAME FOLDER, NEWEST FIRST. ENTER TWICE: THE GAME RESTARTS WITH THE SAVE PICKED. YOUR OLD SAVE IS ZIPPED INTO SAVES FIRST, SO IT IS KEPT.", "Les sauvegardes zippées de SAVES, dans le dossier du jeu, les plus récentes d'abord. Entrée deux fois : le jeu relance avec celle choisie. L'ancienne est d'abord zippée dans SAVES."),
    ("RTX 40: 3X DLSS FRAME GEN THROUGH MFG UNLOCKER (A MOD). NO FLIP METERING ON RTX 40: PACING IS LESS EVEN THAN 2X. IF THE CARD GIVES FEWER, 2X STAYS. APPLIES AT NEXT START.", "RTX 40 : génération d'images DLSS 3× grâce à MFG Unlocker (un mod). Sans cadencement matériel, le rythme est moins régulier qu'en 2×. Sinon 2× reste. Au prochain lancement."),
    ("A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS. ON: DOWNLOADED FROM ITS GITHUB, RUN WITH DLSS FRAME GEN. NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF.", "Un mod tiers : la génération d'images DLSS sur RTX 20 et 30. Activé, il est téléchargé depuis son GitHub. NVIDIA ne le prend pas en charge : désactivez-le en cas de souci."),
    ("NVIDIA DLSS FILES MISSING (ABOUT 70 MB FROM NVIDIA). IN VICTORY PLAY, SAVE AND RESTART NOW TO DOWNLOAD. FOR THE SCRIPT LAUNCHER, RUN GET-NVIDIA-DLSS.CMD.", "Fichiers DLSS de NVIDIA absents (environ 70 Mo). « Enregistrer et redémarrer » les télécharge. Avec le lanceur en script : Get-NVIDIA-DLSS.cmd."),
    ("RESTART REQUIRED TO ENABLE FRAME GENERATION: THIS RUN STARTED WITHOUT IT. SAVE AND RESTART NOW TURNS IT ON. AFTER THAT IT CHANGES, OR TURNS OFF, LIVE.", "Redémarrage nécessaire : cette partie a démarré sans génération d'images. « Enregistrer et redémarrer » l'allume ; ensuite elle se règle ou s'éteint en direct."),
    ("THE SIZE THE GAME RENDERS AT. THE PICTURE IS 1920X1080. OTHER THAN 720 NEEDS DLSS: 720 QUALITY, 626 BALANCED, 540 PERFORMANCE, 360 ULTRA PERF. NO DLAA: IT STOPS THE GAME.", "La taille de rendu du jeu ; l'image fait 1920×1080. Hors 720, il faut le DLSS : 720 Qualité, 626 Équilibré, 540 Performance, 360 Ultra performance. Pas de DLAA : il bloque le jeu."),
    ("BRIGHTENS DARK SCENE PIXELS BEFORE THE INTERFACE. 0% IS OFF, 100% IS THE MAXIMUM GRAY LIFT. APPLIES LIVE AND SAVES WITHOUT RESTARTING.", "Éclaircit les pixels sombres de la scène, sous l'interface. 0 % : désactivé, 100 % : le plus fort. S'applique en direct, sans redémarrer."),
    ("A LINE AT THE TOP SAYS WHAT HOLDS THE FRAME RATE BACK (THE CARD, THE CPU, SHADERS STILL BEING MADE) AND WHAT MAY HELP. F2 TURNS IT ON OR OFF WHILE YOU PLAY.", "Une ligne en haut dit ce qui freine les images par seconde (carte, processeur, shaders en cours) et ce qui peut aider. F2 l'affiche ou la cache en jouant."),
    ("NVIDIA DLSS: THE GAME DRAWS A SMALLER PICTURE AND DLSS UPSCALES IT. QUALITY LOOKS BEST, PERFORMANCE IS FASTER. NEEDS AN RTX CARD. OFF: THE PICTURE AS THE GAME DRAWS IT.", "NVIDIA DLSS : le jeu dessine une image plus petite que le DLSS agrandit. Qualité est le plus beau, Performance le plus rapide. Carte RTX requise. Désactivé : l'image du jeu telle quelle."),
    ("ADDS FRAMES MADE BETWEEN THE GAME FRAMES: SMOOTHER MOTION, A LITTLE MORE DELAY ON YOUR INPUT. 2X SHOWS TWICE THE FRAMES. 3X AND MORE NEED AN RTX 50 CARD (OR A MOD).", "Ajoute des images entre celles du jeu : mouvement plus fluide, un peu plus de latence. 2× double les images ; 3× et plus demandent une RTX 50 (ou un mod)."),
    ("WHICH FRAME GENERATION: DLSS ON RTX 40 AND LATER, OR AMD FSR 3 ON OLDER CARDS (2X ONLY). AUTO PICKS THE ONE YOUR CARD RUNS.", "Quelle génération d'images : DLSS sur RTX 40 et plus récentes, ou AMD FSR 3 sur les cartes plus anciennes (2× seulement). Auto choisit celle que la carte gère."),
    ("ON: FRAME GENERATION PAUSES WHILE THE GAME PLAYS A MOVIE. IN THE WORLD THE GAME WORKS ON A MOVIE NEARLY EVERY FRAME, SO ON MAY LEAVE FRAME GENERATION OFF THE WHOLE TIME.", "Activé : la génération d'images s'arrête pendant les vidéos. Dans le monde, le jeu en traite presque à chaque image : activé peut la laisser éteinte tout le temps."),
    ("THE MOST FRAMES A SECOND SHOWN. 30 IS WHAT THE GAME RUNS AT ON THE CONSOLE. A CAP KEEPS FRAMES EVEN AND THE CARD COOLER. NONE: AS MANY AS THE PC MAKES.", "Le maximum d'images par seconde. 30 : comme sur console. Une limite rend le rythme régulier et la carte plus fraîche. Aucune : autant que le PC en fait."),
    ("THE LINE AT THE TOP OF THE SCREEN WITH THE FRAME RATE AND THE TIME EACH FRAME TAKES.", "Le compteur en haut de l'écran : images par seconde et temps de chaque image."),
    ("A PANEL OF NUMBERS: FRAME TIMES, CARD AND MEMORY USE, WHAT WAS SKIPPED OR IS WAITED FOR. F3 TURNS IT ON OR OFF WHILE YOU PLAY.", "Un panneau de chiffres : temps des images, carte, mémoire, ce qui est sauté ou attendu. F3 l'affiche ou le cache en jouant."),
    ("ON: THE GAME FILLS THE SCREEN IN A WINDOW WITH NO BORDER. OFF: A NORMAL WINDOW YOU CAN MOVE AND RESIZE.", "Activé : le jeu remplit l'écran dans une fenêtre sans bordure. Désactivé : une fenêtre normale, à déplacer et redimensionner."),
    ("AUTO: CONTROLLER PROMPTS, KEYBOARD ONES WHEN MOUSE AND KEYBOARD IS ON. GAMEPAD, DUALSENSE: CONTROLLERS ONLY. KEYBOARD: THE GAME ALWAYS SEES THE KEYBOARD AND MOUSE.", "Auto : boutons de manette, ou touches si clavier et souris est activé. Manette, DualSense : manettes seulement. Clavier : le jeu voit toujours clavier et souris."),
    ("ON: THE MOUSE STAYS IN THE GAME WINDOW AND ITS POINTER IS HIDDEN WHILE YOU PLAY. OFF: THE POINTER STAYS FREE.", "Activé : la souris reste dans la fenêtre du jeu, pointeur caché en jouant. Désactivé : le pointeur reste libre."),
    ("ON: PLAY WITH A KEYBOARD AND MOUSE (THE KEYS ARE IN KEY BINDINGS), AND THE GAME SHOWS KEYBOARD PROMPTS. OFF: CONTROLLERS ONLY, WITH CONTROLLER PROMPTS.", "Activé : jouer au clavier et à la souris (touches dans « Touches »), le jeu affiche les touches. Désactivé : manettes seulement, avec leurs boutons."),
    ("ENTER OPENS THE LIST OF ACTIONS AND THEIR KEYS, TO PUT ANOTHER KEY OR MOUSE BUTTON ON ONE. NEEDS MOUSE AND KEYBOARD ON.", "Entrée ouvre la liste des actions et de leurs touches, pour en changer une. Demande « Clavier et souris » activé."),
    ("ON: THE GAME SWINGS THE CAMERA BACK BEHIND A VEHICLE YOU DRIVE. OFF: THE CAMERA STAYS WHERE YOU TURNED IT.", "Activé : la caméra revient derrière le véhicule conduit. Désactivé : elle reste où vous l'avez tournée."),
    ("ON: AN ENGLISH KEYBOARD LAYOUT IS USED IN THE GAME WINDOW, SO ANOTHER LANGUAGE INPUT DOES NOT TAKE THE KEYS.", "Activé : disposition de clavier anglaise dans le jeu, pour qu'une saisie d'une autre langue ne prenne pas les touches."),
    ("WHICH GRAPHICS CARD RUNS THE GAME, ON A PC WITH MORE THAN ONE. AUTO LETS WINDOWS AND THE GAME PICK.", "La carte graphique qui fait tourner le jeu, sur un PC qui en a plusieurs. Auto : Windows et le jeu choisissent."),
    ("WHICH CONSOLE THE GAME RUNS AS. SERIES X: MORE DETAIL AT A BIGGER SIZE. SERIES S: LESS DETAIL, SMALLER, FASTER ON SMALLER CARDS.", "La console imitée. Series X : plus de détails, image plus grande. Series S : moins de détails, plus petite, plus rapide sur les petites cartes."),
    ("THE SIZE THE GAME DRAWS AT AS A SERIES X. SMALLER IS FASTER. 1080P TO 1440P: DRAWN AT 1080P, SHOWN AT 1440P.", "La taille de rendu en Series X : plus petit est plus rapide. 1080p vers 1440p : dessiné en 1080p, affiché en 1440p."),
    ("THE DLSS MODEL THAT UPSCALES. DEFAULT: THE ONE THE GAME SHIPS WITH. AUTO: WHAT NVIDIA ADVISES FOR THE DLSS MODE. OR PICK ONE YOURSELF.", "Le modèle DLSS qui agrandit l'image. Par défaut : celui du jeu. Auto : celui que NVIDIA conseille pour le mode choisi. Ou choisissez-le."),
    ("LIGHT FOR PLACES THE GAME LIGHTS WITH ITS RAY TRACING, MADE WITHOUT IT. HIGHER IS BRIGHTER IN SHADE. OFF: NONE, SO ROOMS AND SHADOWS ARE DARKER.", "Une lumière pour ce que le jeu éclaire par ray tracing, faite sans lui. Plus haut : plus clair à l'ombre. Désactivé : pièces et ombres plus sombres."),
    ("ON: PLAIN GRAY LIGHT WHERE THE LIGHT ESTIMATE HAS NONE, IN PLACE OF A COLOURED CAST. NO EFFECT WITH RAY TRACING ON OR LIGHT ESTIMATE OFF.", "Activé : une lumière grise neutre là où l'estimation n'en a pas, au lieu d'une teinte. Sans effet avec le ray tracing ou l'estimation désactivée."),
    ("ON: REFLECTIONS GET A STAND-IN FOR WHAT THEY WOULD SHOW, IN PLACE OF THE SKY. IT CAN TAKE ODD COLOURS: OFF IF REFLECTIONS LOOK WRONG.", "Activé : les reflets montrent une approximation au lieu du ciel. Les couleurs peuvent être étranges : désactivez si les reflets semblent faux."),
    ("THE MOST LIGHT THE FOG AND HAZE MAY HAVE. LOWER KEEPS FOG FROM GLOWING TOO BRIGHT. NONE: AS THE GAME MAKES IT.", "La lumière maximale du brouillard et de la brume. Plus bas évite un brouillard trop lumineux. Aucune : comme le jeu le fait."),
    ("THE RAY TRACING OF THE GAME: LIGHT, SHADOWS, REFLECTIONS. LOOKS BEST, BUT SLOWER, AND IT NEEDS MORE CARD MEMORY. OFF: LIGHT ESTIMATE STANDS IN.", "Le ray tracing du jeu : lumière, ombres, reflets. Le plus beau, mais plus lent et plus gourmand en mémoire vidéo. Désactivé : l'estimation de la lumière le remplace."),
    ("ON: THE WATER GETS THE LIGHT OF ITS OWN DEPTH. OFF: THE WATER IS DARKER AND BLUER, A LITTLE FASTER.", "Activé : l'eau prend la lumière de sa profondeur. Désactivé : l'eau est plus sombre et plus bleue, un peu plus rapide."),
    ("LEFT OUT: TWO STEPS OF THE GAME ARE SKIPPED, THE FACE RELOCATION AND THE HEAT HAZE. FASTER, AND THEY BROKE THE PICTURE ON SOME CARDS. RUN: THE GAME DOES BOTH.", "Ignorés : deux étapes du jeu sont sautées, le replacement des visages et la brume de chaleur. Plus rapide, et elles abîmaient l'image sur certaines cartes. Exécutés : le jeu fait les deux."),
    ("ON: PIXELS HIDDEN BEHIND OTHERS ARE DROPPED BEFORE THEY ARE COLOURED, AS ON THE CONSOLE. FASTER. OFF IS FOR TESTS.", "Activé : les pixels cachés derrière d'autres sont écartés avant d'être colorés, comme sur console. Plus rapide. Désactivé : pour des tests."),
    ("ON: WHAT SHADERS WRITE INTO BIG BUFFERS STAYS ON THE CARD, NOT COPIED BACK TO THE PC EACH FRAME. FASTER. OFF ONLY TO TEST A MISSING PART OF THE PICTURE.", "Activé : ce que les shaders écrivent dans les gros tampons reste sur la carte, sans recopie à chaque image. Plus rapide. Désactivé : seulement pour tester un morceau d'image absent."),
    ("ON: MEMORY THE GAME MAPS TWICE IS KEPT AS COPIES, NOT AS WINDOWS VIEWS, WHICH FROZE THE GAME AT CUTS.", "Activé : la mémoire que le jeu projette deux fois est gardée en copies, pas en vues Windows, qui figeaient le jeu aux changements de plan."),
    ("ON: A TEXTURE STILL LOADING IS SHOWN WITH WHAT IS THERE, NOT WAITED FOR. FEWER STALLS, A BLURRY TEXTURE FOR A MOMENT.", "Activé : une texture en cours de chargement est affichée telle quelle, sans l'attendre. Moins d'à-coups, une texture floue un instant."),
    ("TEXTURES THE GAME PAINTS AGAIN WITHOUT SAYING SO ARE LOOKED AT THIS OFTEN. OFTENER SHOWS CHANGES SOONER, BUT COSTS TIME. OFF: THE USUAL CHECKS.", "Fréquence de vérification des textures que le jeu repeint sans le dire. Plus souvent montre les changements plus tôt, mais coûte du temps. Désactivé : les vérifications habituelles."),
    ("SENDS THE DRAWING OF THE GAME TO THE CARD FROM A THREAD OF OURS. HIGHER STAGES ARE FASTER, AND MAY SHOW BROKEN TRIANGLES ON SOME PCS: LOWER IT IF THEY DO.", "Envoie les dessins du jeu à la carte depuis un fil à part. Plus haut est plus rapide, mais peut montrer des triangles cassés sur certains PC : baissez alors."),
    ("STEPS THAT WAITED FOR THE CARD ON THE CPU ARE DONE ON THE CARD IN ORDER. HIGHER STAGES ARE FASTER: LOWER IT IF THE PICTURE BREAKS.", "Les étapes qui attendaient la carte côté processeur sont faites sur la carte, dans l'ordre. Plus haut est plus rapide : baissez si l'image se casse."),
    ("ON: A FILL THAT READS WHAT A COPY JUST WROTE TAKES IT FROM THE CARD, NOT AFTER A WAIT. FASTER ON SOME PCS.", "Activé : un remplissage qui lit ce qu'une copie vient d'écrire le prend sur la carte, sans attente. Plus rapide sur certains PC."),
    ("ON: THE WAITS BETWEEN GPU WORK COVER ONLY WHAT IS USED, NOT EVERYTHING. CAN BE FASTER. A TEST: OFF IF THE PICTURE BREAKS.", "Activé : les attentes entre travaux de la carte ne couvrent que ce qui sert. Peut être plus rapide. Un essai : désactivez si l'image se casse."),
    ("DRAWS THE GAME HAS THE CARD WORK OUT ARE SENT IN BATCHES. HIGHER STAGES BATCH MORE: FASTER. LOWER IT IF PARTS OF THE PICTURE GO MISSING.", "Les dessins que la carte calcule elle-même sont envoyés par lots. Plus haut regroupe plus : plus rapide. Baissez si des morceaux d'image manquent."),
    ("THE SMALLEST GAME BUFFER CHECKED FOR CHANGES ON THE CARD IN PLACE OF THE CPU. 64 CHECKS MORE OF THEM THERE: LESS CPU TIME, MORE CARD MEMORY.", "Le plus petit tampon dont les changements sont vérifiés sur la carte plutôt que par le processeur. 64 en vérifie plus là : moins de processeur, plus de mémoire vidéo."),
    ("ON: THE SMALL GRAPHICS HEAP OF THE GAME LIVES IN CARD MEMORY IN PLACE, NOT AS COPIES. A TEST: OFF IF THE PICTURE BREAKS.", "Activé : le petit tas graphique du jeu vit en place dans la mémoire vidéo, pas en copies. Un essai : désactivez si l'image se casse."),
    ("ON: THE DRAWING CALLS OF THE GAME ARE RECORDED ON OUR THREADS. USUALLY FASTER. FRAME GENERATION NEEDS IT, OR ASYNC SUBMIT.", "Activé : les appels de dessin du jeu sont enregistrés sur nos fils. Souvent plus rapide. La génération d'images en a besoin, ou de l'envoi asynchrone."),
    ("HOW MANY PARTS OF THE GAME WORK ARE SENT TO THE CARD AS ONE. 8 SENDS FEWER, BIGGER PIECES: LESS CPU TIME.", "Combien de morceaux du travail du jeu partent ensemble vers la carte. 8 envoie moins de morceaux, plus gros : moins de processeur."),
    ("ON: WORK FOR THE CARD IS SENT FROM A THREAD OF OURS, IN ORDER. LETS FRAME GENERATION RUN WITH THIN LISTS OFF.", "Activé : le travail de la carte part d'un fil à part, dans l'ordre. Permet la génération d'images avec « Listes fines » désactivé."),
    ("SAVES THESE SETTINGS AND STARTS THE GAME AGAIN WITH THEM. PROGRESS SINCE YOUR LAST GAME SAVE IS LOST.", "Enregistre ces réglages et relance le jeu avec eux. La progression depuis votre dernière sauvegarde est perdue."),
    ("SAVES THESE SETTINGS FOR THE NEXT START. EACH CHANGE IS SAVED AS YOU MAKE IT TOO: THIS ONLY MAKES SURE.", "Enregistre ces réglages pour le prochain lancement. Chaque changement l'est déjà : c'est une simple assurance."),
    ("DELETES YOUR SAVED SETTINGS: THE LAUNCHER DEFAULTS COME BACK AT THE NEXT START. YOUR GAME SAVES ARE KEPT.", "Efface vos réglages enregistrés : ceux par défaut reviennent au prochain lancement. Vos sauvegardes de jeu sont gardées."),
    ("CLOSES THIS MENU. CHANGES ARE SAVED AS YOU MAKE THEM.", "Ferme ce menu. Les changements sont enregistrés au fur et à mesure."),
    ("THE KEY OR MOUSE BUTTON PRESSED REPLACES THE LINE KEYS. ESC CANCELS. LEFT/RIGHT CHANGES THE SENSITIVITY. SAVED TO BINDINGS.INI AND USED AT ONCE.", "La touche ou le bouton de souris pressé remplace celui de la ligne. Échap annule. Gauche/Droite règle la sensibilité. Enregistré dans bindings.ini, actif tout de suite."),
];

/// The menu's lines about the line picked, in French: the whole paragraph if it is known, wrapped
/// again to the box, else line by line.
fn about_fr(lines: &[&str]) -> Vec<String> {
    let joined = lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    match ABOUT_FR.iter().find(|(en, _)| *en == joined) {
        Some((_, fr)) => vec![(*fr).to_owned()],
        None => lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).map(fr).collect(),
    }
}

/// `"SOME WORDS (RTX 40)"` as `"Some words (RTX 40)"`: names that stay in capitals stay so.
fn sentence(s: &str) -> String {
    const KEEP: [&str; 16] = ["DLSS", "DLAA", "FSR", "RTX", "MFG", "FPS", "FG", "GPU", "BVH", "HDR", "VRAM", "F1", "F3", "AMD", "NVIDIA", "VICTORY.EXE"];
    let mut out = String::with_capacity(s.len());
    let mut first = true;
    for (i, word) in s.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let bare = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        if KEEP.contains(&bare) || (bare.len() > 1 && bare.bytes().any(|c| c.is_ascii_digit())) {
            out.push_str(word);
        } else {
            for c in word.chars() {
                if first && c.is_alphabetic() {
                    out.extend(c.to_uppercase());
                    first = false;
                } else {
                    out.extend(c.to_lowercase());
                }
            }
        }
        first &= bare.is_empty();
    }
    out
}

// --- the two pictures ----------------------------------------------------------------------------

/// The menu: `lines` as the menu wrote them (a title, a help line, a blank, the list, a blank,
/// three lines about the line picked, a note and the link). `None`: lines it does not know.
fn menu<T: Text>(p: &mut Painter<'_, T>, lines: &[String]) -> Option<()> {
    let n = lines.len();
    // The settings, and the two lists they open (key bindings, saves to import).
    let title = match lines.first().map(String::as_str) {
        Some(t) if n >= 9 && t.starts_with("SETTINGS") => "Réglages",
        Some(t) if n >= 9 && t.starts_with("KEY BINDINGS") => "Touches",
        Some(t) if n >= 9 && t.starts_with("IMPORT SAVE") => "Importer une sauvegarde",
        _ => return None,
    };
    let rows: Vec<Row<'_>> = lines[3..n - 6].iter().map(|l| row(l)).collect();
    let raw: Vec<&str> = lines[n - 5..n - 2].iter().map(String::as_str).collect();
    let mut about: Vec<String> = about_fr(&raw);
    // The line SixM adds (settings for this PC): what SixM found on this PC and chose (`SIXM_PC`).
    let for_pc = rows.iter().any(|r| matches!(r, Row::Action { picked: true, label: FOR_PC }));
    if for_pc && about.is_empty() {
        let pc = std::env::var("SIXM_PC").unwrap_or_default();
        about = pc.split('|').map(str::trim).filter(|l| !l.is_empty()).take(3).map(str::to_owned).collect();
        if about.is_empty() {
            about.push("Lancez le jeu depuis SixM pour qu'il choisisse les réglages de ce PC.".to_owned());
        }
    }
    let (note, link) = (lines[n - 2].trim(), lines[n - 1].trim());
    let (w, h) = (PANEL.0 as f32, PANEL.1 as f32);

    frame(p, title, false, if title == "Réglages" { "Chaque changement est enregistré tout de suite" } else { "Échap : retour aux réglages" });

    // The list.
    let mut was_setting = false;
    for (i, r) in rows.iter().take(MAX_ROWS).enumerate() {
        let top = ROWS_TOP + i as f32 * ROW;
        let y = top + ROW / 2.0;
        match *r {
            Row::Setting { picked, label, value, changed, live } => {
                if picked {
                    picked_row(p, top);
                }
                p.text(Face::Label, PAD + 4.0, y, &fr(label), if picked { TEXT } else { LABEL });
                let x0 = value_pill(p, y, &fr(value), picked);
                let mut x = x0 - 10.0;
                if live {
                    x -= p.tag_right(x, y, "DIRECT", LIVE) + 8.0;
                }
                if changed {
                    p.rect((x - 8.0, y - 4.0, x, y + 4.0), 4.0, CHANGED, 1.0);
                }
                was_setting = true;
            }
            Row::Action { picked, label } => {
                if was_setting {
                    p.rect((PAD, top + 0.5, w - PAD, top + 1.5), 0.0, DIVIDER, 1.0);
                }
                if picked {
                    p.rect((PAD - 12.0, top + 3.0, w - PAD + 12.0, top + ROW - 1.0), 8.0, ACCENT, 0.13);
                    p.rect((PAD - 12.0, top + 9.0, PAD - 9.0, top + ROW - 7.0), 1.5, ACCENT, 1.0);
                }
                let ink = match label {
                    "SAVE AND RESTART NOW" => ACCENT,
                    "RESET ALL TO PLAY DEFAULTS" => DANGER,
                    FOR_PC => LIVE,
                    CHARACTER => ACCENT,
                    _ if picked => TEXT,
                    _ => LABEL,
                };
                p.text(Face::Strong, PAD + 4.0, y + 1.0, &fr(label), ink);
                p.chevron(w - PAD - 8.0, y + 1.0, 4.0, 1, if picked { TEXT } else { FAINT });
                was_setting = false;
            }
            Row::Pair { picked, label, value } => {
                if picked {
                    picked_row(p, top);
                }
                p.text(Face::Label, PAD + 4.0, y, &fr(label), if picked { TEXT } else { LABEL });
                let shown = fr(value);
                let pw = p.width(Face::Value, &shown) + 28.0;
                let (x1, x0) = (w - PAD - 2.0, w - PAD - 2.0 - pw);
                p.rect((x0, y - 11.0, x1, y + 11.0), 6.0, if picked { ACCENT } else { PILL }, 1.0);
                p.text(Face::Value, x0 + 14.0, y - 0.5, &shown, if picked { ON_ACCENT } else { TEXT });
                was_setting = true;
            }
            Row::Empty => {}
        }
    }
    // More above or below the lines shown.
    let first_label = rows.iter().find_map(|r| if let Row::Setting { label, .. } = r { Some(*label) } else { None });
    let last_action = rows.iter().rev().find_map(|r| match r {
        Row::Action { label, .. } => Some(*label),
        Row::Setting { .. } | Row::Pair { .. } => Some(""),
        Row::Empty => None,
    });
    let shown = rows.len().min(MAX_ROWS) as f32;
    if title == "Réglages" && first_label.is_some_and(|l| l != FIRST_SETTING) && matches!(rows.first(), Some(Row::Setting { .. })) {
        p.chevron(w - 13.0, ROWS_TOP + 8.0, 4.0, -2, MUTED);
    }
    if title == "Réglages" && last_action.is_some_and(|l| l != "CLOSE") {
        p.chevron(w - 13.0, ROWS_TOP + shown * ROW - 8.0, 4.0, 2, MUTED);
    }

    // About the line picked, else the keys.
    let ib = about_box(p, &about);

    // The note: what was just done, else what the marks mean.
    let y = ib + 24.0;
    if (note.starts_with("* = CHANGED") || note.is_empty()) && title != "Réglages" {
        // The lists: nothing to explain under them.
    } else if let Some(count) = note.strip_suffix(" IN SAVES") {
        p.rect((PAD + 1.0, y - 5.0, PAD + 11.0, y + 5.0), 5.0, LIVE, 1.0);
        p.text(Face::Small, PAD + 18.0, y, &format!("{count} sauvegarde(s) dans SAVES"), TEXT);
    } else if note.starts_with("* = CHANGED") || note.is_empty() {
        p.rect((PAD + 2.0, y - 4.0, PAD + 10.0, y + 4.0), 4.0, CHANGED, 1.0);
        let mut x = PAD + 18.0;
        x += p.text(Face::Small, x, y, "Modifié : appliqué au prochain lancement", MUTED) + 24.0;
        let tag = p.width(Face::Tiny, "DIRECT") + 12.0;
        p.tag_right(x + tag, y, "DIRECT", LIVE);
        p.text(Face::Small, x + tag + 8.0, y, "appliqué tout de suite", MUTED);
    } else {
        let colour = if ["COULD NOT", "FAILED", "NO FOLDER", "NOTHING TO", "NO SAVE", "CANNOT"].iter().any(|k| note.contains(k)) {
            DANGER
        } else if note.starts_with("ENTER AGAIN") || note.starts_with("RESTART REQUIRED") || note.starts_with("TURN ON") {
            CHANGED
        } else {
            ACCENT
        };
        p.rect((PAD + 1.0, y - 5.0, PAD + 11.0, y + 5.0), 5.0, colour, 1.0);
        // « MOVE BACK: S » (a key just bound): the name in French, the key as it is.
        let said = match note.split_once(": ") {
            Some((name, key)) if fr(note) == sentence(note) && !key.contains(' ') => format!("{} : {key}", fr(name)),
            _ => fr(note),
        };
        let note = p.fit(Face::Small, &said, w - 2.0 * PAD - 18.0);
        p.text(Face::Small, PAD + 18.0, y, &note, TEXT);
    }

    // Footer.
    p.rect((PAD, h - 34.0, w - PAD, h - 33.0), 0.0, DIVIDER, 1.0);
    p.text(Face::Tiny, PAD, h - 17.0, &link.to_ascii_lowercase(), FAINT);
    p.text_right(Face::Tiny, w - PAD, h - 17.0, "SIXM", FAINT);
    Some(())
}

/// The panel, its header (title, the two tabs, the keys that close it) and the line under it.
fn frame<T: Text>(p: &mut Painter<'_, T>, title: &str, character: bool, subtitle: &str) {
    let w = PANEL.0 as f32;
    p.canvas.gradient(BG_TOP, BG_BOTTOM);
    p.ring((0.0, 0.0, w, PANEL.1 as f32), RADIUS, BORDER);
    // A thin accent across the top, fading out to the right.
    for i in 0..24 {
        let a = 1.0 - i as f32 / 24.0;
        p.rect((w * i as f32 / 24.0, 0.0, w * (i + 1) as f32 / 24.0, 3.0), 0.0, ACCENT, a * a);
    }
    p.text(Face::Title, PAD, 36.0, title, TEXT);
    let close = p.width(Face::Small, "Fermer");
    p.text_right(Face::Small, w - PAD, 36.0, "Fermer", MUTED);
    let esc = p.width(Face::Tiny, "ÉCHAP") + 14.0;
    p.key(w - PAD - close - 10.0 - esc, 36.0, "ÉCHAP", None);
    let f1 = p.width(Face::Tiny, "F1") + 14.0;
    p.key(w - PAD - close - 10.0 - esc - 6.0 - f1.max(24.0), 36.0, "F1", None);
    // The tabs: Tab goes from one to the other.
    let mut x = PAD;
    for (label, on) in [("Réglages", !character), ("Personnage", character)] {
        let tw = p.text(Face::Strong, x, 68.0, label, if on { TEXT } else { MUTED });
        if on {
            p.rect((x, 80.0, x + tw, 83.0), 1.5, ACCENT, 1.0);
        }
        x += tw + 22.0;
    }
    x += p.key(x - 6.0, 68.0, "TAB", None) + 2.0;
    let room = w - PAD - x - 12.0;
    let sub = p.fit(Face::Small, subtitle, room);
    p.text_right(Face::Small, w - PAD, 68.0, &sub, MUTED);
    p.rect((PAD, 83.0, w - PAD, 84.0), 0.0, DIVIDER, 1.0);
}

/// A row's highlight when it is picked.
fn picked_row<T: Text>(p: &mut Painter<'_, T>, top: f32) {
    let w = PANEL.0 as f32;
    p.rect((PAD - 12.0, top + 1.0, w - PAD + 12.0, top + ROW - 1.0), 8.0, ACCENT, 0.13);
    p.rect((PAD - 12.0, top + 7.0, PAD - 9.0, top + ROW - 7.0), 1.5, ACCENT, 1.0);
}

/// A value in its pill at the right of a row, centred on `y`: the pill's left edge.
fn value_pill<T: Text>(p: &mut Painter<'_, T>, y: f32, shown: &str, picked: bool) -> f32 {
    let w = PANEL.0 as f32;
    let pw = (p.width(Face::Value, shown) + 56.0).max(150.0);
    let (x1, x0) = (w - PAD - 2.0, w - PAD - 2.0 - pw);
    let (fill, ink, arrows) = if picked { (ACCENT, ON_ACCENT, ON_ACCENT) } else { (PILL, TEXT, FAINT) };
    p.rect((x0, y - 11.0, x1, y + 11.0), 11.0, fill, 1.0);
    p.chevron(x0 + 14.0, y, 4.0, -1, arrows);
    p.chevron(x1 - 14.0, y, 4.0, 1, arrows);
    let tw = p.width(Face::Value, shown);
    p.text(Face::Value, x0 + (pw - tw) / 2.0, y - 0.5, shown, ink);
    x0
}

/// The box under the list: `about` lines, else the keys.
fn about_box<T: Text>(p: &mut Painter<'_, T>, about: &[String]) -> f32 {
    let w = PANEL.0 as f32;
    let (it, ib) = (ROWS_TOP + MAX_ROWS as f32 * ROW + 12.0, ROWS_TOP + MAX_ROWS as f32 * ROW + 92.0);
    if !about.is_empty() {
        p.rect((PAD, it, w - PAD, ib), 10.0, INFO, 1.0);
        p.rect((PAD, it + 10.0, PAD + 3.0, ib - 10.0), 1.5, LIVE, 1.0);
        let gap = 22.0;
        let room = w - 2.0 * PAD - 32.0;
        let about = p.wrap(Face::Small, about, room, 3);
        let start = (it + ib) / 2.0 - gap * (about.len() as f32 - 1.0) / 2.0;
        for (i, l) in about.iter().enumerate() {
            let line = p.fit(Face::Small, l, room);
            p.text(Face::Small, PAD + 18.0, start + i as f32 * gap, &line, LABEL);
        }
    } else {
        let y = (it + ib) / 2.0;
        let groups: [(&[(&str, Option<i32>)], &str); 3] = [
            (&[("", Some(-2)), ("", Some(2))], "Choisir"),
            (&[("", Some(-1)), ("", Some(1))], "Modifier"),
            (&[("ENTRÉE", None)], "Valider"),
        ];
        let mut total = 0.0;
        for (keys, label) in groups {
            for (k, arrow) in keys {
                total += if arrow.is_some() { 24.0 } else { p.width(Face::Tiny, k) + 14.0 } + 4.0;
            }
            total += 4.0 + p.width(Face::Small, label) + 28.0;
        }
        let mut x = (w - total + 28.0) / 2.0;
        for (keys, label) in groups {
            for (k, arrow) in keys {
                x += p.key(x, y, k, *arrow) + 4.0;
            }
            x += 4.0;
            x += p.text(Face::Small, x, y, label, MUTED) + 28.0;
        }
    }
    ib
}

/// The "Personnage" page (`crate::sixm_character`): its rows, what is said of the one picked, a note.
fn character_page<T: Text>(p: &mut Painter<'_, T>) -> Option<()> {
    let view = crate::sixm_character::view();
    let (w, h) = (PANEL.0 as f32, PANEL.1 as f32);
    frame(p, "Personnage", true, &view.subtitle);
    let first = view.rows.iter().position(|r| r.picked).unwrap_or(0).saturating_sub(MAX_ROWS - 3).min(view.rows.len().saturating_sub(MAX_ROWS));
    for (i, r) in view.rows.iter().skip(first).take(MAX_ROWS).enumerate() {
        let top = ROWS_TOP + i as f32 * ROW;
        let y = top + ROW / 2.0;
        if r.picked {
            picked_row(p, top);
        }
        let ink = match r.tone {
            1 => ACCENT,
            2 => DANGER,
            _ if r.picked => TEXT,
            _ => LABEL,
        };
        let mut x = PAD + 4.0;
        if let Some(ticked) = r.ticked {
            p.rect((x, y - 8.0, x + 16.0, y + 8.0), 4.0, if ticked { ACCENT } else { PILL }, 1.0);
            p.ring((x, y - 8.0, x + 16.0, y + 8.0), 4.0, if ticked { ACCENT } else { KEY_RIM });
            if ticked {
                p.rect((x + 4.0, y - 4.0, x + 12.0, y + 4.0), 2.0, ON_ACCENT, 1.0);
            }
            x += 26.0;
        }
        match &r.value {
            Some(v) => {
                p.text(Face::Label, x, y, &r.label, if r.picked { TEXT } else { LABEL });
                value_pill(p, y, v, r.picked);
            }
            None => {
                let face = if r.ticked.is_some() { Face::Label } else { Face::Strong };
                p.text(face, x, y + 1.0, &r.label, ink);
                if r.ticked.is_none() {
                    p.chevron(w - PAD - 8.0, y + 1.0, 4.0, 1, if r.picked { TEXT } else { FAINT });
                }
            }
        }
    }
    if first > 0 {
        p.chevron(w - 13.0, ROWS_TOP + 8.0, 4.0, -2, MUTED);
    }
    if first + MAX_ROWS < view.rows.len() {
        p.chevron(w - 13.0, ROWS_TOP + MAX_ROWS as f32 * ROW - 8.0, 4.0, 2, MUTED);
    }
    let ib = about_box(p, &view.about);
    let y = ib + 24.0;
    if !view.note.is_empty() {
        p.rect((PAD + 1.0, y - 5.0, PAD + 11.0, y + 5.0), 5.0, ACCENT, 1.0);
        let note = p.fit(Face::Small, &view.note, w - 2.0 * PAD - 18.0);
        p.text(Face::Small, PAD + 18.0, y, &note, TEXT);
    }
    p.rect((PAD, h - 34.0, w - PAD, h - 33.0), 0.0, DIVIDER, 1.0);
    p.text(Face::Tiny, PAD, h - 17.0, "votre personnage est repéré par ses dessins, sur ce pc seulement", FAINT);
    p.text_right(Face::Tiny, w - PAD, h - 17.0, "SIXM", FAINT);
    Some(())
}

/// A line of text in a pill at the top (`SIXM <text>`: SixM's own, such as a capture's count down).
fn banner<T: Text>(p: &mut Painter<'_, T>, text: &str) -> Option<(f32, f32)> {
    let h = 34.0;
    let w = (p.width(Face::Line, text) + 52.0).min(p.canvas.w as f32 / p.k);
    p.rect((0.0, 0.0, w, h), h / 2.0, BG_BOTTOM, 1.0);
    p.ring((0.0, 0.0, w, h), h / 2.0, LIVE);
    p.rect((16.0, h / 2.0 - 5.0, 26.0, h / 2.0 + 5.0), 5.0, LIVE, 1.0);
    let fitted = p.fit(Face::Line, text, w - 52.0);
    p.text(Face::Line, 36.0, h / 2.0 - 0.5, &fitted, TEXT);
    Some((w, h))
}

/// Where the open menu goes (`free`: the room around it): in the middle, or to the left while the
/// "Personnage" page shows a candidate, to leave the player seen.
pub(super) fn place(scale: u32, free: (u32, u32)) -> (u32, u32) {
    if ACTIVE.load(Ordering::Relaxed) && crate::sixm_character::aside() {
        return ((24 * scale / 2).min(free.0), free.1 / 2);
    }
    (free.0 / 2, free.1 / 2)
}

/// The frame-rate line (`FPS: 58.3  FG: 116.6`) as a pill: its size at scale 2.
fn pill<T: Text>(p: &mut Painter<'_, T>, line: &str) -> Option<(f32, f32)> {
    let parts: Vec<(&str, &str)> = line.split("  ").filter_map(|part| part.split_once(": ")).collect();
    if parts.is_empty() {
        return None;
    }
    let fps: f32 = parts[0].1.parse().unwrap_or(0.0);
    let dot = if fps >= 50.0 { ACCENT } else if fps >= 25.0 { CHANGED } else { DANGER };
    let h = 30.0;
    let mut w = 14.0 + 8.0 + 8.0;
    for (i, (k, v)) in parts.iter().enumerate() {
        w += p.width(Face::Tiny, k) + 6.0 + p.width(Face::Line, v) + if i + 1 < parts.len() { 16.0 } else { 0.0 };
    }
    w += 14.0;
    if (w * p.k) as usize > p.canvas.w || (h * p.k) as usize > p.canvas.h {
        return None;
    }
    p.rect((0.0, 0.0, w, h), h / 2.0, BG_BOTTOM, 1.0);
    p.ring((0.0, 0.0, w, h), h / 2.0, BORDER);
    p.rect((14.0, h / 2.0 - 4.0, 22.0, h / 2.0 + 4.0), 4.0, dot, 1.0);
    let mut x = 30.0;
    for (i, (k, v)) in parts.iter().enumerate() {
        x += p.text(Face::Tiny, x, h / 2.0, k, MUTED) + 6.0;
        x += p.text(Face::Line, x, h / 2.0 - 0.5, v, TEXT);
        if i + 1 < parts.len() {
            p.rect((x + 7.0, h / 2.0 - 1.0, x + 9.0, h / 2.0 + 1.0), 1.0, FAINT, 1.0);
            x += 16.0;
        }
    }
    Some((w, h))
}

/// Paints `lines` (the menu's, or the frame-rate line alone) into `canvas`: the part painted, in
/// pixels, or `None` if they are not lines this skin knows.
fn render<T: Text>(canvas: &mut Canvas, text: &mut T, scale: u32, lines: &[String]) -> Option<(usize, usize)> {
    let mut p = Painter { canvas, text, k: scale as f32 / 2.0 };
    if lines.first().is_some_and(|l| l == "SIXM CHARACTER") {
        character_page(&mut p)?;
        return Some((p.canvas.w, p.canvas.h));
    }
    if let [line] = lines {
        let (w, h) = match line.strip_prefix("SIXM ") {
            Some(text) => banner(&mut p, text)?,
            None => pill(&mut p, line)?,
        };
        let (w, h) = (((w * p.k).ceil() as usize).min(p.canvas.w), ((h * p.k).ceil() as usize).min(p.canvas.h));
        LINE.store((w as u64) << 32 | h as u64, Ordering::Relaxed);
        return Some((w, h));
    }
    menu(&mut p, lines)?;
    Some((p.canvas.w, p.canvas.h))
}

// --- on Windows: GDI's text, the swap chain's formats ---------------------------------------------

#[cfg(windows)]
pub(super) use gdi::paint;

#[cfg(windows)]
mod gdi {
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    use windows::Win32::Foundation::{COLORREF, SIZE};
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::w;

    use super::{ACTIVE, Canvas, Face, Rgb, Text, render, size};

    /// A memory DC with a picture of the box's size selected, and the faces at one scale.
    struct Gdi {
        scale: u32,
        dc: HDC,
        bitmap: HBITMAP,
        bits: *mut u32,
        fonts: Vec<HFONT>,
    }

    // SAFETY: GDI objects of this process, used under the mutex only.
    unsafe impl Send for Gdi {}

    impl Gdi {
        fn new(scale: u32) -> Option<Gdi> {
            let (w, h) = size(scale);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            // SAFETY: plain GDI creation calls; every object made is kept in `Gdi` and freed by its drop.
            unsafe {
                let dc = CreateCompatibleDC(None);
                if dc.is_invalid() {
                    return None;
                }
                let mut bits = std::ptr::null_mut();
                let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                    let _ = DeleteDC(dc);
                    return None;
                };
                SelectObject(dc, bitmap.into());
                SetBkMode(dc, TRANSPARENT);
                let k = scale as f32 / 2.0;
                let fonts = Face::ALL
                    .iter()
                    .map(|f| {
                        let (px, bold) = f.style();
                        let face = if bold { w!("Segoe UI Semibold") } else { w!("Segoe UI") };
                        CreateFontW(
                            -((px * k).round().max(6.0) as i32),
                            0,
                            0,
                            0,
                            if bold { FW_SEMIBOLD.0 as i32 } else { FW_NORMAL.0 as i32 },
                            0,
                            0,
                            0,
                            DEFAULT_CHARSET,
                            OUT_DEFAULT_PRECIS,
                            CLIP_DEFAULT_PRECIS,
                            ANTIALIASED_QUALITY,
                            0,
                            face,
                        )
                    })
                    .collect();
                let gdi = Gdi { scale, dc, bitmap, bits: bits.cast(), fonts };
                if gdi.bits.is_null() || gdi.fonts.iter().any(|f| f.is_invalid()) {
                    return None;
                }
                Some(gdi)
            }
        }

        fn select(&self, face: Face) {
            let i = Face::ALL.iter().position(|f| *f == face).unwrap_or(0);
            // SAFETY: our DC and font.
            unsafe { SelectObject(self.dc, self.fonts[i].into()) };
        }
    }

    impl Drop for Gdi {
        fn drop(&mut self) {
            // SAFETY: the objects made in `new`, freed once; the DC first lets go of the picture.
            unsafe {
                let _ = DeleteDC(self.dc);
                let _ = DeleteObject(self.bitmap.into());
                for f in &self.fonts {
                    let _ = DeleteObject((*f).into());
                }
            }
        }
    }

    impl Text for Gdi {
        fn measure(&mut self, face: Face, s: &str) -> (f32, f32) {
            self.select(face);
            let text: Vec<u16> = s.encode_utf16().collect();
            let mut out = SIZE::default();
            // SAFETY: our DC; room for the answer.
            let _ = unsafe { GetTextExtentPoint32W(self.dc, &text, &mut out) };
            (out.cx as f32, out.cy as f32)
        }

        fn draw(&mut self, _canvas: &mut Canvas, face: Face, x: f32, y: f32, s: &str, c: Rgb) {
            self.select(face);
            let text: Vec<u16> = s.encode_utf16().collect();
            // SAFETY: our DC, drawing into our picture; flushed before the picture is touched again.
            unsafe {
                SetTextColor(self.dc, COLORREF(u32::from(c.2) << 16 | u32::from(c.1) << 8 | u32::from(c.0)));
                let _ = TextOutW(self.dc, x as i32, y as i32, &text);
                let _ = GdiFlush();
            }
        }
    }

    static GDI: Mutex<Option<Gdi>> = Mutex::new(None);

    /// The picture of `lines` in `format`, rows `pitch` bytes apart, for the box of `size(scale)`;
    /// `None`: the menu draws its own.
    pub(in super::super) fn paint(lines: &[String], scale: u32, format: DXGI_FORMAT, pitch: usize) -> Option<Vec<u8>> {
        let picture = (|| {
            let bytes = match format {
                DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R10G10B10A2_UNORM => 4,
                DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
                _ => return None,
            };
            let mut gdi = GDI.lock().unwrap_or_else(|e| e.into_inner());
            if gdi.as_ref().is_none_or(|g| g.scale != scale) {
                *gdi = None;
                *gdi = Gdi::new(scale);
            }
            let g = gdi.as_mut()?;
            let (w, h) = size(scale);
            let (w, h) = (w as usize, h as usize);
            if pitch < w * bytes {
                return None;
            }
            let mut canvas = Canvas { w, h, px: g.bits };
            let (pw, ph) = render(&mut canvas, g, scale, lines)?;
            let mut out = vec![0u8; pitch * h];
            let half = halves();
            for y in 0..ph {
                let row = &mut out[y * pitch..y * pitch + pw * bytes];
                for x in 0..pw {
                    let Rgb(r, gr, b) = canvas.get(x, y);
                    let at = x * bytes;
                    match format {
                        DXGI_FORMAT_B8G8R8A8_UNORM => row[at..at + 4].copy_from_slice(&[b, gr, r, 0xFF]),
                        DXGI_FORMAT_R8G8B8A8_UNORM => row[at..at + 4].copy_from_slice(&[r, gr, b, 0xFF]),
                        DXGI_FORMAT_R10G10B10A2_UNORM => {
                            let ten = |v: u8| (u32::from(v) * 1023 + 127) / 255;
                            row[at..at + 4].copy_from_slice(&(ten(r) | ten(gr) << 10 | ten(b) << 20 | 3 << 30).to_le_bytes());
                        }
                        _ => {
                            for (i, v) in [half[usize::from(r)], half[usize::from(gr)], half[usize::from(b)], 0x3C00].into_iter().enumerate() {
                                row[at + 2 * i..at + 2 * i + 2].copy_from_slice(&v.to_le_bytes());
                            }
                        }
                    }
                }
            }
            Some(out)
        })();
        ACTIVE.store(picture.is_some(), Ordering::Relaxed);
        if picture.is_none() {
            tracing::debug!("settings menu: SixM's look unavailable, the menu's own box is drawn");
        }
        picture
    }

    /// Each 8-bit sRGB value as a linear half float (the 16-bit swap chain's values are linear).
    fn halves() -> [u16; 256] {
        let mut out = [0u16; 256];
        for (i, v) in out.iter_mut().enumerate() {
            let c = i as f32 / 255.0;
            let linear = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
            *v = half(linear);
        }
        out
    }

    /// A float from 0 to 1 as a half float (smaller than a half's smallest normal: 0).
    fn half(v: f32) -> u16 {
        if v < 6.2e-5 {
            return 0;
        }
        let bits = v.to_bits();
        let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
        let mant = (bits >> 13) & 0x3FF;
        let round = (bits >> 12) & 1;
        ((exp as u32) << 10 | mant) as u16 + round as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_read_as_the_menu_writes_them() {
        match row("> DLSS                        < QUALITY > *LIVE") {
            Row::Setting { picked, label, value, changed, live } => {
                assert!(picked && changed && live);
                assert_eq!((label, value), ("DLSS", "QUALITY"));
            }
            _ => panic!("a setting"),
        }
        match row("  FPS AT THE TOP              < ON > LIVE") {
            Row::Setting { picked, changed, live, .. } => assert!(!picked && !changed && live),
            _ => panic!("a setting"),
        }
        assert!(matches!(row("> SAVE FOR NEXT START"), Row::Action { picked: true, label: "SAVE FOR NEXT START" }));
        assert!(matches!(row(""), Row::Empty));
    }

    #[test]
    fn the_lines_about_a_setting_are_said_in_french_as_one_paragraph() {
        let about = about_fr(&["CLOSES THIS MENU. CHANGES ARE SAVED", "", "AS YOU MAKE THEM."]);
        assert_eq!(about, vec!["Ferme ce menu. Les changements sont enregistrés au fur et à mesure.".to_owned()]);
        assert_eq!(about_fr(&["SOMETHING NEW.", ""]), vec!["Something new.".to_owned()]);
        assert!(matches!(row("> MOVE BACK                   S"), Row::Pair { picked: true, label: "MOVE BACK", value: "S" }));
    }

    #[test]
    fn unknown_words_are_in_sentence_case() {
        assert_eq!(fr("NEW DLSS THING (RTX 40)"), "New DLSS thing (RTX 40)");
        assert_eq!(fr("2560X1440"), "2560×1440");
        assert_eq!(fr("ON"), "Activé");
    }

    #[test]
    fn the_corners_are_left_out_and_the_rest_copied_once() {
        ACTIVE.store(true, Ordering::Relaxed);
        let (w, h) = size(2);
        let parts = pieces(w, h, 2, false);
        let mut seen = vec![0u8; (w * h) as usize];
        for (l, t, r, b) in &parts {
            for y in *t..*b {
                for x in *l..*r {
                    seen[(y * w + x) as usize] += 1;
                }
            }
        }
        assert!(seen.iter().all(|&n| n <= 1));
        assert_eq!(seen[0], 0, "corner left out");
        assert_eq!(seen[(h / 2 * w) as usize], 1, "edge copied");
        assert_eq!(seen[(h / 2 * w + w / 2) as usize], 1, "middle copied");
        ACTIVE.store(false, Ordering::Relaxed);
        assert_eq!(pieces(w, h, 2, false), vec![(0, 0, w, h)]);
    }
}
