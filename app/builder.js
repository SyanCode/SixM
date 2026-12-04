import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFile, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const REPO = 'https://github.com/Marvisak/VIctory.git';
/** Commit installé par défaut : compilé et vérifié avec cette version de SixM. */
export const PINNED = '13f91caee25f2fdf2c062be5f7a27f058e51cbca';
const MODULE = fileURLToPath(new URL('../integrations/victory/sixm-bridge', import.meta.url));
const SKIN = fileURLToPath(new URL('../integrations/victory/menu-skin/skin.rs', import.meta.url));
const CHARACTER = fileURLToPath(new URL('../integrations/victory/menu-skin/character.rs', import.meta.url));
const NEEDED_GB = 5; // mesuré : 0,4 Go de compilation, plus la version de Rust épinglée par VIctory
const MAX_LOG = 400;
const MAX_REPORT = 1 << 20; // journal copié : le dernier Mio
const VERSION = JSON.parse(fs.readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version;
const SHA = /^[0-9a-f]{40}$/;

const PACKAGES = {
  git: { id: 'Git.Git', url: 'https://git-scm.com/download/win' },
  rust: { id: 'Rustlang.Rustup', url: 'https://rustup.rs' },
  msvc: {
    id: 'Microsoft.VisualStudio.2022.BuildTools', url: 'https://visualstudio.microsoft.com/visual-cpp-build-tools/',
    extra: ['--override', '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'],
  },
};

/**
 * Filtre du journal de cargo : les avertissements du compilateur sur le code du portage (code inutilisé…)
 * n'appellent rien de notre part et noient le journal. Masqués avec leur détail ; une ligne par crate les
 * compte. Les erreurs restent entières. Renvoie la ligne à garder, ou null.
 */
export function hideWarnings() {
  let hiding = false;
  return (line) => {
    const summary = /^warning: `([^`]+)` \([^)]*\) generated (\d+) warnings?/.exec(line);
    if (summary) {
      hiding = false;
      return `   ${summary[1]} : ${summary[2]} avertissement(s) du code du portage, masqué(s)`;
    }
    if (/^warning(\[[\w-]+\])?: /.test(line)) {
      hiding = true;
      return null;
    }
    if (hiding) {
      // Le détail d'un avertissement : lignes en retrait (flèches, notes), lignes de code numérotées, « ... ».
      const step = /^\s+(Compiling|Checking|Finished|Downloaded|Downloading|Fresh|Running|Building|Updating|Locking|Adding|Blocking)\b/.test(line);
      if ((/^\s/.test(line) && !step) || /^\d+\s*\|/.test(line) || line === '...') return null;
      hiding = false;
    }
    return line;
  };
}

/**
 * Fichiers du module SixM et leur empreinte. skin : l'apparence SixM du menu F1 ; character : le personnage du
 * joueur repéré et masqué, et la page « Personnage » (voir skinMenu). Comptés dans l'empreinte pour qu'un
 * changement fasse recompiler.
 */
export function moduleSource(dir = MODULE, skinFile = SKIN, characterFile = CHARACTER) {
  const files = ['Cargo.toml', ...fs.readdirSync(path.join(dir, 'src')).filter((f) => f.endsWith('.rs')).sort().map((f) => `src/${f}`)]
    .map((name) => ({ name, data: fs.readFileSync(path.join(dir, name)) }));
  const read = (f) => { try { return fs.readFileSync(f); } catch { return null; } };
  const skin = read(skinFile), character = skin && read(characterFile);
  const hash = crypto.createHash('sha256');
  const extra = [...(skin ? [{ name: 'menu-skin/skin.rs', data: skin }] : []), ...(character ? [{ name: 'menu-skin/character.rs', data: character }] : [])];
  // Fins de ligne normalisées : même empreinte quel que soit le checkout git.
  for (const f of [...files, ...extra]) hash.update(`${f.name}\n`).update(f.data.toString('utf8').replaceAll('\r\n', '\n'));
  return { files, skin, character, id: hash.digest('hex').slice(0, 12) };
}

/**
 * Le menu F1 des portages qui en ont un (crates/victory-gpu/src/host/menu.rs, VIctory-NVIDIA ; Darner garde le sien, voir DARNER_MENU_EDITS) : SixM y
 * branche son apparence (skin.rs, code original) à la place de la boîte noire en police 5×7. Chaque texte
 * cherché doit s'y trouver une seule fois ; sinon le menu reste celui du portage, rien n'est touché.
 */
export const MENU_EDITS = [
  ['use super::{Host, HostList, transition};\n', 'use super::{Host, HostList, transition};\n\n// SixM : son apparence du menu (host/menu/skin.rs), la boîte d\'origine si elle ne peut pas.\nmod skin;\n'],
  ['    ((COLUMNS * CELL.0 + 2 * RIM) * scale, (LINES * CELL.1 + 2 * RIM) * scale)\n', '    // La boîte d\'origine y tient aussi.\n    let (own, skin) = (((COLUMNS * CELL.0 + 2 * RIM) * scale, (LINES * CELL.1 + 2 * RIM) * scale), skin::size(scale));\n    (if own.0 > skin.0 { own.0 } else { skin.0 }, if own.1 > skin.1 { own.1 } else { skin.1 })\n'],
  ['        let picture = painted(lines, self.scale, colours, self.pitch as usize);\n',
    '        let picture = skin::paint(lines, self.scale, self.format, self.pitch as usize).unwrap_or_else(|| painted(lines, self.scale, colours, self.pitch as usize));\n'],
  ['            Some(l) => ((l.len() as u32 * CELL.0 + 2 * RIM) * scale, (CELL.1 + 2 * RIM) * scale),\n',
    '            Some(l) => skin::line_size(scale).unwrap_or(((l.len() as u32 * CELL.0 + 2 * RIM) * scale, (CELL.1 + 2 * RIM) * scale)),\n'],
  ['        let (x, y) = if line.is_some() { (0, 0) } else { ((width - w) / 2, (height - h) / 2) };\n',
    '        let (x, y) = if line.is_some() { skin::corner(scale, (width - w, height - h)) } else { skin::place(scale, (width - w, height - h)) };\n'],
  ['            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };\n            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));\n',
    '            for (l, t, r, b) in skin::pieces(w, h, scale, line.is_some()) {\n                let part = D3D12_BOX { left: l, top: t, front: 0, right: r, bottom: b, back: 1 };\n                list.CopyTextureRegion(&to, x + l, y + t, 0, &from, Some(&part));\n            }\n'],
  // Deux lignes de plus avant « CLOSE » : la page « Personnage » (aussi par Tab, sixm_character.rs), et les
  // réglages que SixM recommande pour ce PC (SIXM_RECOMMENDED, hardware.js), enregistrés, puis le jeu relancé.
  ['const ACTIONS: [&str; 8] = [\n    "SAVE AND RESTART NOW",\n    "SAVE FOR NEXT START",\n    "PRELOAD SHADERS (RESTARTS THE GAME)",\n    "CLEAR SHADER CACHE (RESTARTS THE GAME)",\n    "RESET ALL TO PLAY DEFAULTS",\n    "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)",\n    "IMPORT SAVE (PICK FROM SAVES)",\n    "CLOSE",\n];\n',
    'const ACTIONS: [&str; 10] = [\n    "SAVE AND RESTART NOW",\n    "SAVE FOR NEXT START",\n    "PRELOAD SHADERS (RESTARTS THE GAME)",\n    "CLEAR SHADER CACHE (RESTARTS THE GAME)",\n    "RESET ALL TO PLAY DEFAULTS",\n    "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)",\n    "IMPORT SAVE (PICK FROM SAVES)",\n    "CHARACTER (TAB)",\n    "SETTINGS FOR THIS PC (RESTARTS)",\n    "CLOSE",\n];\n'],
  ['                    RESET => self.reset(),\n', '                    RESET => self.reset(),\n                    7 => crate::sixm_character::open_page(),\n                    8 => self.recommended(),\n'],
  ['    /// Removes the settings file: the launcher\'s own settings at the next start.\n',
    `    /// SixM : les réglages qu'il recommande pour ce PC (\`SIXM_RECOMMENDED\`, \`NOM=valeur;...\`), enregistrés,
    /// puis le jeu relancé pour qu'ils s'appliquent.
    fn recommended(&mut self) {
        let mut any = false;
        for (var, value) in get("SIXM_RECOMMENDED").split(';').filter_map(|p| p.split_once('=')) {
            if let Some(i) = ITEMS.iter().position(|item| item.var == var.trim()) {
                self.values[i] = value.trim().to_owned();
                if live(&ITEMS[i]) {
                    self.apply_live(i);
                }
                any = true;
            }
        }
        if !any {
            self.note = "NO SETTINGS FROM SIXM: START THE GAME FROM SIXM".to_owned();
            return;
        }
        if self.save() {
            self.restart(Then::Play);
        }
    }

    /// Removes the settings file: the launcher's own settings at the next start.
`],
  // La page « Personnage » : ses touches, ses lignes, et le compte à rebours du repérage en haut de l'image.
  ['        self.warmup();\n', '        self.warmup();\n        if crate::sixm_character::tick() {\n            self.changed = true;\n        }\n'],
  ['            let open = Self::open();\n            // Esc in the key bindings',
    '            let open = Self::open();\n            if open && crate::sixm_character::key(vk) {\n                self.changed = true;\n                continue;\n            }\n            // Esc in the key bindings'],
  ['    fn lines(&self) -> Vec<String> {\n', '    fn lines(&self) -> Vec<String> {\n        if let Some(page) = crate::sixm_character::lines() {\n            return page;\n        }\n'],
  ['        let line = if open { None } else { fps_line() };\n', '        let line = if open { None } else { crate::sixm_character::banner().or_else(fps_line) };\n'],
];

/**
 * Passer l'écran titre (SIXM_AUTOSTART=1, option de SixM) : A est appuyé toutes les 1,5 s jusqu'à ce que le jeu
 * dessine des scènes (le module sixm_character remet SIXM_AUTOSTART à 0), trois minutes au plus. La vraie manette garde
 * la main sur tout le reste ; sans manette, une manette immobile tient sa place et reste, pour que le jeu n'en
 * voie pas disparaître une.
 */
export const INPUT_EDITS = [
  ['            padtape::apply(&mut pads);\n', '            padtape::apply(&mut pads);\n            sixm_autostart(&mut pads);\n'],
  ['/// The pads\' readings written to a file, and played back from one, for test\n', `/// SixM : à l'écran titre, A toutes les 1,5 s (un dixième de seconde) jusqu'à ce que le jeu dessine des scènes
/// (\`SIXM_AUTOSTART=1\`, posé par SixM ; son module dans la couche le remet à 0), trois minutes au plus.
/// Sans manette, une manette immobile tient la place 0 et y reste : le jeu n'en voit pas partir.
fn sixm_autostart(pads: &mut [Option<PadState>; PADS]) {
    static BEGAN: std::sync::OnceLock<(Instant, bool)> = std::sync::OnceLock::new();
    static ON: AtomicBool = AtomicBool::new(true);
    static CHECKED: AtomicU64 = AtomicU64::new(0);
    static STOOD_IN: AtomicBool = AtomicBool::new(false);
    let (began, wanted) = *BEGAN.get_or_init(|| (Instant::now(), std::env::var("SIXM_AUTOSTART").is_ok_and(|v| v == "1")));
    if !wanted {
        return;
    }
    let ms = began.elapsed().as_millis() as u64;
    if ON.load(Ordering::Relaxed) && ms >= CHECKED.load(Ordering::Relaxed) + 250 {
        CHECKED.store(ms, Ordering::Relaxed);
        if ms > 180_000 || !std::env::var("SIXM_AUTOSTART").is_ok_and(|v| v == "1") {
            ON.store(false, Ordering::Relaxed);
        }
    }
    let on = ON.load(Ordering::Relaxed);
    if pads[0].is_none() && (on || STOOD_IN.load(Ordering::Relaxed)) {
        pads[0] = Some(PadState::default());
        STOOD_IN.store(true, Ordering::Relaxed);
    }
    if on && ms > 3000 && ms % 1500 < 100 && let Some(pad) = pads[0].as_mut() {
        pad.buttons |= A;
    }
}

/// The pads' readings written to a file, and played back from one, for test\n`],
];

