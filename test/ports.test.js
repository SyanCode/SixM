import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createApp } from '../app/server.js';
import { Settings } from '../app/settings.js';
import { cleanOptions, currentId, customPort, family, isRepo, portArgs, portEnv, PORTS } from '../app/ports.js';
import { portBase } from '../app/launcher.js';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'sixm-'));

test('catalogue : ids uniques, commits épinglés, dépôts GitHub', () => {
  assert.deepEqual(PORTS.map((p) => p.id), ['victory', 'belobug-amd', 'tequesta', 'darner']);
  for (const p of PORTS) {
    assert.match(p.pinned, /^[0-9a-f]{40}$/, p.id);
    assert.ok(isRepo(p.repo), p.repo);
    for (const o of p.options) assert.ok(['bool', 'choice', 'path'].includes(o.type), `${p.id}.${o.id}`);
  }
  assert.ok(!isRepo('https://evil.example/x/y') && !isRepo('https://github.com/a') && !isRepo('git@github.com:a/b.git'));
});

test('options de lancement : variables d\'environnement du portage', () => {
  const amd = PORTS.find((p) => p.id === 'belobug-amd');
  const base = portEnv(amd, {});
  assert.equal(base.VICTORY_RELAY, '2', 'réglages du fork');
  assert.equal(base.VICTORY_THIN, '1', 'mode rapide par défaut');
  assert.equal(base.VICTORY_FSR_4K, undefined);
  const safe = portEnv(amd, { safe: true, rayTracing: true, fsr4k: 'balanced', fidelityfx: 'C:\\FSR', bogus: 1 });
  assert.equal(safe.VICTORY_THIN, undefined);
  assert.deepEqual([safe.VICTORY_UNDER_WIDE, safe.VICTORY_BVH_BUILDER, safe.VICTORY_FSR_4K, safe.VICTORY_FIDELITYFX_DIR], ['0', '1', 'balanced', 'C:\\FSR']);
  assert.deepEqual(cleanOptions(amd, { fsr4k: 'ultra', safe: 'oui' }), { safe: false, rayTracing: false, unlock: false, fsr4k: '', fidelityfx: '' });
  assert.deepEqual(portEnv(PORTS[0], { safe: true }), {}, 'VIctory : aucune option');
  const teq = PORTS.find((p) => p.id === 'tequesta');
  assert.deepEqual(portEnv(teq, {}), { VICTORY_THIN: '1', VICTORY_JOIN_PARTS: '8', VICTORY_CARD_REHASH_RUNS: '1', VICTORY_KBM_NATIVE: '1', VICTORY_PORT_STATIC: '1', VICTORY_RAW_VIEWS: '0' }, 'profil NVIDIA recommandé');
  assert.equal(portEnv(teq, { kbm: false, rawViews: true }).VICTORY_KBM_NATIVE, '0');
  const nv = PORTS.find((p) => p.id === 'darner');
  // Lancé par son propre `play`, comme sans SixM : ses réglages, aucune variable copiée.
  assert.deepEqual(portEnv(nv, {}), { SIXM_AUTOSTART: '1' }, 'écran titre passé par défaut (variable SixM : play la garde)');
  assert.deepEqual(portEnv(nv, { skipTitle: false }), {});
  const FULL = ['--set', 'DARNER_FULLSCREEN=1'];
  assert.deepEqual(portArgs(nv, {}, 'D:\\Jeu\\game.exe', 'series-x'), ['play', 'D:\\Jeu\\game.exe', '--res', '1440', '--dlss', 'quality', '--fps', '1000', ...FULL]);
  assert.deepEqual(portArgs(nv, { dlss: false, frameGen: false, native1440p: false, fps: '60', dlssMode: 'ultra', fullscreen: false }, 'g.exe', 'series-s'),
    ['play', 'g.exe', '--series-s', '--res', '4k', '--dlss', 'off', '--fps', '60'], 'plein écran laissé au menu F1');
  assert.ok(portArgs(nv, { auto: false, frameGen: true }, 'g.exe', 'series-x').includes('--framegen-ready'), 'génération d\'images prête sur demande seulement');
  assert.deepEqual(portArgs(nv, {}, 'g.exe', 'series-x', null, { firstRun: true }).slice(-3), [...FULL, '--preload'], 'shaders préparés au premier lancement');
  assert.deepEqual(portArgs(nv, {}, 'g.exe', 'series-x', null, { firstRun: true, cores: 20 }).slice(-3), ['--preload', '--set', 'DARNER_PRELOAD_JOBS=20'], 'sur tous les cœurs');
  assert.ok(!portArgs(nv, {}, 'g.exe', 'series-x', null, { cores: 20 }).join(' ').includes('PRELOAD_JOBS'), 'pas au lancement suivant');
  assert.ok(!portArgs(nv, { preload: false }, 'g.exe', 'series-x', null, { firstRun: true }).includes('--preload'));
  assert.equal(portArgs(nv, { dlssMode: 'balanced' }, 'g.exe', 'series-x')[5], 'balanced');
  assert.deepEqual(portEnv(nv, { streamline: 'D:\\SL', skipTitle: false }), { DARNER_STREAMLINE_DIR: 'D:\\SL' }, 'les dossiers passent, play les garde');
  assert.deepEqual(portArgs(PORTS[0], {}, 'g.exe', 'series-x'), ['run', 'g.exe', '--execute', '--console', 'series-x'], 'les autres : run');
  assert.equal(customPort({ repo: 'https://github.com/a/b', commit: 'x' }).pinned, null, 'sans commit : le dernier publié');
});

