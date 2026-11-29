import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createServer } from '../server/index.js';
import { SixMClient } from '../client/client.js';
import { MockAdapter } from '../client/adapters/mock.js';
import { Storage } from '../server/storage.js';

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (cond, what, ms = 5000) => {
  const end = Date.now() + ms;
  while (!cond()) {
    if (Date.now() > end) assert.fail(`délai dépassé : ${what}`);
    await wait(20);
  }
};
const page = (menu) => {
  let m = menu;
  for (const id of menu?.open ?? []) m = m?.items.find((i) => i.id === id)?.menu;
  return m ?? null;
};
const item = (menu, id) => page(menu)?.items?.find((i) => i.id === id);

test('stockage des ressources : copié, borné, écrit sur disque et relu', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sixm-'));
  const s = new Storage(dir), api = s.api('eco');
  const v = { a: [1, 2] };
  api.set('solde:uid:x', v);
  v.a.push(3);
  assert.deepEqual(api.get('solde:uid:x'), { a: [1, 2] }, 'copie');
  assert.equal(api.get('absent', 7), 7);
  assert.throws(() => api.set('pas de espaces', 1));
  assert.throws(() => api.set('gros', 'x'.repeat(1 << 21)));
  s.flush();
  assert.deepEqual(new Storage(dir).api('eco').get('solde:uid:x'), { a: [1, 2] });
  assert.deepEqual(new Storage(dir).api('autre').keys(), [], 'une ressource ne voit pas les données des autres');
});

test('économie : solde de départ, virement entre joueurs, gardé d\'une partie à l\'autre', async (t) => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'sixm-'));
  const start = () => createServer({ name: 't', port: 0, tickRate: 50, resourcesDir: 'resources', autostart: ['economie'], dataDir });
  let srv = await start();
  const url = () => `ws://localhost:${srv.net.port}`;
  const ca = new SixMClient({ url: url(), name: 'Ana', adapter: new MockAdapter(), posIntervalMs: 50 });
  const cb = new SixMClient({ url: url(), name: 'Bob', adapter: new MockAdapter(), posIntervalMs: 50 });
  t.after(async () => { await ca.disconnect(); await cb.disconnect(); await srv.stop(); });
  await ca.connect(); await cb.connect();
  await until(() => ca.notices.some((n) => /5 000/.test(n.text)), 'solde de départ annoncé');

  ca.openMenu();
  await until(() => ca.menu?.id === 'sixm:main', 'menu principal');
  ca.selectMenu('sixm:main', 'argent');
  await until(() => item(ca.menu, 'solde'), 'menu Argent');
  assert.equal(item(ca.menu, 'solde').right, '$ 5 000');
  ca.selectMenu('argent', 'montant', 1500);
  ca.selectMenu('argent', 'donner');
  await until(() => cb.notices.some((n) => /Ana vous a envoyé \$ 1 500/.test(n.text)), 'Bob prévenu');
  await until(() => item(ca.menu, 'solde')?.right === '$ 3 500', 'solde d\'Ana');
  ca.selectMenu('argent', 'montant', 50000);
  ca.selectMenu('argent', 'donner');
  await until(() => ca.notices.some((n) => n.text === 'Solde insuffisant'), 'refus');

  await ca.disconnect(); await cb.disconnect();
  await srv.stop();
  srv = await start();
  const again = new SixMClient({ url: url(), name: 'Bob', adapter: new MockAdapter(), posIntervalMs: 50 });
  await again.connect();
  await until(() => again.notices.some((n) => n.text === 'Votre solde : $ 6 500'), 'solde de Bob gardé');
  await again.disconnect();
});