/** Le personnage du joueur : un module de plus (sixm_character.rs), appelé avant chaque dessin indexé et chaque dessin par mesh shader. */
export const LIB_EDITS = [
  ['#[cfg(windows)]\nmod draw;\n', '#[cfg(windows)]\nmod draw;\n// SixM : le personnage du joueur repéré et masqué (sixm_character.rs).\n#[cfg(windows)]\nmod sixm_character;\n'],
];
const SNAP_METHOD = `    /// SixM : un dessin décrit pour la capture (crate::sixm_character), un objet JSON : pipeline, entrées, tampons
    /// de sommets, premiers indices et sommets, tampons de constantes lus par ses shaders.
    fn sixm_snap(&self, kind: &str, count: u32, first: u32, instances: u32, part: Option<(u64, bool)>) -> String {
        use crate::sixm_character::hex;
        let read = |address: u64, size: usize| {
            let mut buf = vec![0u8; size];
            (address != 0 && crate::host::read_into(address as *const u8, &mut buf)).then(|| hex(&buf))
        };
        let p = crate::pipeline::host_pipeline(self.pipeline as This);
        let name = p.map_or(String::new(), |p| p.name.replace(['"', '\\\\'], ""));
        let stages: Vec<String> = p.map(|p| p.stages.iter().map(|s| format!("\\"{}\\"", s.shader.hash)).collect()).unwrap_or_default();
        let inputs: Vec<String> = p
            .map(|p| p.inputs.iter().map(|i| format!("[{},{},{},{}]", i.slot, i.offset, i.format, u8::from(i.per_instance))).collect())
            .unwrap_or_default();
        let mut vertices = Vec::new();
        for (slot, v) in self.vertex.iter().enumerate().filter(|(_, v)| v.address != 0 && v.stride != 0) {
            let bytes = (v.stride as usize * 4).min(v.size as usize).min(512);
            vertices.push(format!("{{\\"slot\\":{slot},\\"stride\\":{},\\"size\\":{},\\"first\\":\\"{}\\"}}", v.stride, v.size, read(v.address, bytes).unwrap_or_default()));
        }
        let index_size: u64 = if self.index.format == 42 { 4 } else { 2 };
        let indices = if kind == "indexed" { read(self.index.address + u64::from(first) * index_size, (index_size * 24) as usize).unwrap_or_default() } else { String::new() };
        // Les tampons de constantes : entiers pour les pièces cochées (os), 512 octets sinon.
        let whole = part.is_some_and(|p| p.1);
        let mut buffers = Vec::new();
        if let Some(p) = p {
            for stage in &p.stages {
                for u in &stage.translated().used {
                    if u.kind != ResourceType::Cbv {
                        continue;
                    }
                    let at = match (u.root, self.graphics.get(usize::from(u.slot))) {
                        (RootType::Table, Some(Root::Table(table))) => match crate::descriptor::view(table + u64::from(u.table_offset_dwords) * 4) {
                            Some(View::Constant(address, size)) => Some((address, size)),
                            _ => None,
                        },
                        (_, Some(Root::View(address))) => Some((*address, 4096)),
                        _ => None,
                    };
                    if let Some((address, size)) = at {
                        let bytes = (size as usize).min(if whole { 16384 } else { 512 });
                        buffers.push(format!(
                            "{{\\"stage\\":\\"{}\\",\\"slot\\":{},\\"offset\\":{},\\"size\\":{size},\\"data\\":\\"{}\\"}}",
                            stage.shader.hash, u.slot, u.table_offset_dwords, read(address, bytes).unwrap_or_default()
                        ));
                    }
                }
            }
        }
        let constants: Vec<String> = self.graphics.iter().enumerate().filter_map(|(i, r)| match r {
            Root::Constants(v) => Some(format!("{{\\"slot\\":{i},\\"words\\":{v:?}}}")),
            _ => None,
        }).collect();
        let viewport = self.viewports.first().map_or(String::new(), |v| format!("[{},{},{},{}]", v.TopLeftX, v.TopLeftY, v.Width, v.Height));
        format!(
            "{{\\"kind\\":\\"{kind}\\",\\"count\\":{count},\\"instances\\":{instances},\\"part\\":\\"{}\\",\\"ticked\\":{},\\"pipeline\\":\\"{name}\\",\\"shaders\\":[{}],\\"targets\\":{},\\"depth\\":{},\\"viewport\\":[{viewport}],\\"topology\\":{},\\"inputs\\":[{}],\\"index_format\\":{},\\"indices\\":\\"{indices}\\",\\"vertices\\":[{}],\\"buffers\\":[{}],\\"constants\\":[{}]}}",
            part.map_or(String::new(), |p| format!("{:016x}", p.0)),
            part.is_some_and(|p| p.1),
            stages.join(","),
            self.targets.len(),
            self.depth != 0,
            self.topology,
            inputs.join(","),
            self.index.format,
            vertices.join(","),
            buffers.join(","),
            constants.join(",")
        )
    }

`;
export const DRAW_EDITS = [
  ['        if lost {\n            once!("indexed rectangles not drawn");\n        }\n',
    '        if lost {\n            once!("indexed rectangles not drawn");\n        }\n        // SixM : la capture, puis le personnage du joueur, masqué (crate::sixm_character).\n        if crate::sixm_character::snapping() && self.depth != 0 && indices >= 300 {\n            let part = crate::sixm_character::snap_part(self.index.address, first, indices, self.index.format);\n            crate::sixm_character::snap(self.sixm_snap("indexed", indices, first, instances, part));\n        }\n        if crate::sixm_character::skip_indexed(self.index.address, first, indices, self.index.format, self.depth != 0) {\n            return;\n        }\n'],
  ['    pub(crate) fn draw_indexed(\n', SNAP_METHOD + '    pub(crate) fn draw_indexed(\n'],
  ['        let ready = self.prepare(list, false);\n',
    '        if crate::sixm_character::snapping() && self.depth != 0 && vertices >= 300 {\n            crate::sixm_character::snap(self.sixm_snap("draw", vertices, first, instances, None));\n        }\n        let ready = self.prepare(list, false);\n'],
  ['        let ran = if let Some(([x, y, z], _total)) = grid\n',
    '        // SixM : la capture, puis le personnage du joueur, masqué (crate::sixm_character).\n        let sixm_groups = groups[0].saturating_mul(groups[1]).saturating_mul(groups[2]);\n        if crate::sixm_character::snapping() && self.depth != 0 {\n            let name = crate::pipeline::host_pipeline(self.pipeline as This).map_or("", |p| p.name.as_str());\n            let part = crate::sixm_character::snap_mesh(name, sixm_groups);\n            crate::sixm_character::snap(self.sixm_snap("mesh", sixm_groups, 0, 1, Some(part)));\n        }\n        if crate::sixm_character::skip_mesh(crate::pipeline::host_pipeline(self.pipeline as This).map(|p| p.name.as_str()), sixm_groups, self.depth != 0) {\n            return;\n        }\n        let ran = if let Some(([x, y, z], _total)) = grid\n'],
];

