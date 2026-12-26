//! Shared, platform-independent game matching logic.
//!
//! Ported from `desktop/games.js` (Electron wrapper) — same table, same
//! normalization rules, so desktop clients report identical names.

/// Known games: normalized executable name → display name.
/// Executables that must never be reported are in [`IGNORED_PROCESSES`].
pub const KNOWN_GAMES: &[(&str, &str)] = &[
    // Shooters
    ("cs2", "Counter-Strike 2"),
    ("csgo", "Counter-Strike: GO"),
    ("valorant", "VALORANT"),
    ("valorant-win64-shipping", "VALORANT"),
    ("r5apex", "Apex Legends"),
    ("r5apex_dx12", "Apex Legends"),
    ("overwatch", "Overwatch 2"),
    ("rainbowsix", "Rainbow Six Siege"),
    ("rainbowsix_vulkan", "Rainbow Six Siege"),
    ("cod", "Call of Duty"),
    ("modernwarfare", "Call of Duty"),
    ("cod24-cod", "Call of Duty"),
    ("fortniteclient-win64-shipping", "Fortnite"),
    ("pubg", "PUBG"),
    ("tslgame", "PUBG"),
    ("destiny2", "Destiny 2"),
    ("helldivers2", "Helldivers 2"),
    ("deadlock", "Deadlock"),
    // MOBA / strategy / card
    ("dota2", "Dota 2"),
    ("league of legends", "League of Legends"),
    ("leagueclient", "League of Legends"),
    ("age2_x1", "Age of Empires II"),
    ("hearthstone", "Hearthstone"),
    // Survival / sandbox / RPG
    ("minecraft", "Minecraft"),
    ("minecraftlauncher", "Minecraft"),
    ("terraria", "Terraria"),
    ("stardew valley", "Stardew Valley"),
    ("rust", "Rust"),
    ("rustclient", "Rust"),
    ("valheim", "Valheim"),
    ("palworld-win64-shipping", "Palworld"),
    ("baldursgate3", "Baldur's Gate 3"),
    ("bg3", "Baldur's Gate 3"),
    ("bg3_dx11", "Baldur's Gate 3"),
    ("eldenring", "Elden Ring"),
    ("cyberpunk2077", "Cyberpunk 2077"),
    ("witcher3", "The Witcher 3"),
    ("gta5", "Grand Theft Auto V"),
    ("gtavlauncher", "Grand Theft Auto V"),
    ("rdr2", "Red Dead Redemption 2"),
    ("skyrimse", "Skyrim"),
    ("fallout4", "Fallout 4"),
    ("hogwartslegacy", "Hogwarts Legacy"),
    ("wow", "World of Warcraft"),
    ("wowclassic", "World of Warcraft Classic"),
    ("aion2", "AION 2"),
    ("ffxiv_dx11", "Final Fantasy XIV"),
    ("genshinimpact", "Genshin Impact"),
    ("yuanshen", "Genshin Impact"),
    ("starrail", "Honkai: Star Rail"),
    ("zenlesszonezero", "Zenless Zone Zero"),
    ("lostark", "Lost Ark"),
    ("diablo iv", "Diablo IV"),
    ("poe2", "Path of Exile 2"),
    ("pathofexile", "Path of Exile"),
    // Sports / racing / party
    ("fc25", "EA SPORTS FC 25"),
    ("fc24", "EA SPORTS FC 24"),
    ("fifa23", "FIFA 23"),
    ("rocketleague", "Rocket League"),
    ("forzahorizon5", "Forza Horizon 5"),
    ("amongus", "Among Us"),
    ("among us", "Among Us"),
    ("fallguys_client_game", "Fall Guys"),
    ("phasmophobia", "Phasmophobia"),
    ("content warning", "Content Warning"),
    ("lethal company", "Lethal Company"),
    ("repo", "R.E.P.O."),
    ("roblox", "Roblox"),
    ("robloxplayerbeta", "Roblox"),
    // Other
    ("osu!", "osu!"),
    ("geometrydash", "Geometry Dash"),
    ("celeste", "Celeste"),
    ("hades", "Hades"),
    ("hollow_knight", "Hollow Knight"),
    ("hollow knight", "Hollow Knight"),
    ("factorio", "Factorio"),
    ("satisfactory", "Satisfactory"),
    ("eurotrucksimulator2", "Euro Truck Simulator 2"),
    ("eurotrucks2", "Euro Truck Simulator 2"),
    ("tf2", "Team Fortress 2"),
    ("hl2", "Half-Life 2"),
    ("left4dead2", "Left 4 Dead 2"),
    ("warframe.x64", "Warframe"),
    ("brawlhalla", "Brawlhalla"),
];

