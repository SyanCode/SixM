import fs from 'node:fs';
import path from 'node:path';

const MAX_BYTES = 1 << 20; // par ressource
const MAX_KEYS = 10000;
const KEY = /^[\w:.@-]{1,128}$/;

/**
 * Données gardées par les ressources d'un serveur (`sixm.storage`) : un fichier JSON par ressource dans
 * `<dossier>/storage/`, écrit peu après chaque changement (et à l'arrêt). Sans dossier : en mémoire.
 */
export class Storage {
  constructor(dir = null) {
    this.dir = dir ? path.join(dir, 'storage') : null;
    this.data = new Map(); // ressource -> Map(clé -> texte JSON)
    this.dirty = new Set();
    this.timer = null;
  }

  #load(resource) {
    if (this.data.has(resource)) return this.data.get(resource);
    const map = new Map();
    if (this.dir) {
      try {
        const raw = JSON.parse(fs.readFileSync(this.#file(resource), 'utf8'));
        for (const [k, v] of Object.entries(raw && typeof raw === 'object' ? raw : {})) if (KEY.test(k)) map.set(k, JSON.stringify(v));
      } catch { /* rien encore */ }
    }
    this.data.set(resource, map);
    return map;
  }

  #file(resource) { return path.join(this.dir, `${resource}.json`); }

  /** L'API d'une ressource. Les valeurs sont copiées (JSON) : la ressource ne garde aucune référence. */
  api(resource) {
    const check = (key) => { if (typeof key !== 'string' || !KEY.test(key)) throw new Error('clé invalide (128 caractères : lettres, chiffres, _ : . @ -)'); };
    return {
      get: (key, fallback = null) => {
        check(key);
        const v = this.#load(resource).get(key);
        return v === undefined ? fallback : JSON.parse(v);
      },
      set: (key, value) => {
        check(key);
        const map = this.#load(resource);
        if (value === undefined || value === null) map.delete(key);
        else {
          const text = JSON.stringify(value);
          if (text === undefined) throw new Error('valeur non enregistrable');
          if (!map.has(key) && map.size >= MAX_KEYS) throw new Error(`plus de ${MAX_KEYS} clés`);
          const size = [...map.values()].reduce((n, v) => n + v.length, 0) - (map.get(key)?.length ?? 0) + text.length;
          if (size > MAX_BYTES) throw new Error('données trop grosses (1 Mio par ressource)');
          map.set(key, text);
        }
        this.#later(resource);
      },
      delete: (key) => { check(key); if (this.#load(resource).delete(key)) this.#later(resource); },
      keys: () => [...this.#load(resource).keys()],
    };
  }

  #later(resource) {
    this.dirty.add(resource);
    if (this.dir && !this.timer) this.timer = setTimeout(() => this.flush(), 500);
  }

  /** Écrit ce qui a changé (fichier temporaire puis renommage : jamais à moitié écrit). */
  flush() {
    clearTimeout(this.timer);
    this.timer = null;
    if (!this.dir) return this.dirty.clear();
    fs.mkdirSync(this.dir, { recursive: true });
    for (const resource of this.dirty) {
      const map = this.data.get(resource) ?? new Map();
      const text = `{${[...map].map(([k, v]) => `\n  ${JSON.stringify(k)}: ${v}`).join(',')}\n}\n`;
      const tmp = `${this.#file(resource)}.tmp`;
      fs.writeFileSync(tmp, text);
      fs.renameSync(tmp, this.#file(resource));
    }
    this.dirty.clear();
  }
}