/**
 * Darner a son propre menu F1, moderne, traduit, avec sa détection du PC (AUTO-DETECT) : il garde son apparence.
 * SixM n'y branche que son tour de chaque image (sixm_character::tick) : le monde dessiné ferme l'écran de
 * chargement de SixM et arrête les appuis sur A de l'écran titre ; les parties du personnage déjà cochées restent masquées.
 */
export const DARNER_MENU_EDITS = MENU_EDITS.filter(([from]) => from === '        self.warmup();\n');

/**
 * Ajoute au code source `src` l'apparence SixM du menu F1 (skin), la page « Personnage » et le masquage du
 * personnage du joueur (character). Renvoie 'skinned', 'character' (Darner : son menu gardé, le reste ajouté),
 * 'absent' (pas de menu F1) ou 'unknown' (code d'une autre forme : rien n'est touché). Tout ou rien : chaque texte
 * cherché doit se trouver une seule fois dans son fichier. app : la famille du portage (victory, darner), qui
 * nomme ses crates.
 */
export function skinMenu(src, skin, character, app = 'victory') {
  const at = (...p) => path.join(src, 'crates', `${app}-gpu`, 'src', ...p);
  const menu = at('host', 'menu.rs');
  const own = app === 'darner';
  // L'apparence dessine aussi la page « Personnage » : les deux vont ensemble.
  if (!skin || !character || !fs.existsSync(menu)) return 'absent';
  const plan = [[menu, own ? DARNER_MENU_EDITS : MENU_EDITS], [at('lib.rs'), LIB_EDITS], [at('draw.rs'), DRAW_EDITS],
    [path.join(src, 'crates', `${app}-hle`, 'src', 'modules', 'gameinput.rs'), INPUT_EDITS]];
  const out = [];
  for (const [file, edits] of plan) {
    if (!fs.existsSync(file)) return 'unknown';
    let text = fs.readFileSync(file, 'utf8');
    const crlf = text.includes('\r\n');
    if (crlf) text = text.replaceAll('\r\n', '\n');
    for (const [from] of edits) if (text.split(from).length !== 2) return 'unknown';
    for (const [from, to] of edits) text = text.replace(from, () => to);
    out.push([file, crlf ? text.replaceAll('\n', '\r\n') : text]);
  }
  if (!own) {
    fs.mkdirSync(at('host', 'menu'), { recursive: true });
    fs.writeFileSync(at('host', 'menu', 'skin.rs'), skin);
  }
  fs.writeFileSync(at('sixm_character.rs'), character);
  for (const [file, text] of out) fs.writeFileSync(file, text);
  return own ? 'character' : 'skinned';
}