/// Process names present in the table on other platforms but too generic to
/// ever be reported (e.g. the Java launcher).
pub const IGNORED_PROCESSES: &[&str] = &["javaw", "javaw.exe"];

/// Strip directories and extensions, lowercase and trim.
/// Rust's "the game process" (`RustClient.exe`) maps to `rustclient`, and
/// slash/backslash-separated Windows or macOS paths work too.
pub fn normalize_process_name(raw: &str) -> String {
    let base = raw.trim().rsplit(['\\', '/']).next().unwrap_or("");
    let base = base.trim().to_lowercase();
    base.trim_end_matches(".exe").trim_end_matches(".app").to_string()
}

fn lookup_table(key: &str) -> Option<&'static str> {
    KNOWN_GAMES
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, display)| *display)
}

fn is_ignored(key: &str) -> bool {
    IGNORED_PROCESSES
        .iter()
        .any(|i| normalize_process_name(i) == key)
}

/// Steam installs every app under `steamapps/common/<folder>`, games and
/// tools alike. These folders are tools, runtimes or desktop toys, not
/// games (lowercase; the Electron client keeps the same list).
const STEAM_NOT_GAMES: &[&str] = &[
    "steamworks shared",
    "steam controller configs",
    "steamvr",
    "steamlinuxruntime",
    "steamlinuxruntime_sniper",
    "steamlinuxruntime_soldier",
    "wallpaper_engine",
    "wallpaper engine",
    "aseprite",
    "soundpad",
    "lossless scaling",
    "obs studio",
    "blender",
    "krita",
    "bongo cat",
    "fpsvr",
    "ovr advanced settings",
    "spacewar",
];
const MAX_GAME_NAME: usize = 80;

/// A Steam game's name from its executable path (the folder under
/// `steamapps/common`), or `None` outside Steam's library or for a known
/// non-game. Lets every Steam game show up without listing them one by one.
pub fn steam_game_of(exe_path: &str) -> Option<String> {
    let lower = exe_path.to_lowercase().replace('\\', "/");
    let idx = lower.find("steamapps/common/")?;
    let rest = &exe_path.replace('\\', "/")[idx + "steamapps/common/".len()..];
    let folder = rest.split('/').next()?.trim();
    // The game is inside its folder; a path that ends at the folder is not.
    if folder.is_empty() || !rest.contains('/') {
        return None;
    }
    if STEAM_NOT_GAMES.contains(&folder.to_lowercase().as_str()) {
        return None;
    }
    Some(folder.chars().take(MAX_GAME_NAME).collect())
}

/// Display name of the first known game among `process_names` — full paths
/// welcome. The curated table wins; otherwise the first Steam-library
/// process names the game after its install folder.
pub fn find_game<'a, I>(process_names: I) -> Option<String>
where
    I: IntoIterator<Item = &'a str>,
{
    let mut steam: Option<String> = None;
    for raw in process_names {
        let key = normalize_process_name(raw);
        if key.is_empty() {
            continue;
        }
        if is_ignored(&key) {
            continue; // matches the JS table's null value: keep scanning
        }
        if let Some(display) = lookup_table(&key) {
            return Some(display.to_string());
        }
        if steam.is_none() {
            steam = steam_game_of(raw);
        }
    }
    steam
}

/// Public read-only accessor used by tests and UI hints.
pub fn known_games(key: &str) -> Option<&'static str> {
    if is_ignored(key) {
        return None;
    }
    lookup_table(key)
}
