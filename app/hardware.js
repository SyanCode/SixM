import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';

/**
 * Ce PC : la carte graphique (nom, mémoire vidéo), la RAM, le processeur, et les réglages de
 * Darner (ex VIctory-NVIDIA) qui le gardent jouable. Lu une fois, sans rien installer : nvidia-smi (livré avec le
 * pilote NVIDIA), sinon le registre de Windows.
 */

const run = (file, args, timeout = 8000) => new Promise((resolve) => {
  execFile(file, args, { windowsHide: true, timeout }, (e, out) => resolve(e ? '' : String(out)));
});

/** Lignes « nom, Mio » de nvidia-smi : la carte qui a le plus de mémoire. */
export function parseNvidiaSmi(text) {
  const cards = text.split(/\r?\n/).map((l) => /^(.+?),\s*(\d+)\s*$/.exec(l.trim())).filter(Boolean)
    .map((m) => ({ gpu: m[1].trim(), vramMB: Number(m[2]) }));
  return cards.sort((a, b) => b.vramMB - a.vramMB)[0] ?? null;
}

/** Lignes « nom|octets » du registre : la carte qui a le plus de mémoire (les puces intégrées en ont peu). */
export function parseRegistry(text) {
  const cards = text.split(/\r?\n/).map((l) => /^(.+)\|(\d+)\s*$/.exec(l.trim())).filter(Boolean)
    .map((m) => ({ gpu: m[1].trim(), vramMB: Math.round(Number(m[2]) / 2 ** 20) }));
  return cards.sort((a, b) => b.vramMB - a.vramMB)[0] ?? null;
}