/** Empreinte et dates de fichiers (ceux qui manquent sont ignorés). */
export function fileDates(files) {
  const out = new Map();
  for (const file of files) {
    try {
      const stat = fs.statSync(file);
      out.set(file, { hash: crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex'), atime: stat.atime, mtime: stat.mtime });
    } catch { /* pas encore là */ }
  }
  return out;
}

/** Remet leur date d'avant aux fichiers de `before` (fileDates) dont le contenu n'a pas changé ; combien. */
export function keepDates(before) {
  let kept = 0;
  for (const [file, was] of before) {
    try {
      if (crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex') !== was.hash) continue;
      fs.utimesSync(file, was.atime, was.mtime);
      kept++;
    } catch { /* parti : il sera compilé */ }
  }
  return kept;
}

/** Un .exe Windows existant (en-tête MZ). */
export function isExe(file) {
  if (typeof file !== 'string' || !path.isAbsolute(file) || !/\.exe$/i.test(file)) return false;
  let fd;
  try {
    fd = fs.openSync(file, 'r');
    const head = Buffer.alloc(2);
    return fs.readSync(fd, head, 0, 2, 0) === 2 && head.toString('latin1') === 'MZ';
  } catch {
    return false;
  } finally {
    if (fd !== undefined) fs.closeSync(fd);
  }
}

/** Paquets d'un Cargo.lock : « nom version empreinte ». */
export function lockPackages(text) {
  return new Set(text.replaceAll('\r\n', '\n').split('[[package]]').slice(1).map((p) => {
    const get = (k) => new RegExp(`^${k} = "([^"]*)"`, 'm').exec(p)?.[1] ?? '';
    return `${get('name')} ${get('version')} ${get('checksum')}`;
  }));
}

/** Cherche un programme dans des dossiers absolus (jamais le dossier courant). */
function which(name, extra = []) {
  const dirs = [...extra, ...(process.env.PATH ?? '').split(path.delimiter)].filter((d) => d && path.isAbsolute(d));
  return dirs.map((d) => path.join(d, name)).find((f) => fs.existsSync(f)) ?? null;
}

function defaultTools() {
  const { ProgramFiles = 'C:\\Program Files', LOCALAPPDATA = '' } = process.env;
  const x86 = process.env['ProgramFiles(x86)'] ?? 'C:\\Program Files (x86)';
  const cargoBin = path.join(process.env.CARGO_HOME || path.join(os.homedir(), '.cargo'), 'bin');
  const tool = (file) => (file ? [file] : null);
  return {
    // Relu à chaque contrôle : un outil vient peut-être d'être installé.
    git: () => tool(which('git.exe', [path.join(ProgramFiles, 'Git', 'cmd'), path.join(LOCALAPPDATA, 'Programs', 'Git', 'cmd')])),
    cargo: () => tool(which('cargo.exe', [cargoBin])),
    rustup: () => tool(which('rustup.exe', [cargoBin])),
    winget: () => tool(which('winget.exe', [path.join(LOCALAPPDATA, 'Microsoft', 'WindowsApps')])),
    vswhere: () => tool(which('vswhere.exe', [path.join(x86, 'Microsoft Visual Studio', 'Installer')])),
    sdk: () => {
      const lib = path.join(x86, 'Windows Kits', '10', 'Lib');
      try { return fs.readdirSync(lib).some((v) => fs.existsSync(path.join(lib, v, 'um', 'x64', 'kernel32.lib'))); } catch { return false; }
    },
    freeBytes: (dir) => { const s = fs.statfsSync(dir); return s.bavail * s.bsize; },
  };
}

/**
 * Installe VIctory depuis son dépôt public et le compile sur cette machine. SixM ne contient aucun code
 * de VIctory (GPL-3) : il appelle git et cargo. Le dernier victory.exe qui marche n'est remplacé
 * qu'après une compilation réussie et vérifiée.
 */
export class VictoryBuilder {
  /**
   * name : nom du portage dans les messages ; pinned : commit installé par défaut, ou null pour le dernier
   * commit publié (dépôt choisi par l'utilisateur).
   */
  /**
   * app : la famille du portage, qui nomme son programme et ses crates (victory : apps/victory, victory.exe,
   * crates/victory-gpu ; darner : apps/darner, darner.exe, crates/darner-gpu).
   */
  constructor(dir, { onInstalled = () => {}, tools = {}, repo = REPO, pinned = PINNED, name = 'VIctory', app = 'victory', module = MODULE, supported = process.platform === 'win32', logDir = dir } = {}) {
    if (!/^[a-z][a-z0-9-]*$/.test(app)) throw new Error(`famille de portage inconnue : ${app}`);
    Object.assign(this, { dir, repo, pinned, name, app, exeName: `${app}.exe`, supported, onInstalled, module: moduleSource(module) });
    this.tools = { ...defaultTools(), ...tools };
    this.src = path.join(dir, 'src');
    this.logFile = path.join(logDir, 'victory-build.log');
    this.status = 'idle'; // idle | running | done | failed | cancelled
    this.task = null; // install | update | git | rust | msvc
    this.step = '';
    this.progress = null; // 0..1
    this.error = null;
    this.log = [];
    this.warnings = hideWarnings();
    this.checks = null;
    this.child = null;
    this.cancelled = false;
  }

  get busy() { return this.status === 'running'; }

  /** Version installée par SixM, ou null. */
  installed() {
    try {
      const s = JSON.parse(fs.readFileSync(path.join(this.dir, 'state.json'), 'utf8'));
      return SHA.test(s.commit) && isExe(s.exe) ? { commit: s.commit, exe: s.exe, builtAt: String(s.builtAt ?? ''), module: s.module ?? null } : null;
    } catch {
      return null;
    }
  }

  state() {
    const { supported, status, task, step, progress, error, checks, pinned, name, repo } = this;
    const installed = this.installed();
    return { supported, status, task, step, progress, error, checks, pinned, name, repo, installed, moduleStale: this.moduleStale(installed), log: this.log.slice(-120) };
  }

  /** Contrôle des prérequis : [{ id, name, ok, detail }]. */
  async check() {
    const [git, rust, msvc] = await Promise.all([this.#version('git'), this.#rust(), this.#msvc()]);
    this.checks = [
      { id: 'git', name: 'Git', ...git },
      { id: 'rust', name: 'Rust', ...rust },
      { id: 'msvc', name: 'Outils C++ (MSVC)', ...msvc },
      { id: 'disk', name: 'Espace disque', ...this.#disk() },
    ];
    return this.checks;
  }

  /** Installe un prérequis avec winget. Appelé seulement après un clic de l'utilisateur. */
  installTool(id) {
    const pkg = Object.hasOwn(PACKAGES, id) ? PACKAGES[id] : null;
    if (!pkg) throw new Error('élément inconnu');
    const winget = this.tools.winget();
    if (!winget) throw new Error(`winget est introuvable : installez l'outil depuis ${pkg.url}`);
    return this.#run(id, async () => {
      this.#progress(`Installation de ${pkg.id}`, null);
      await this.#exec(winget, ['install', '--id', pkg.id, '-e', '--source', 'winget', '--silent', '--accept-package-agreements',
        '--accept-source-agreements', '--disable-interactivity', ...(pkg.extra ?? [])], { cwd: this.dir });
      await this.check();
      if (!this.checks.find((c) => c.id === id).ok) throw new Error('installé, mais pas encore détecté : redémarrez SixM');
    });
  }

  /** Installe le commit épinglé, ou le dernier publié s'il n'y en a pas. */
  install() { return this.#run('install', () => this.#build(async () => this.pinned ?? this.latest())); }

  /**
   * Journal complet de la dernière opération, précédé de quoi le comprendre (version de SixM, portage,
   * commit, système, état) : à copier pour demander de l'aide. Ni chemin personnel ni variable d'environnement.
   */
  report() {
    let text = '';
    try { text = fs.readFileSync(this.logFile, 'utf8'); } catch { /* aucune opération encore */ }
    if (text.length > MAX_REPORT) text = `[… début coupé]\n${text.slice(-MAX_REPORT)}`;
    const installed = this.installed();
    const head = [
      `SixM ${VERSION}, ${os.type()} ${os.release()} ${os.arch()}`,
      `Portage : ${this.name} (${this.repo}), commit ${this.pinned ?? 'dernier publié'}`,
      `Installé : ${installed ? `${installed.commit}${this.moduleStale(installed) ? ', module SixM à recompiler' : ''}` : 'non'}`,
      `État : ${this.status}${this.task ? ` (${this.task})` : ''}${this.step ? `, ${this.step}` : ''}`,
      ...(this.error ? [`Erreur : ${this.error}`] : []),
    ];
    const home = os.homedir();
    const body = home.length > 3 ? text.split(home).join('~') : text;
    return `${head.join('\n')}\n\n${body.trimEnd() || '(journal vide)'}\n`;
  }

  /** Le module SixM a changé depuis la compilation. */
  moduleStale(installed = this.installed()) { return !!installed && installed.module !== this.module.id; }

  /**
   * Recompile la même version avec le module SixM actuel. force : tout recompiler depuis le code,
   * même si cette version est déjà compilée (après un échec, pour déboguer, après une mise à jour de Rust).
   */
  rebuild({ force = false } = {}) {
    const installed = this.installed();
    if (!installed) throw new Error(`${this.name} n'est pas installé`);
    return this.#run('rebuild', () => this.#build(async () => installed.commit, { force }));
  }

  /** Lance le programme installé (victory.exe, darner.exe) avec `args` (le portage télécharge lui-même ce qu'il lui faut), journal en direct. */
  fetch(args, step = 'Téléchargement') {
    const installed = this.installed();
    if (!installed) throw new Error(`${this.name} n'est pas installé`);
    return this.#run('fetch', async () => {
      this.#progress(step, null);
      await this.#exec([installed.exe], args, { cwd: path.dirname(installed.exe) });
    });
  }

  /** Recompilation automatique : un seul essai par version du module, même raté ou annulé. */
  autoRebuild() {
    if (!this.supported || this.busy || !this.moduleStale()) return false;
    const mark = path.join(this.dir, 'rebuild-tried.txt');
    try { if (fs.readFileSync(mark, 'utf8') === this.module.id) return false; } catch { /* premier essai */ }
    fs.writeFileSync(mark, this.module.id);
    this.rebuild();
    return true;
  }

  /** Passe au dernier commit publié. Toujours sur demande. */
  update() { return this.#run('update', () => this.#build(() => this.latest())); }

  /** Dernier commit publié, sans rien télécharger d'autre. */
  async latest() {
    const git = this.tools.git();
    if (!git) throw new Error('Git est introuvable');
    const out = await this.#capture(git, [...this.#gitSafe(), 'ls-remote', '--exit-code', this.repo, 'HEAD']);
    const sha = out.trim().split(/\s/)[0];
    if (!SHA.test(sha)) throw new Error(`le dépôt de ${this.name} ne répond pas`);
    return sha;
  }

  cancel() {
    if (!this.busy) return;
    this.cancelled = true;
    this.#kill();
  }

  async close() {
    this.cancel();
    await this.running;
  }

  // --- déroulement ---------------------------------------------------------------------------

  /** Lance une opération ; une seule à la fois. Ne rejette jamais : le résultat est dans l'état. */
  #run(task, fn) {
    if (!this.supported) throw new Error(`l'installation de ${this.name} demande Windows`);
    if (this.busy) throw new Error('une installation est déjà en cours');
    Object.assign(this, { status: 'running', task, step: 'Préparation', progress: null, error: null, log: [], cancelled: false, warnings: hideWarnings() });
    fs.mkdirSync(this.dir, { recursive: true });
    fs.mkdirSync(path.dirname(this.logFile), { recursive: true });
    fs.writeFileSync(this.logFile, `# ${this.name} (${this.repo}) : ${task}, ${new Date().toISOString()}\n`);
    this.running = (async () => {
      try {
        await fn();
        this.status = this.cancelled ? 'cancelled' : 'done';
      } catch (e) {
        this.status = this.cancelled ? 'cancelled' : 'failed';
        this.error = this.cancelled ? null : e.message;
        this.#line(`! ${this.cancelled ? 'annulé' : e.message}`);
      } finally {
        this.progress = null;
      }
    })();
    return this.running;
  }

  async #build(target, { force = false } = {}) {
    this.#progress('Vérification des prérequis', null);
    const missing = (await this.check()).filter((c) => !c.ok);
    if (missing.length) throw new Error(`il manque : ${missing.map((c) => c.name).join(', ')}`);

    const commit = await target();
    this.#alive();
    const done = path.join(this.dir, 'builds', `${commit.slice(0, 12)}-${this.module.id.slice(0, 6)}`, this.exeName);
    if (force || !isExe(done)) {
      if (force) {
        this.#line('Recompilation complète : les fichiers déjà compilés sont effacés.');
        fs.rmSync(path.join(this.dir, 'target'), { recursive: true, force: true });
      }
      const before = this.#touched();
      await this.#checkout(commit);
      await this.#integrate();
      this.#keepDates(before);
      this.#gitDates(this.installed()?.commit === commit);
      await this.#compile(done);
    }
    this.#alive();
    const exe = this.#place(done);
    const tmp = path.join(this.dir, 'state.json.tmp');
    fs.writeFileSync(tmp, JSON.stringify({ commit, exe, builtAt: new Date().toISOString(), module: this.module.id }, null, 2) + '\n');
    fs.renameSync(tmp, path.join(this.dir, 'state.json'));
    this.#progress('Terminé', 1);
    this.#line(`${this.name} ${commit.slice(0, 12)} : ${exe}`);
    this.onInstalled(exe);
  }

  /**
   * Le victory.exe lancé est toujours au même endroit (game/victory.exe) : le portage et le pilote de la carte
   * gardent les pipelines déjà faits par chemin du programme, et un nouveau chemin à chaque version les faisait
   * tous refaire. builds/ garde chaque version. Un programme identique n'est pas recopié (même date : rien n'est
   * pris pour neuf) ; s'il ne peut pas être remplacé (le jeu tourne), la version de builds/ est lancée.
   */
  #place(built) {
    const dir = path.join(this.dir, 'game'), exe = path.join(dir, this.exeName);
    const digest = (f) => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
    try {
      if (isExe(exe) && digest(exe) === digest(built)) return exe;
      fs.mkdirSync(dir, { recursive: true });
      fs.copyFileSync(built, `${exe}.new`);
      fs.renameSync(`${exe}.new`, exe);
      const license = path.join(path.dirname(built), 'LICENSE');
      if (fs.existsSync(license)) fs.copyFileSync(license, path.join(dir, 'LICENSE'));
      return exe;
    } catch (e) {
      this.#line(`${exe} n'a pas pu être remplacé (${e.code ?? e.message}) : ${built} est lancé à sa place`);
      try { fs.rmSync(`${exe}.new`, { force: true }); } catch { /* rien */ }
      return built;
    }
  }

  async #checkout(commit) {
    const git = [...this.tools.git(), ...this.#gitSafe()];
    const run = (...args) => this.#exec(git, args, { cwd: this.src });
    this.#progress(`Téléchargement du code de ${this.name}`, null);
    fs.mkdirSync(this.src, { recursive: true });
    if (!fs.existsSync(path.join(this.src, '.git'))) await run('init', '--quiet');
    // Adresse donnée à chaque fois : un dépôt local modifié ne peut pas rediriger le téléchargement.
    // Déjà là (une recompilation de la même version) : rien à télécharger.
    const have = await this.#capture(git, ['cat-file', '-t', commit], { cwd: this.src }).then((t) => t.trim() === 'commit', () => false);
    if (have) this.#line(`${commit.slice(0, 12)} déjà téléchargé`);
    else await run('fetch', '--progress', '--depth', '1', '--no-tags', '--no-recurse-submodules', this.repo, commit);
    await run('checkout', '--quiet', '--force', '--detach', commit);
    await run('clean', '-ffdxq');
    const head = (await this.#capture(git, ['rev-parse', 'HEAD'], { cwd: this.src })).trim();
    if (head !== commit) throw new Error(`commit inattendu : ${head.slice(0, 12)}`);
  }

  /**
   * Les fichiers que SixM écrit dans la copie de VIctory (ses ajouts, et ceux que git remet d'origine avant) :
   * chemin → { empreinte, date }. Cargo recompile un crate dont un fichier a une date plus récente : un fichier
   * réécrit à l'identique reprend sa date d'avant (#keepDates), et seul ce qui a vraiment changé est recompilé.
   */
  #touched() {
    const files = [
      ['Cargo.lock'], ['apps', this.app, 'Cargo.toml'], ['apps', this.app, 'src', 'main.rs'],
      ...[['host', 'menu.rs'], ['host', 'menu', 'skin.rs'], ['lib.rs'], ['draw.rs'], ['sixm_character.rs']].map((p) => ['crates', `${this.app}-gpu`, 'src', ...p]),
      ['crates', `${this.app}-hle`, 'src', 'modules', 'gameinput.rs'],
      ...this.module.files.map((f) => ['crates', 'sixm-bridge', ...f.name.split('/')]),
    ].map((p) => path.join(this.src, ...p));
    return fileDates(files);
  }

  /**
   * Le script de compilation de victory-gpu relit .git/HEAD, logs/HEAD, packed-refs et refs/tags (le nom de la
   * version du panneau F3) : un fichier absent le refait tourner à chaque fois, et victory-gpu avec. packed-refs
   * manque dans un dépôt téléchargé ainsi : il est créé vide. Et git touche les autres à chaque checkout, même du
   * même commit : pour une recompilation de la même version (sameCommit), ils reprennent une date ancienne.
   */
  #gitDates(sameCommit) {
    const at = (...p) => path.join(this.src, '.git', ...p);
    try { if (!fs.existsSync(at('packed-refs'))) fs.writeFileSync(at('packed-refs'), ''); } catch { /* il sera recompilé */ }
    if (!sameCommit) return;
    const old = new Date('2020-01-01T00:00:00Z');
    for (const p of [['HEAD'], ['logs', 'HEAD'], ['packed-refs'], ['refs', 'tags']]) {
      try { fs.utimesSync(at(...p), old, old); } catch { /* absent */ }
    }
  }

  #keepDates(before) {
    const kept = keepDates(before);
    if (kept) this.#line(`${kept} fichier(s) inchangé(s) : leur partie n'est pas recompilée`);
  }

  /**
   * Ajoute le module SixM (code original, MIT) à la copie locale de VIctory : un crate, une dépendance,
   * un appel au démarrage. Le verrou de VIctory ne doit gagner que ce crate.
   */
  async #integrate() {
    this.#progress('Ajout du module SixM', null);
    const at = (...p) => path.join(this.src, ...p);
    const cargo = this.tools.cargo(), options = { cwd: this.src, env: this.#cargoEnv(), cargo: true };
    const before = lockPackages(fs.readFileSync(at('Cargo.lock'), 'utf8'));
    await this.#exec(cargo, ['fetch', '--locked'], options);
    const edit = (file, pattern, added) => {
      const text = fs.readFileSync(file, 'utf8');
      if (text.split(pattern).length !== 2) throw new Error(`${this.name} a changé : ${path.basename(file)} ne se laisse plus compléter`);
      fs.writeFileSync(file, text.replace(pattern, (m) => m + added));
    };
    edit(at('apps', this.app, 'Cargo.toml'), /^\[dependencies\]\r?\n/m, 'sixm-bridge = { path = "../../crates/sixm-bridge" }\n');
    // Le module démarre son fil après ce que le portage veut faire avant tout (réserver sa mémoire, choisir
    // son Direct3D 12), juste avant qu'il lise sa ligne de commande ; sinon en tête de main.
    const main = at('apps', this.app, 'src', 'main.rs'), text = fs.readFileSync(main, 'utf8');
    const late = /^fn main\(\)[^{\n]*\{\r?\n[\s\S]*?^(?=    let cli = )/m;
    if (/reserve_upload_space|match_d3d12_core/.test(text) && text.split(/^    let cli = /m).length === 2) edit(main, late, '    sixm_bridge::start();\n');
    else edit(main, /^fn main\(\)[^{\n]*\{\r?\n/m, '    sixm_bridge::start();\n');
    fs.rmSync(at('crates', 'sixm-bridge'), { recursive: true, force: true });
    for (const f of this.module.files) {
      fs.mkdirSync(path.dirname(at('crates', 'sixm-bridge', f.name)), { recursive: true });
      fs.writeFileSync(at('crates', 'sixm-bridge', f.name), f.data);
    }
    const skinned = skinMenu(this.src, this.module.skin, this.module.character, this.app);
    if (skinned === 'skinned') this.#line('Menu F1 : apparence SixM et page « Personnage » ajoutées.');
    else if (skinned === 'character') this.#line(`Menu F1 de ${this.name} gardé ; écran titre passé et personnage masqué ajoutés.`);
    else if (skinned === 'unknown') this.#line('Menu F1 : forme inconnue, menu d\'origine du portage gardé.');
    await this.#exec(cargo, ['update', '--workspace', '--offline', '--quiet'], options);
    const after = lockPackages(fs.readFileSync(at('Cargo.lock'), 'utf8'));
    if ([...after].filter((p) => !before.has(p)).join() !== 'sixm-bridge 0.1.0 ' || [...before].some((p) => !after.has(p)))
      throw new Error(`les dépendances de ${this.name} ont bougé : compilation refusée`);
  }

  #cargoEnv() {
    const env = { ...process.env, CARGO_TARGET_DIR: path.join(this.dir, 'target'), CARGO_TERM_COLOR: 'never', CARGO_TERM_PROGRESS_WHEN: 'always', CARGO_TERM_PROGRESS_WIDTH: '100' };
    delete env.CARGO_BUILD_TARGET; // déplacerait le programme compilé
    delete env.RUSTUP_TOOLCHAIN; // VIctory épingle sa version de Rust
    return env;
  }

  async #compile(done) {
    this.#progress('Compilation', 0);
    const target = path.join(this.dir, 'target');
    const env = this.#cargoEnv();
    const built = path.join(target, 'release', this.exeName);
    fs.rmSync(built, { force: true }); // ne jamais prendre un ancien résultat pour un nouveau
    await this.#exec(this.tools.cargo(), ['build', '--release', '-p', this.app, '--locked'], { cwd: this.src, env, cargo: true });

    this.#progress('Vérification', null);
    if (!isExe(built)) throw new Error(`cargo n'a pas produit ${this.exeName}`);
    const dir = path.dirname(done);
    const staging = `${dir}.tmp`;
    fs.rmSync(staging, { recursive: true, force: true });
    fs.mkdirSync(staging, { recursive: true });
    fs.copyFileSync(built, path.join(staging, this.exeName));
    fs.copyFileSync(path.join(this.src, 'LICENSE'), path.join(staging, 'LICENSE'));
    // Aide seulement : aucun jeu n'est lancé.
    await this.#capture([path.join(staging, this.exeName)], ['--help'], { cwd: staging });
    this.#alive();
    fs.rmSync(dir, { recursive: true, force: true });
    fs.renameSync(staging, dir);
  }

  // --- prérequis -----------------------------------------------------------------------------

  async #version(id) {
    const tool = this.tools[id]();
    if (!tool) return { ok: false, detail: 'non installé' };
    try {
      return { ok: true, detail: (await this.#capture(tool, ['--version'])).trim().split('\n')[0].slice(0, 80) };
    } catch {
      return { ok: false, detail: 'ne répond pas' };
    }
  }

  async #rust() {
    if (!this.tools.rustup()) return { ok: false, detail: this.tools.cargo() ? 'cargo sans rustup' : 'non installé' };
    return this.#version('cargo');
  }

  async #msvc() {
    const vswhere = this.tools.vswhere();
    if (!vswhere) return { ok: false, detail: 'non installés' };
    try {
      const out = await this.#capture(vswhere, ['-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-property', 'installationVersion']);
      if (!out.trim()) return { ok: false, detail: 'composant C++ manquant' };
      if (!this.tools.sdk()) return { ok: false, detail: 'SDK Windows manquant' };
      return { ok: true, detail: `Visual Studio ${out.trim().split('\n')[0]}` };
    } catch {
      return { ok: false, detail: 'ne répond pas' };
    }
  }

  #disk() {
    try {
      fs.mkdirSync(this.dir, { recursive: true });
      const free = this.tools.freeBytes(this.dir) / 2 ** 30;
      return { ok: free >= NEEDED_GB, detail: `${Math.floor(free)} Go libres, ${NEEDED_GB} Go nécessaires` };
    } catch {
      return { ok: false, detail: 'illisible' };
    }
  }

  // --- processus -----------------------------------------------------------------------------

  #gitSafe() {
    // Ni hooks, ni dépôts locaux, ni demande de mot de passe.
    return ['-c', `core.hooksPath=${path.join(this.dir, 'no-hooks')}`, '-c', 'protocol.file.allow=never', '-c', 'core.autocrlf=false', '-c', 'core.longpaths=true', '-c', 'credential.helper='];
  }

  #alive() { if (this.cancelled) throw new Error('annulé'); }

  #progress(step, value) {
    this.#alive();
    this.step = step;
    this.progress = value;
  }

  #line(text) {
    const clean = text.replace(/\u001b\[[0-9;?]*[A-Za-z]/g, '').replace(/[\u0000-\u0008\u000b-\u001f]/g, '').trimEnd();
    if (!clean) return;
    const shown = this.warnings(clean);
    if (shown !== null) this.#keep(shown);
  }

  #keep(clean) {
    this.log.push(clean.slice(0, 400));
    if (this.log.length > MAX_LOG) this.log.splice(0, this.log.length - MAX_LOG);
    try { fs.appendFileSync(this.logFile, clean + '\n'); } catch { /* le journal à l'écran suffit */ }
  }

  /** Exécute en affichant la sortie en direct. */
  #exec(tool, args, { cwd, env = process.env, cargo = false }) {
    this.#alive();
    this.#line(`> ${path.basename(tool[0])} ${args.join(' ')}`);
    return new Promise((resolve, reject) => {
      const p = this.child = spawn(tool[0], [...tool.slice(1), ...args], { cwd, env: { ...env, GIT_TERMINAL_PROMPT: '0' }, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
      const feed = (stream) => {
        let buf = '';
        stream.setEncoding('utf8').on('data', (d) => {
          buf += d;
          // Les barres de progression se réécrivent avec \r : elles ne vont pas dans le journal.
          const parts = buf.split(/(\r\n|\n|\r(?!$))/);
          buf = parts.pop().slice(-4000);
          for (let i = 0; i < parts.length; i += 2) this.#output(parts[i], parts[i + 1] === '\r', cargo);
        }).on('end', () => this.#output(buf, false, cargo));
      };
      feed(p.stdout);
      feed(p.stderr);
      p.on('error', (e) => reject(new Error(`${path.basename(tool[0])} ne démarre pas : ${e.message}`)));
      p.on('close', (code) => {
        this.child = null;
        if (this.cancelled) reject(new Error('annulé'));
        else if (code !== 0) reject(new Error(`${path.basename(tool[0])} a échoué (code ${code})`));
        else resolve();
      });
    });
  }

  #output(text, transient, cargo) {
    const bar = cargo && /Building \[.*\] (\d+)\/(\d+)/.exec(text);
    if (bar) {
      const value = Number(bar[1]) / Math.max(1, Number(bar[2]));
      // Le total de cargo grandit parfois : la barre ne recule pas.
      if (this.step === 'Compilation') this.progress = Math.max(this.progress ?? 0, Math.min(1, value));
      return;
    }
    const pct = /(\d{1,3})% \(\d+\/\d+\)/.exec(text);
    if (pct && !cargo) this.progress = Math.min(1, Number(pct[1]) / 100);
    if (!transient) this.#line(text);
  }

  /** Exécute sans affichage et retourne la sortie. */
  #capture(tool, args, options = {}) {
    const failed = (e) => new Error(`${path.basename(tool[0])} a échoué : ${e.message.split('\n')[0]}`);
    return new Promise((resolve, reject) => {
      // Un fichier qui n'est pas un programme fait lever `execFile` tout de suite.
      try {
        execFile(tool[0], [...tool.slice(1), ...args], {
          timeout: 60000, windowsHide: true, maxBuffer: 1 << 20, cwd: os.tmpdir(), env: { ...process.env, GIT_TERMINAL_PROMPT: '0' }, ...options,
        }, (e, out) => (e ? reject(failed(e)) : resolve(out)));
      } catch (e) {
        reject(failed(e));
      }
    });
  }

  /** Arrête le processus et ses enfants (rustc, link…). */
  #kill() {
    const { child } = this;
    if (!child?.pid) return;
    if (process.platform !== 'win32') return void child.kill('SIGTERM');
    const taskkill = path.join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'taskkill.exe');
    execFile(taskkill, ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true }, (e) => { if (e) child.kill(); });
  }
}
