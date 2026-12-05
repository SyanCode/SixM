# Héberger son serveur

## Depuis l'interface
- **Sur ce PC** : Héberger → Créer un serveur. Le dossier est dans `~/SixM/servers` (`SIXM_HOME` le change).
- **Ailleurs** : Héberger → Télécharger le serveur, ou Partager → Télécharger ce serveur (réglages et mods inclus).
  Dézippez sur la machine, installez Node.js 20.15 ou plus, lancez `start.bat` / `start.sh`, ou utilisez le `Dockerfile`.
  Équivalent en ligne de commande : `node bin/sixm.js pack SixM-Server.zip`.

## Mods
Un mod est un dossier avec un `resource.json` :
```json
{ "name": "accueil", "description": "Message de bienvenue", "server": ["s.js"], "client": ["c.js"] }
```
- Depuis l'interface : onglet Mods, déposez le zip du dossier, puis activez-le.
- À la main : copiez le dossier dans `resources/`. `"autostart": ["*"]` démarre tous les mods présents.

Les joueurs reçoivent la partie client à la connexion : un joueur déjà connecté doit revenir.
Menus en jeu : voir [MENUS.md](MENUS.md). Le mod `menu`, fourni avec chaque nouveau serveur, en donne un exemple complet.

## En ligne de commande
```bash
npm install
node bin/sixm.js init ../mon-serveur
node bin/sixm.js start ../mon-serveur     # ou start.bat / start.sh dans ce dossier
```
`npm link` rend la commande `sixm` disponible partout. `start.bat` et `start.sh` contiennent le chemin de
SixM : si vous déplacez SixM, corrigez ce chemin.

## server.json
| Clé | Défaut | Rôle |
|---|---|---|
| `name`, `description` | | affichés dans `info.json` |
| `host` | `null` | adresse d'écoute ; `null` = toutes, `"127.0.0.1"` = cette machine |
| `port` | `30120` | TCP |
| `maxPlayers` | `32` | |
| `password` | `""` | vide = serveur ouvert |
| `tickRate` | `20` | snapshots par seconde |
| `syncRadius` | `0` | distance de synchro, `0` = illimitée |
| `maxConnectionsPerIp` | `16` | |
| `trustProxy` | `false` | lire `X-Forwarded-For` ; uniquement derrière un reverse proxy |
| `resourcesDir`, `autostart` | `"resources"`, `[]` | ressources |
| `bansFile` | `"bans.json"` | bannissements |
| `visibility` | `"public"` | `public` : annoncé sur le réseau local et aux annuaires ; `private` : seulement par l'adresse, liste des joueurs cachée |
| `whitelist` | `false` | `true` : seuls les joueurs acceptés entrent |
| `accessFile` | `"access.json"` | liste blanche, demandes d'accès, administrateurs |
| `tags`, `motd` | `[]`, `""` | étiquettes (8 au plus) ; message d'accueil |
| `directories` | `[]` | annuaires où s'inscrire, ex. `["http://annuaire.exemple.net:30100"]` |

`SIXM_PORT` et `SIXM_PASSWORD` priment sur le fichier.

## Public ou privé, liste blanche
- **Public** : le serveur se signale sur le réseau local (onglet *Réseau local* de SixM) et s'inscrit aux annuaires de
  `directories` (onglet *Publics*). **Privé** : on le rejoint seulement avec son adresse.
- **Liste blanche** : chaque joueur a un identifiant (`sixm:…`, Réglages → Votre identité) prouvé par une clé gardée
  sur son PC ; changer de pseudo ne suffit pas pour entrer. Un joueur refusé laisse une demande : Héberger → votre
  serveur → Joueurs → Accepter. Ou en console : `whitelist`, `whitelist add sixm:…`.
- **Admins** : Joueurs → Nommer admin, ou `admin <id>` en console. Ils passent la liste blanche et voient le menu
  Administration en jeu (touche M). Un mot de passe et une liste blanche peuvent se cumuler.

## Annuaire de serveurs publics
`node bin/sixm.js directory 30100` sur une machine joignable. Les serveurs y ajoutent son adresse dans `directories`,
les joueurs dans Réglages → Annuaires. L'annuaire vérifie chaque serveur en lisant sa fiche depuis Internet : le port du
serveur doit être ouvert.

## Ouvrir le serveur aux autres
1. Pare-feu Windows, en PowerShell administrateur :
   `New-NetFirewallRule -DisplayName SixM -Direction Inbound -Protocol TCP -LocalPort 30120 -Action Allow`
2. Box / routeur : rediriger le port TCP 30120 vers la machine.
3. Les joueurs rejoignent avec votre IP publique ou un nom de domaine.

## Rejoindre
```bash
node bin/sixm.js info 203.0.113.7
node bin/sixm.js connect 203.0.113.7:30120 Pseudo
```
Mot de passe : variable `SIXM_PASSWORD`.

## Administrer
Console : `players`, `kick <id>`, `ban <id>`, `bans`, `unban <ip|identifiant>`, `say <message>`, `whitelist`,
`whitelist add|remove <identifiant>`, `admin <id> [off]`, `access reload`, `resources`, `start|stop|restart <ressource>`,
`info`, `quit`. Les bannissements (par IP et par identifiant) sont gardés dans `bans.json`.

## Limite de mémoire (Linux, systemd)
`npm start` borne déjà le tas de Node à 256 Mio (`--max-old-space-size=256`), mais pas la mémoire hors tas
(tampons, WebAssembly). Sur un serveur partagé, ajoutez une limite au service pour qu'une fuite ne prive pas les autres
services : `sudo systemctl edit <service>` (sur Mas : `mas-app-sixm.service`), puis
```ini
[Service]
MemoryHigh=450M
MemoryMax=512M
```
et `sudo systemctl restart <service>`. 512 Mio est une valeur de départ : à ajuster après avoir observé la mémoire
utilisée avec `maxPlayers` et les mods réels (`systemctl status <service>`). Au-delà de `MemoryMax`, le noyau arrête le
processus et systemd le relance.

## Sécurité
- `ws://` n'est pas chiffré, mot de passe compris. Sur Internet, placez un reverse proxy TLS devant
  (joueurs en `wss://…`), avec `host: "127.0.0.1"` et `trustProxy: true`.
- Les scripts **client** sont isolés chez les joueurs (QuickJS en WebAssembly).
- Les scripts **serveur** s'exécutent avec les droits de votre machine (`node:vm` n'est pas une sandbox) :
  n'installez que des ressources de confiance.
- Un bannissement par IP se contourne en changeant d'IP et touche tous les joueurs d'un même réseau.