async function graphics() {
  const { SystemRoot = 'C:\\Windows', ProgramFiles = 'C:\\Program Files' } = process.env;
  for (const smi of [path.join(SystemRoot, 'System32', 'nvidia-smi.exe'), path.join(ProgramFiles, 'NVIDIA Corporation', 'NVSMI', 'nvidia-smi.exe')]) {
    const card = parseNvidiaSmi(await run(smi, ['--query-gpu=name,memory.total', '--format=csv,noheader,nounits']));
    if (card) return card;
  }
  const script = "Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0*' -ErrorAction SilentlyContinue"
    + " | Where-Object { $_.'HardwareInformation.qwMemorySize' } | ForEach-Object { \"$($_.DriverDesc)|$($_.'HardwareInformation.qwMemorySize')\" }";
  return parseRegistry(await run(path.join(SystemRoot, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe'), ['-NoProfile', '-NonInteractive', '-Command', script], 15000));
}

/** Ce PC, ou null hors de Windows. */
export async function detect() {
  if (process.platform !== 'win32') return null;
  const card = await graphics().catch(() => null);
  return {
    gpu: card?.gpu ?? '', vramMB: card?.vramMB ?? 0,
    ramGB: Math.round(os.totalmem() / 2 ** 30), threads: os.cpus().length, cpu: os.cpus()[0]?.model?.trim() ?? '',
  };
}

/** « NVIDIA GeForce RTX 4070 Laptop GPU » : { series: 40, model: 70, laptop: true } ; autre carte : null. */
export function rtx(name = '') {
  const m = /RTX\s*(\d{2})(\d{2})/i.exec(name);
  if (!m || !/nvidia|geforce/i.test(name)) return null;
  return { series: Number(m[1]), model: Number(m[2]), laptop: /laptop|mobile|max-q/i.test(name) };
}

export const TIERS = ['Minimal', 'Bas', 'Moyen', 'Élevé', 'Très élevé'];

/**
 * Réglages de Darner (l'ancien VIctory-NVIDIA) pour ce PC : le plus beau qui reste jouable. Le portage est lourd (environ
 * 28 images/s en 1440p sur une RTX 5070) : la marge vient du profil Series S, de la scène en 1080p, du
 * DLSS en mode Performance et de la génération d'images des RTX 40 et 50. La RAM compte aussi (32 Go
 * conseillés) : en dessous, moins de mémoire demandée.
 * Renvoie { tier, label, console, res, dlss, framegen, fps } (valeurs du lanceur `darner play`).
 */
export function recommend(pc) {
  const card = rtx(pc?.gpu);
  const vram = (pc?.vramMB ?? 0) / 1024, ram = pc?.ramGB ?? 0;
  let tier;
  if (!card || card.series < 20) tier = 0;
  else {
    // Puissance : 50 > 40 > 30 > 20, et dans une série 90 > 80 > 70 > 60 > 50.
    const power = (card.series - 20) / 10 + (card.model - 50) / 20;
    tier = power >= 3.5 ? 4 : power >= 2.5 ? 3 : power >= 1.5 ? 2 : 1;
    if (card.laptop) tier -= 1;
    if (vram && vram < 7.5) tier = Math.min(tier, 1);
    else if (vram && vram < 11.5) tier = Math.min(tier, 2);
    else if (vram && vram < 15.5) tier = Math.min(tier, 3);
    tier = Math.max(tier, 1);
  }
  if (ram && ram < 15) tier = Math.min(tier, 1);
  else if (ram && ram < 30) tier = Math.min(tier, 2);
  const fg = card && card.series >= 40; // génération d'images DLSS : RTX 40 et 50
  const settings = [
    { console: 'series-s', res: '1080to1440', dlss: card ? 'performance' : 'off', framegen: 0, fps: '30' },
    { console: 'series-s', res: '1080to1440', dlss: 'ultraperformance', framegen: fg ? 2 : 0, fps: fg ? '60' : '30' },
    { console: 'series-x', res: '1080to1440', dlss: 'performance', framegen: fg ? 2 : 0, fps: fg ? '120' : '30' },
    { console: 'series-x', res: '1440', dlss: fg ? 'balanced' : 'performance', framegen: fg ? 2 : 0, fps: fg ? '1000' : '60' },
    { console: 'series-x', res: '1440', dlss: 'quality', framegen: fg ? (card.series >= 50 ? 3 : 2) : 0, fps: '1000' },
  ][tier];
  return { tier, label: TIERS[tier], ...settings };
}

const DLSS = { off: 'sans DLSS', dlaa: 'DLAA', quality: 'DLSS Qualité', balanced: 'DLSS Équilibré', performance: 'DLSS Performance', ultraperformance: 'DLSS Ultra performance' };
const RES = { 1440: '2560×1440', '1080to1440': '1080p vers 1440p', '4k': '3840×2160' };

/**
 * Ce que le menu F1 en dit (SIXM_PC : trois lignes séparées par « | ») et applique (SIXM_RECOMMENDED).
 * prefix : celui des variables du portage (VICTORY_, DARNER_).
 */
export function menuEnv(pc, r = recommend(pc), prefix = 'VICTORY_') {
  if (!pc) return {};
  const card = pc.gpu ? `${pc.gpu.replace(/^NVIDIA\s+/i, '')}${pc.vramMB ? `, ${Math.round(pc.vramMB / 1024)} Go de mémoire vidéo` : ''}` : 'Carte graphique inconnue';
  const picture = [r.console === 'series-s' ? 'Series S' : 'Series X', r.console === 'series-s' ? null : RES[r.res], DLSS[r.dlss]].filter(Boolean).join(', ');
  const pace = [r.framegen ? `Génération d'images ${r.framegen}×` : 'Sans génération d\'images', r.fps === '1000' ? 'sans limite d\'images/s' : `${r.fps} images/s au plus`].join(', ');
  return {
    SIXM_PC: [`Détecté : ${card}, ${pc.ramGB} Go de RAM`, `Profil ${r.label} : ${picture}`, `${pace}. Entrée : appliquer et relancer.`].join('|'),
    SIXM_RECOMMENDED: [['CONSOLE', r.console], ['RES', r.res], ['DLSS', r.dlss], ['FRAMEGEN', r.framegen], ['FPS', r.fps]]
      .map(([k, v]) => `${prefix}MENU_${k}=${v}`).join(';'),
  };
}

/** Une ligne pour l'interface de SixM. */
export function summary(pc, r = recommend(pc)) {
  if (!pc) return '';
  return `${pc.gpu ? pc.gpu.replace(/^NVIDIA\s+/i, '') : 'carte inconnue'}${pc.vramMB ? ` (${Math.round(pc.vramMB / 1024)} Go)` : ''}, ${pc.ramGB} Go de RAM : profil ${r.label}.`;
}
