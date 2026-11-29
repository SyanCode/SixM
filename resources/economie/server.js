// Argent des joueurs (menu « Argent », touche M ou F7). Le solde est gardé d'une partie à l'autre
// (sixm.storage), par identifiant SixM. Un salaire tombe régulièrement ; on peut donner de l'argent à un joueur ;
// les admins peuvent en ajouter ou en retirer.
//
// Dans le jeu : si le profil local du joueur déclare une valeur `money` (value.money = i32, … : docs/MENUS.md),
// son argent du mode histoire affiche ce solde, réécrit à chaque image (le serveur fait foi).

const START = 5000; // à la première venue
const SALARY = 500;
const SALARY_MINUTES = 10;
const MAX = 1_000_000_000;
const GREEN = '#30a46c', RED = '#e5484d', GOLD = '#f5a524';

const keyOf = (p) => (p.uid ? `uid:${p.uid}` : `nom:${String(p.name).replace(/[^\w.-]/g, '_').slice(0, 24)}`);
const money = (n) => `$ ${String(Math.trunc(n)).replace(/\B(?=(\d{3})+(?!\d))/g, ' ')}`;

function balance(p) {
  const v = sixm.storage.get(`solde:${keyOf(p)}`);
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  sixm.storage.set(`solde:${keyOf(p)}`, START);
  return START;
}

function history(p) {
  const h = sixm.storage.get(`historique:${keyOf(p)}`);
  return Array.isArray(h) ? h : [];
}

/** Ajoute (ou retire, montant négatif) de l'argent : le nouveau solde, ou null s'il n'y en a pas assez. */
function change(id, amount, reason) {
  const p = sixm.getPlayer(id);
  if (!p || !Number.isFinite(amount)) return null;
  const now = balance(p), next = Math.min(MAX, now + Math.trunc(amount));
  if (next < 0) return null;
  sixm.storage.set(`solde:${keyOf(p)}`, next);
  sixm.storage.set(`historique:${keyOf(p)}`, [{ amount: Math.trunc(amount), reason: String(reason).slice(0, 48), at: Date.now() }, ...history(p)].slice(0, 10));
  toGame(id);
  return next;
}

/** L'argent du mode histoire, si le profil du joueur le permet. */
function toGame(id) {
  const p = sixm.getPlayer(id);
  if (p?.game?.values?.some((v) => v.name === 'money')) sixm.game.set(id, 'money', Math.min(balance(p), 2 ** 31 - 1), { hold: true });
}

sixm.on('playerConnected', (p) => {
  const first = sixm.storage.get(`solde:${keyOf(p)}`) === null;
  const b = balance(p);
  sixm.notify(p.id, { title: 'Argent', text: first ? `Bienvenue : ${money(b)} pour commencer` : `Votre solde : ${money(b)}`, icon: 'money', color: GREEN });
  toGame(p.id);
});
sixm.on('gameAbilities', (p) => toGame(p.id));

setInterval(() => {
  for (const p of sixm.getPlayers()) {
    if (change(p.id, SALARY, 'Salaire') !== null) sixm.notify(p.id, { title: 'Salaire', text: `+${money(SALARY)}`, icon: 'money', color: GREEN, seconds: 4 });
  }
}, SALARY_MINUTES * 60_000);

// --- Menu ----------------------------------------------------------------------------------------------

const choice = new Map(); // id joueur -> { target: uid ou nom, amount }
sixm.on('playerDropped', (p) => choice.delete(p.id));
const others = (viewer) => sixm.getPlayers().filter((p) => p.id !== viewer.id);

function moneyMenu(viewer) {
  const me = sixm.getPlayer(viewer.id);
  const c = choice.get(viewer.id) ?? { target: null, amount: 1000 };
  choice.set(viewer.id, c);
  const list = others(viewer);
  const at = Math.max(0, list.findIndex((p) => keyOf(p) === c.target));
  const items = [
    { id: 'solde', label: 'Solde', icon: 'money', right: money(balance(me)), disabled: true, description: `Salaire : ${money(SALARY)} toutes les ${SALARY_MINUTES} minutes.` },
    { type: 'separator', label: 'Donner de l\'argent' },
    list.length
      ? { id: 'cible', type: 'list', label: 'À', icon: 'user', options: list.map((p) => p.name), value: at }
      : { id: 'cible', label: 'À', icon: 'user', right: 'personne d\'autre en ligne', disabled: true },
    { id: 'montant', type: 'slider', label: 'Montant', icon: 'money', min: 100, max: 50000, step: 100, value: c.amount, right: money(c.amount) },
    { id: 'donner', label: 'Envoyer', icon: 'gift', confirm: true, disabled: !list.length },
    { type: 'separator', label: 'Historique' },
    ...history(me).slice(0, 5).map((h, i) => ({ id: `h${i}`, label: h.reason, right: `${h.amount >= 0 ? '+' : '−'}${money(Math.abs(h.amount))}`, disabled: true })),
  ];
  if (me.admin) {
    items.push(
      { type: 'separator', label: 'Administration' },
      { id: 'ajouter', label: `Ajouter le montant à ${list[at]?.name ?? 'moi'}`, icon: 'crown' },
      { id: 'retirer', label: `Retirer le montant à ${list[at]?.name ?? 'moi'}`, icon: 'crown', confirm: true },
    );
  }
  return { id: 'argent', title: 'Argent', subtitle: money(balance(me)), color: GREEN, items };
}

sixm.addMenu({ id: 'argent', label: 'Argent', icon: 'money', description: 'Votre solde, donner de l\'argent.', open: moneyMenu });

sixm.onMenu('argent', (player, item, value) => {
  const c = choice.get(player.id) ?? { target: null, amount: 1000 };
  choice.set(player.id, c);
  const list = others(player);
  const target = list.find((p) => keyOf(p) === c.target) ?? list[0];
  if (item === 'cible' && Number.isInteger(value) && list[value]) c.target = keyOf(list[value]);
  else if (item === 'montant' && Number.isFinite(value)) c.amount = Math.min(50000, Math.max(100, Math.round(value / 100) * 100));
  else if (item === 'donner' && target) {
    if (change(player.id, -c.amount, `Envoyé à ${target.name}`) === null) {
      sixm.notify(player.id, { title: 'Argent', text: 'Solde insuffisant', icon: 'money', color: RED });
    } else {
      change(target.id, c.amount, `Reçu de ${player.name}`);
      sixm.notify(player.id, { title: 'Argent', text: `${money(c.amount)} envoyés à ${target.name}`, icon: 'gift', color: GREEN });
      sixm.notify(target.id, { title: 'Argent', text: `${player.name} vous a envoyé ${money(c.amount)}`, icon: 'gift', color: GREEN });
    }
  } else if ((item === 'ajouter' || item === 'retirer') && sixm.isAdmin(player.id)) {
    const who = target ?? sixm.getPlayer(player.id);
    const sign = item === 'ajouter' ? 1 : -1;
    const done = change(who.id, sign * c.amount, item === 'ajouter' ? 'Ajouté par un admin' : 'Retiré par un admin');
    sixm.notify(player.id, done === null
      ? { title: 'Argent', text: `${who.name} n'a pas assez`, icon: 'money', color: RED }
      : { title: 'Argent', text: `${who.name} : ${money(done)}`, icon: 'crown', color: GOLD });
  } else return;
  sixm.openMenu(player.id, moneyMenu(player));
});
