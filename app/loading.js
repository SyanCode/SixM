import fs from 'node:fs';

/**
 * L'écran de chargement de SixM (SixM Link --loading) : SixM suit le journal du lancement de Darner (ex VIctory-NVIDIA),
 * en tire l'étape et la progression, et les écrit dans un petit fichier JSON que l'écran relit. Le chargement est
 * fini quand le module SixM dans le jeu dit que l'écran titre est passé (SIXM_READY_FILE : le jeu dessine des scènes),
 * 90 s après la première image au plus, ou à la première image si l'écran titre n'est pas passé tout seul.
 */

export const STEPS = { start: 0, shaders: 1, pipelines: 2, title: 3, world: 4 };
const nf = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ' ');

/** L'état après une ligne du journal (ou le même objet si la ligne ne dit rien de neuf). */
export function readLine(state, line) {
  let m;
  if ((m = /^(\d+) shaders in the cache, file \d+ of \d+ \(\d+ %, (\d+) % of bytes\)/.exec(line))) {
    return { ...state, step: STEPS.shaders, title: 'Traduction des shaders', detail: `${nf(m[1])} shaders · une seule fois par version`, progress: Number(m[2]) / 100 };
  }
  if ((m = /^(\d+) shaders in the cache, \d+ do not translate/.exec(line))) {
    return { ...state, step: STEPS.shaders, title: 'Traduction des shaders', detail: `${nf(m[1])} shaders prêts`, progress: 1 };
  }
  if ((m = /pipelines known, .*; (\d+) to make, \d+ processes/.exec(line))) {
    return { ...state, step: STEPS.pipelines, title: 'Préparation des pipelines', detail: `0 sur ${nf(m[1])} · une seule fois par version`, progress: 0, total: Number(m[1]) };
  }
  if ((m = /^(\d+) of (\d+)(?: in the library)?, \d+ s$/.exec(line.trim()))) {
    const [done, total] = [Number(m[1]), Number(m[2])];
    return { ...state, step: STEPS.pipelines, title: 'Préparation des pipelines', detail: `${nf(done)} sur ${nf(total)} · une seule fois par version`, progress: total ? done / total : 0 };
  }
  if (/^Shaders preloaded in /.test(line)) return { ...state, preloaded: true };
  if (/host D3D12 device ready/.test(line) && state.step === STEPS.start) {
    return { ...state, title: 'Démarrage du jeu', detail: 'Carte graphique prête' };
  }
  if (/first frame presented/.test(line)) {
    return state.skipTitle
      ? { ...state, step: STEPS.title, title: 'Écran titre', detail: 'SixM passe l\'écran titre pour vous', progress: null, firstFrameAt: Date.now() }
      : { ...state, step: STEPS.title, title: 'Écran titre', detail: '', progress: 1, done: true };
  }
  return state;
}

/** Suit un lancement : `status` est le fichier relu par l'écran de chargement. */
export class LoadingTracker {
  constructor({ log, status, ready, server = '', skipTitle = true, pid = 0, maxTitleMs = 90000, onPreloaded = () => {} }) {
    Object.assign(this, { log, status, ready, maxTitleMs, onPreloaded });
    this.state = { step: STEPS.start, title: 'Lancement de Darner', detail: 'Préparation', progress: null, server, pid, skipTitle, done: false };
    this.offset = 0;
    this.rest = '';
    try { fs.rmSync(ready, { force: true }); } catch { /* rien à effacer */ }
    this.#write();
    this.timer = setInterval(() => this.tick(), 300);
    this.timer.unref?.();
  }

  tick() {
    if (this.state.done) return this.stop();
    let text = '';
    try {
      const fd = fs.openSync(this.log, 'r');
      try {
        const size = fs.fstatSync(fd).size;
        if (size < this.offset) this.offset = 0; // un nouveau journal
        const length = Math.min(size - this.offset, 1 << 20);
        if (length > 0) {
          const buf = Buffer.alloc(length);
          fs.readSync(fd, buf, 0, length, this.offset);
          this.offset += length;
          text = buf.toString('utf8');
        }
      } finally { fs.closeSync(fd); }
    } catch { /* pas encore de journal */ }
    const before = this.state;
    if (text) {
      const lines = (this.rest + text).split(/\r?\n|\r/);
      this.rest = lines.pop();
      for (const line of lines) this.state = readLine(this.state, line);
      if (this.state.preloaded && !before.preloaded) this.onPreloaded();
    }
    if (fs.existsSync(this.ready)) this.state = { ...this.state, step: STEPS.world, title: 'Bienvenue', detail: '', progress: 1, done: true };
    else if (this.state.firstFrameAt && Date.now() - this.state.firstFrameAt > this.maxTitleMs) this.state = { ...this.state, done: true };
    if (this.state !== before) this.#write();
  }

  /** Le jeu s'est arrêté : l'écran s'en va. */
  end() { this.state = { ...this.state, done: true }; this.#write(); this.stop(); }

  stop() { clearInterval(this.timer); }

  #write() {
    const { step, title, detail, progress, server, pid, done } = this.state;
    const tmp = `${this.status}.tmp`;
    try {
      fs.writeFileSync(tmp, JSON.stringify({ step, title, detail, progress: progress ?? null, server, pid, done }));
      fs.renameSync(tmp, this.status);
    } catch { /* l'écran garde l'état d'avant */ }
  }
}
