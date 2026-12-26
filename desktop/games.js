'use strict'

// Known games: executable name (lowercase, without extension) -> name shown on the profile.
// Only processes listed here are ever reported; the rest of the process list never leaves the machine.
const KNOWN_GAMES = {
  // Shooters
  cs2: 'Counter-Strike 2',
  csgo: 'Counter-Strike: GO',
  valorant: 'VALORANT',
  'valorant-win64-shipping': 'VALORANT',
  r5apex: 'Apex Legends',
  'r5apex_dx12': 'Apex Legends',
  overwatch: 'Overwatch 2',
  'rainbowsix': 'Rainbow Six Siege',
  rainbowsix_vulkan: 'Rainbow Six Siege',
  'cod': 'Call of Duty',
  modernwarfare: 'Call of Duty',
  'cod24-cod': 'Call of Duty',
  'fortniteclient-win64-shipping': 'Fortnite',
  'pubg': 'PUBG',
  'tslgame': 'PUBG',
  destiny2: 'Destiny 2',
  helldivers2: 'Helldivers 2',
  'deadlock': 'Deadlock',
  // MOBA / strategy / card
  dota2: 'Dota 2',
  'league of legends': 'League of Legends',
  leagueclient: 'League of Legends',
  'league of legends.app': 'League of Legends',
  'age2_x1': 'Age of Empires II',
  hearthstone: 'Hearthstone',
  // Survival / sandbox / RPG
  minecraft: 'Minecraft',
  minecraftlauncher: 'Minecraft',
  javaw: null, // too generic, ignored
  terraria: 'Terraria',
  'stardew valley': 'Stardew Valley',
  rust: 'Rust',
  rustclient: 'Rust',
  'valheim': 'Valheim',
  'palworld-win64-shipping': 'Palworld',
  'baldursgate3': 'Baldur\'s Gate 3',
  bg3: 'Baldur\'s Gate 3',
  bg3_dx11: 'Baldur\'s Gate 3',
  eldenring: 'Elden Ring',
  'cyberpunk2077': 'Cyberpunk 2077',
  'witcher3': 'The Witcher 3',
  gta5: 'Grand Theft Auto V',
  'gtavlauncher': 'Grand Theft Auto V',
  rdr2: 'Red Dead Redemption 2',
  'skyrimse': 'Skyrim',
  'fallout4': 'Fallout 4',
  'hogwartslegacy': 'Hogwarts Legacy',
  'wow': 'World of Warcraft',
  'wowclassic': 'World of Warcraft Classic',
  'ffxiv_dx11': 'Final Fantasy XIV',
  'genshinimpact': 'Genshin Impact',
  'yuanshen': 'Genshin Impact',
  'starrail': 'Honkai: Star Rail',
  'zenlesszonezero': 'Zenless Zone Zero',
  'lostark': 'Lost Ark',
  aion2: 'AION 2',
  'diablo iv': 'Diablo IV',
  'poe2': 'Path of Exile 2',
  pathofexile: 'Path of Exile',
  // Sports / racing / party
  fc25: 'EA SPORTS FC 25',
  fc24: 'EA SPORTS FC 24',
  fifa23: 'FIFA 23',
  rocketleague: 'Rocket League',
  'forzahorizon5': 'Forza Horizon 5',
  'amongus': 'Among Us',
  'among us': 'Among Us',
  'fallguys_client_game': 'Fall Guys',
  'phasmophobia': 'Phasmophobia',
  'content warning': 'Content Warning',
  'lethal company': 'Lethal Company',
  'repo': 'R.E.P.O.',
  'roblox': 'Roblox',
  robloxplayerbeta: 'Roblox',
  // Other
  'osu!': 'osu!',
  'geometrydash': 'Geometry Dash',
  'celeste': 'Celeste',
  'hades': 'Hades',
  'hollow_knight': 'Hollow Knight',
  'hollow knight': 'Hollow Knight',
  'factorio': 'Factorio',
  'satisfactory': 'Satisfactory',
  'eurotrucksimulator2': 'Euro Truck Simulator 2',
  'eurotrucks2': 'Euro Truck Simulator 2',
  'tf2': 'Team Fortress 2',
  'hl2': 'Half-Life 2',
  'left4dead2': 'Left 4 Dead 2',
  'warframe.x64': 'Warframe',
  'brawlhalla': 'Brawlhalla',
  'cs2.exe': 'Counter-Strike 2',
}

/** Turns a process name/path into the key used by KNOWN_GAMES. */
function normalizeProcessName(raw) {
  if (typeof raw !== 'string') return ''
  const base = raw.trim().split(/[\\/]/).pop() || ''
  return base
    .toLowerCase()
    .replace(/\.(exe|app)$/, '')
}

/** Returns the display name of the first known game among `processNames`, or null. */
function findGame(processNames) {
  for (const raw of processNames) {
    const key = normalizeProcessName(raw)
    if (key && Object.prototype.hasOwnProperty.call(KNOWN_GAMES, key) && KNOWN_GAMES[key]) {
      return KNOWN_GAMES[key]
    }
  }
  return null
}

/** `tasklist /FO CSV /NH` output -> image names. */
function parseTasklistCsv(output) {
  const names = []
  for (const line of String(output).split(/\r?\n/)) {
    const m = line.match(/^"([^"]+)"/)
    if (m) names.push(m[1])
  }
  return names
}

/** `ps -axo comm=` output -> executable paths/names. */
function parsePs(output) {
  return String(output)
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean)
}

module.exports = { KNOWN_GAMES, normalizeProcessName, findGame, parseTasklistCsv, parsePs }
