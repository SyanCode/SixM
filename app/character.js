import fs from 'node:fs';
import path from 'node:path';
import { DEFAULT_MODEL } from '../server/avatars.js';

/**
 * La page « Personnage » du menu F1 (integrations/victory/menu-skin/character.rs) : SixM lui donne les modèles
 * à proposer (SIXM_MODELS) et le fichier où elle enregistre (SIXM_CHARACTER_FILE), puis relit ce fichier pour
 * envoyer au serveur l'avatar choisi (modèle, taille, couleur), celui que les autres joueurs voient.
 */

const NAME = /^[\w:.-]{1,32}$/;
const COLOR = /^#[0-9a-f]{6}$/i;

/** Noms des modèles des mods d'un dossier `resources` (même nommage que server/core/resources.js). */
export function localModels(resourcesDir) {
  const out = [DEFAULT_MODEL];
  let dirs = [];
  try { dirs = fs.readdirSync(resourcesDir, { withFileTypes: true }).filter((d) => d.isDirectory()); } catch { return out; }
  for (const d of dirs) {
    try {
      const manifest = JSON.parse(fs.readFileSync(path.join(resourcesDir, d.name, 'resource.json'), 'utf8'));
      for (const m of Array.isArray(manifest.models) ? manifest.models : []) {
        const file = typeof m === 'string' ? m : m?.file;
        const label = (typeof m === 'object' && m?.name) || path.basename(String(file), path.extname(String(file)));
        if (NAME.test(label) && !out.includes(label)) out.push(label);
      }
    } catch { /* mod sans resource.json lisible */ }
  }
  return out.slice(0, 32);
}

/** Variables du lancement pour la page « Personnage ». */
export function characterEnv(file, models) {
  const names = models.filter((m) => NAME.test(m) && !m.includes(',')).slice(0, 32);
  return { SIXM_CHARACTER_FILE: file, SIXM_MODELS: names.join(',') };
}

/** L'avatar enregistré par la page : { model, scale, color } (ce qui est valide seulement), ou null. */
export function readCharacter(file) {
  let text;
  try { text = fs.readFileSync(file, 'utf8'); } catch { return null; }
  const v = Object.fromEntries(text.split(/\r?\n/).map((l) => l.split('=')).filter((p) => p.length >= 2).map(([k, ...r]) => [k.trim(), r.join('=').trim()]));
  const out = {};
  if (NAME.test(v.model ?? '')) out.model = v.model;
  const scale = Number(v.scale);
  if (Number.isFinite(scale) && scale >= 25 && scale <= 300) out.scale = scale / 100;
  if (COLOR.test(v.color ?? '')) out.color = v.color;
  else if (v.color === '') out.color = null;
  return Object.keys(out).length ? out : null;
}

/** Appelle `onChange(avatar)` à chaque enregistrement de la page ; renvoie de quoi arrêter. */
export function watchCharacter(file, onChange) {
  let last = '';
  const check = () => {
    const a = readCharacter(file);
    const key = JSON.stringify(a);
    if (a && key !== last) { last = key; onChange(a); }
  };
  fs.watchFile(file, { interval: 1000, persistent: false }, check);
  return { stop: () => fs.unwatchFile(file, check), again: () => { last = ''; check(); } };
}