test('réglages : portage, options et dépôt au choix nettoyés', () => {
  const dir = tmp();
  fs.writeFileSync(path.join(dir, 'settings.json'), JSON.stringify({
    port: 'inconnu', portOptions: { 'belobug-amd': { safe: true, x: { y: 1 }, 'a b': 1 }, autre: { z: 1 } },
    customPort: { repo: 'https://exemple.com/a/b', commit: 'abc' },
  }));
  const s = new Settings(dir).value;
  assert.equal(s.port, 'victory');
  assert.deepEqual(s.portOptions, { 'belobug-amd': { safe: true } });
  assert.deepEqual(s.customPort, { repo: '', commit: '' });
  fs.rmSync(dir, { recursive: true });
});

test('réglages : VIctory-NVIDIA devenu Darner, ses options reprises, son ancien programme oublié', () => {
  const dir = tmp();
  fs.writeFileSync(path.join(dir, 'settings.json'), JSON.stringify({
    port: 'victory-nvidia', victory: 'C:\\SixM\\ports\\victory-nvidia\\game\\victory.exe', portOptions: { 'victory-nvidia': { dlss: false, fps: '60' } },
  }));
  const s = new Settings(dir).value;
  assert.deepEqual([s.port, s.victory], ['darner', '']);
  assert.deepEqual(s.portOptions, { darner: { dlss: false, fps: '60' } });
  assert.equal(currentId('tequesta'), 'tequesta');
  assert.deepEqual(family(PORTS.find((p) => p.id === 'darner')), { app: 'darner', exe: 'darner.exe', prefix: 'DARNER_', home: 'darner' });
  assert.equal(family(PORTS[0]).exe, 'victory.exe');
  fs.rmSync(dir, { recursive: true });
});

test('lancement : les variables VICTORY_ et DARNER_ du PC ne passent pas, sauf les chemins du joueur', () => {
  const env = portBase({ PATH: 'x', VICTORY_THIN: '1', DARNER_THIN: '1', DARNER_HOME: 'E:\\D', victory_cache_dir: 'C:\\c', DARNER_STREAMLINE_DIR: 'D:\\SL' });
  assert.deepEqual(env, { PATH: 'x', DARNER_HOME: 'E:\\D', victory_cache_dir: 'C:\\c', DARNER_STREAMLINE_DIR: 'D:\\SL' });
});

test('API : choisir un portage, ses options, un dépôt au choix', async () => {
  const dataDir = tmp();
  const app = await createApp({ dataDir, builderOptions: { supported: true } });
  const call = async (p, body) => {
    const res = await fetch(app.origin + p, { method: body ? 'POST' : 'GET', body: body && JSON.stringify(body), headers: { 'x-sixm-token': app.token } });
    const json = await res.json();
    if (!res.ok) throw new Error(json.error);
    return json;
  };
  try {
    let st = await call('/api/state');
    assert.deepEqual(st.ports.map((p) => p.id), ['victory', 'belobug-amd', 'tequesta', 'darner', 'custom']);
    assert.equal(st.victory.name, 'VIctory');
    assert.ok(!/VICTORY_|DARNER_/.test(JSON.stringify(st.ports)), 'les variables ne vont pas à l\'interface');

    await call('/api/ports/select', { id: 'belobug-amd' });
    st = await call('/api/state');
    assert.deepEqual([st.settings.port, st.victory.name, st.victory.repo], ['belobug-amd', 'VIctory Belobug AMD', 'https://github.com/Belobug/VIctory-Belobug-AMD.git']);
    assert.equal(st.settings.victory, '', 'pas encore installé : aucun programme à lancer');
    await assert.rejects(call('/api/ports/select', { id: 'x' }), /inconnu/);

    await call('/api/ports/options', { id: 'belobug-amd', values: { fsr4k: 'quality', rayTracing: true } });
    st = await call('/api/state');
    assert.deepEqual(st.ports.find((p) => p.id === 'belobug-amd').values, { safe: false, rayTracing: true, unlock: false, fsr4k: 'quality', fidelityfx: '' });

    await call('/api/ports/select', { id: 'custom' });
    await assert.rejects(call('/api/victory/install', {}), /indiquez d'abord le dépôt/);
    await assert.rejects(call('/api/ports/custom', { repo: 'https://exemple.com/a/b' }), /adresse attendue/);
    await assert.rejects(call('/api/ports/custom', { repo: 'https://github.com/a/b', commit: 'main' }), /commit attendu/);
    await call('/api/ports/custom', { repo: 'https://github.com/DexNom/VIctory/', commit: '' });
    st = await call('/api/state');
    const custom = st.ports.find((p) => p.id === 'custom');
    assert.deepEqual([custom.repo, custom.pinned, st.victory.name], ['https://github.com/DexNom/VIctory', null, 'Autre portage']);
  } finally {
    await app.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});
