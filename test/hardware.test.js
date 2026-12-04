import { test } from 'node:test';
import assert from 'node:assert/strict';
import { menuEnv, parseNvidiaSmi, parseRegistry, recommend, rtx, summary } from '../app/hardware.js';
import { portArgs, PORTS } from '../app/ports.js';

const pc = (gpu, vramGB, ramGB = 32) => ({ gpu, vramMB: vramGB * 1024, ramGB, threads: 16, cpu: '' });

test('lecture de la carte : nvidia-smi et registre, la plus grosse mémoire', () => {
  assert.deepEqual(parseNvidiaSmi('NVIDIA GeForce RTX 4070, 12282\r\n'), { gpu: 'NVIDIA GeForce RTX 4070', vramMB: 12282 });
  assert.equal(parseNvidiaSmi(''), null);
  assert.deepEqual(parseRegistry('Intel(R) UHD Graphics|134217728\nNVIDIA GeForce RTX 3060|12884901888\n'), { gpu: 'NVIDIA GeForce RTX 3060', vramMB: 12288 });
  assert.deepEqual(rtx('NVIDIA GeForce RTX 4070 Laptop GPU'), { series: 40, model: 70, laptop: true });
  assert.equal(rtx('NVIDIA GeForce GTX 1660'), null);
  assert.equal(rtx('AMD Radeon RX 7900 XTX'), null);
});

test('profils : le plus beau qui reste jouable', () => {
  const t = (...a) => recommend(pc(...a)).label;
  assert.equal(t('NVIDIA GeForce RTX 5090', 32), 'Très élevé');
  assert.equal(recommend(pc('NVIDIA GeForce RTX 5090', 32)).framegen, 3);
  assert.equal(t('NVIDIA GeForce RTX 4090', 24), 'Très élevé');
  assert.equal(t('NVIDIA GeForce RTX 5070', 12), 'Élevé');
  assert.equal(t('NVIDIA GeForce RTX 4060', 8), 'Moyen');
  assert.equal(t('NVIDIA GeForce RTX 3060', 12), 'Moyen');
  assert.equal(t('NVIDIA GeForce RTX 2060', 6), 'Bas');
  assert.equal(t('NVIDIA GeForce RTX 4080 Laptop GPU', 12), 'Élevé', 'portable : un cran de moins');
  assert.equal(t('NVIDIA GeForce RTX 4090', 24, 16), 'Moyen', 'peu de RAM');
  assert.equal(t('NVIDIA GeForce RTX 4090', 24, 8), 'Bas');
  const low = recommend(pc('NVIDIA GeForce GTX 1660', 6));
  assert.deepEqual([low.label, low.console, low.dlss, low.framegen, low.fps], ['Minimal', 'series-s', 'off', 0, '30']);
  // Pas de génération d'images DLSS avant les RTX 40.
  assert.equal(recommend(pc('NVIDIA GeForce RTX 3080', 10)).framegen, 0);
  assert.equal(recommend(pc('NVIDIA GeForce RTX 4060', 8)).framegen, 2);
});

test('lancement : réglages adaptés par défaut, ceux choisis sinon ; le menu F1 sait les remettre', () => {
  const nv = PORTS.find((p) => p.id === 'darner'), rig = pc('NVIDIA GeForce RTX 4060', 8, 16);
  assert.deepEqual(portArgs(nv, {}, 'g.exe', 'series-x', rig), ['play', 'g.exe', '--res', '1080to1440', '--dlss', 'performance', '--framegen', '2', '--fps', '120', '--set', 'DARNER_FULLSCREEN=1']);
  assert.deepEqual(portArgs(nv, {}, 'g.exe', 'series-s', rig).slice(0, 3), ['play', 'g.exe', '--series-s'], 'Series S choisie : gardée');
  assert.deepEqual(portArgs(nv, { auto: false, fullscreen: false }, 'g.exe', 'series-x', rig), ['play', 'g.exe', '--res', '1440', '--dlss', 'quality', '--fps', '1000']);
  assert.deepEqual(portArgs(nv, { fullscreen: false }, 'g.exe', 'series-x', null), ['play', 'g.exe', '--res', '1440', '--dlss', 'quality', '--fps', '1000'], 'PC pas encore lu');
  const env = menuEnv(rig);
  assert.equal(env.SIXM_RECOMMENDED, 'VICTORY_MENU_CONSOLE=series-x;VICTORY_MENU_RES=1080to1440;VICTORY_MENU_DLSS=performance;VICTORY_MENU_FRAMEGEN=2;VICTORY_MENU_FPS=120');
  assert.match(menuEnv(rig, undefined, 'DARNER_').SIXM_RECOMMENDED, /^DARNER_MENU_CONSOLE=series-x;/, 'les variables de Darner');
  assert.equal(env.SIXM_PC.split('|').length, 3);
  assert.match(env.SIXM_PC, /^Détecté : GeForce RTX 4060, 8 Go de mémoire vidéo, 16 Go de RAM\|Profil Moyen : /);
  assert.deepEqual(menuEnv(null), {});
  assert.match(summary(rig), /profil Moyen/);
});
