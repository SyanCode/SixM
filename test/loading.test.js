import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { LoadingTracker, readLine, STEPS } from '../app/loading.js';

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

test('écran de chargement : les lignes du lancement deviennent étapes et progression', () => {
  let s = { step: STEPS.start, skipTitle: true };
  s = readLine(s, '18000 shaders in the cache, file 27 of 34 (79 %, 84 % of bytes), 131 s');
  assert.deepEqual([s.step, s.progress, s.detail], [STEPS.shaders, 0.84, '18 000 shaders · une seule fois par version']);
  s = readLine(s, '83591 pipelines known, 0 made before (519f4ba314404217, on NVIDIA GeForce RTX 5060), 0 bad; 3219 to make, 13 processes');
  assert.deepEqual([s.step, s.progress], [STEPS.pipelines, 0]);
  s = readLine(s, '1284 of 3219, 410 s');
  assert.equal(s.detail, '1 284 sur 3 219 · une seule fois par version');
  assert.ok(Math.abs(s.progress - 1284 / 3219) < 1e-9);
  assert.equal(readLine(s, 'n\'importe quoi'), s, 'rien de neuf : le même état');
  const title = readLine(s, '2026-11-29T20:15:58Z  INFO victory_gpu::host: first frame presented ms=12000');
  assert.deepEqual([title.step, title.done ?? false], [STEPS.title, false], 'écran titre passé : on attend le monde');
  assert.equal(readLine({ ...s, skipTitle: false }, 'first frame presented').done, true, 'sinon : fini à la première image');
});

test('écran de chargement : suit le journal et s\'arrête quand le monde est dessiné', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sixm-'));
  const at = (f) => path.join(dir, f);
  fs.writeFileSync(at('victory.log'), '');
  let preloaded = 0;
  const t = new LoadingTracker({ log: at('victory.log'), status: at('loading.json'), ready: at('ready.txt'), server: 'Mon serveur', pid: 42, onPreloaded: () => preloaded++ });
  const read = () => JSON.parse(fs.readFileSync(at('loading.json'), 'utf8'));
  assert.deepEqual([read().step, read().server, read().pid, read().done], [0, 'Mon serveur', 42, false]);
  fs.appendFileSync(at('victory.log'), '500 shaders in the cache, file 1 of 34 (3 %, 10 % of bytes), 2 s\nmoitié de li');
  await wait(450);
  assert.deepEqual([read().step, read().progress], [STEPS.shaders, 0.1]);
  assert.equal(preloaded, 0);
  fs.appendFileSync(at('victory.log'), 'gne\nShaders preloaded in 12.5 min. Starting the game.\n');
  await wait(450);
  assert.equal(preloaded, 1, 'préparation finie : retenue');
  fs.writeFileSync(at('ready.txt'), 'world');
  await wait(450);
  assert.deepEqual([read().step, read().done], [STEPS.world, true]);
  t.stop();
});
