import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { characterEnv, localModels, readCharacter, watchCharacter } from '../app/character.js';
import { createServer } from '../server/index.js';
import { SixMClient } from '../client/client.js';
import { MockAdapter } from '../client/adapters/mock.js';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'sixm-'));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (cond, what, ms = 5000) => {
  const end = Date.now() + ms;
  while (!cond()) {
    if (Date.now() > end) assert.fail(`délai dépassé : ${what}`);
    await wait(20);
  }
};

test('page « Personnage » : modèles proposés au jeu, avatar relu de son fichier', async () => {
  assert.deepEqual(localModels('resources'), ['sixm:humain', 'robot']);
  assert.deepEqual(localModels(path.join(tmp(), 'absent')), ['sixm:humain']);
  assert.deepEqual(characterEnv('C:\\x\\character.txt', ['sixm:humain', 'robot', 'a,b', '']), { SIXM_CHARACTER_FILE: 'C:\\x\\character.txt', SIXM_MODELS: 'sixm:humain,robot' });
  const file = path.join(tmp(), 'character.txt');
  assert.equal(readCharacter(file), null);
  fs.writeFileSync(file, '# Saved by the F1 menu (SixM)\r\nhide=1\r\nparts=00ff,1234\r\nmodel=robot\r\nscale=150\r\ncolor=#e5484d\r\n');
  assert.deepEqual(readCharacter(file), { model: 'robot', scale: 1.5, color: '#e5484d' });
  fs.writeFileSync(file, 'model=../evil\nscale=9000\ncolor=\n');
  assert.deepEqual(readCharacter(file), { color: null }, 'le reste est refusé');

  const seen = [];
  const w = watchCharacter(file, (a) => seen.push(a));
  await wait(1100); // une autre date de modification que l'écriture d'avant
  fs.writeFileSync(file, 'model=robot\nscale=100\ncolor=\n');
  await until(() => seen.length === 1, 'changement vu', 15000);
  assert.deepEqual(seen[0], { model: 'robot', scale: 1, color: null });
  w.again();
  assert.equal(seen.length, 2, 'renvoyé à la connexion à un serveur');
  w.stop();
});

test('page « Personnage » : l\'avatar choisi arrive au serveur, vérifié, et les autres le voient', async () => {
  const srv = await createServer({ name: 't', port: 0, tickRate: 50, resourcesDir: 'resources', autostart: ['avatars'] });
  const url = `ws://localhost:${srv.net.port}`;
  const a = new MockAdapter(), b = new MockAdapter();
  const ca = new SixMClient({ url, name: 'Ana', adapter: a, posIntervalMs: 20 });
  const cb = new SixMClient({ url, name: 'Bob', adapter: b, posIntervalMs: 20 });
  await ca.connect(); await cb.connect();
  a.local = { x: 1, y: 2, z: 3, h: 0 };
  await until(() => b.remotes.get(ca.id)?.avatar, 'Ana vue par Bob');
  ca.setAvatar({ model: 'robot', scale: 1.5, color: '#E5484D' });
  await until(() => b.remotes.get(ca.id)?.avatar?.model === 'robot', 'robot vu par Bob');
  assert.deepEqual(b.remotes.get(ca.id).avatar, { model: 'robot', scale: 1.5, color: '#e5484d' });
  await wait(550);
  ca.setAvatar({ model: 'inconnu', scale: 99 });
  await wait(300);
  assert.deepEqual(b.remotes.get(ca.id).avatar, { model: 'robot', scale: 10, color: '#e5484d' }, 'modèle inconnu refusé, taille bornée');
  await ca.disconnect(); await cb.disconnect();
  await srv.stop();
});
