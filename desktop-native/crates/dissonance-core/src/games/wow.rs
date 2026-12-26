//! World of Warcraft: Forever: keeps the Dissonance addon installed in the
//! game and reads the character it saves (a port of the Electron app's
//! `wow-addon.js`, `wow-addon-watch.js` and `wow-character.js`).
//!
//! The addon only reads what the game shows every player (name, race, class,
//! level, zone) into `SavedVariables/Dissonance.lua`, which the game writes
//! on /reload and logout. That file is parsed here with a tiny Lua-literal
//! parser (never evaluated) and every field is checked before it leaves.
//! Only the game's own `Interface/AddOns/Dissonance` folder is ever written.

use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const ADDON: &str = "Dissonance";
const FOREVER_DIR: &str = "_forever_";
const SAVED_FILE: &str = "Dissonance.lua";
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_TEXT: usize = 60;
/// Other characters sent along with the one played last (the server keeps 20).
const MAX_OTHER_CHARACTERS: usize = 19;

/// The addon as the app ships it (the same files as the Electron app's).
const ADDON_FILES: &[(&str, &[u8])] = &[
    ("Dissonance.toc", include_bytes!("../../../../../desktop/addons/Dissonance/Dissonance.toc")),
    ("Dissonance.lua", include_bytes!("../../../../../desktop/addons/Dissonance/Dissonance.lua")),
];

/// The game's class tokens (the same in every language).
const CLASS_FILES: &[&str] = &[
    "WARRIOR", "PALADIN", "HUNTER", "ROGUE", "PRIEST", "SHAMAN", "MAGE", "WARLOCK", "DRUID", "DEATHKNIGHT", "MONK", "DEMONHUNTER", "EVOKER",
];

/// True for "World of Warcraft" and its editions.
pub fn is_wow(game: &str) -> bool {
    game.to_lowercase().starts_with("world of warcraft")
}

// ---------------------------------------------------------------------------
// The character
// ---------------------------------------------------------------------------

/// A character as it goes to the server (`character` of `update_game` and
/// `/api/me/activity`), the keys the Electron app sends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub name: String,
    pub realm: String,
    pub race: String,
    pub race_file: String,
    pub class: String,
    pub class_file: String,
    pub level: i64,
    pub faction: String,
    pub zone: String,
    pub subzone: String,
    /// When the game saved it (epoch seconds; 0 = unknown).
    pub at: i64,
}

/// A value of a SavedVariables file.
#[derive(Debug, Clone, PartialEq)]
pub enum Lua {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    /// Keys as text (`[1]` and `["1"]` meet, like the JS object did).
    Table(BTreeMap<String, Lua>),
}

impl Lua {
    fn get(&self, key: &str) -> Option<&Lua> {
        match self {
            Lua::Table(t) => t.get(key),
            _ => None,
        }
    }

    fn str(&self) -> Option<&str> {
        match self {
            Lua::Str(s) => Some(s),
            _ => None,
        }
    }

    /// `Number(x)` of the JS: numbers, and strings that read as one.
    fn num(&self) -> Option<f64> {
        match self {
            Lua::Num(n) => Some(*n),
            Lua::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
}

/// Parses the Lua literal SavedVariables files hold: `Name = { ... }`
/// assignments of tables, strings, numbers and booleans. Errors on
/// anything else.
pub fn parse_lua(text: &str) -> Result<BTreeMap<String, Lua>, String> {
    let src: Vec<char> = text.trim_start_matches('\u{feff}').chars().collect();
    let mut p = Parser { s: &src, i: 0 };
    let mut out = BTreeMap::new();
    loop {
        p.skip();
        if p.i >= src.len() {
            return Ok(out);
        }
        let name = p.assignment().ok_or_else(|| p.fail("expected an assignment"))?;
        let value = p.value()?;
        out.insert(name, value);
    }
}

struct Parser<'a> {
    s: &'a [char],
    i: usize,
}

impl Parser<'_> {
    fn fail(&self, what: &str) -> String {
        format!("lua parse: {what} at {}", self.i)
    }

    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars().enumerate().all(|(k, c)| self.s.get(self.i + k) == Some(&c))
    }

    /// Whitespace and comments (`-- line`, `--[[ long ]]`, `--[==[ ]==]`).
    fn skip(&mut self) {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.i += 1;
            }
            if !self.starts_with("--") {
                return;
            }
            self.i += 2;
            let mut j = self.i;
            if self.s.get(j) == Some(&'[') {
                j += 1;
                let mut eq = 0;
                while self.s.get(j) == Some(&'=') {
                    eq += 1;
                    j += 1;
                }
                if self.s.get(j) == Some(&'[') {
                    let close: String = format!("]{}]", "=".repeat(eq));
                    self.i = j + 1;
                    while self.i < self.s.len() && !self.starts_with(&close) {
                        self.i += 1;
                    }
                    self.i = (self.i + close.chars().count()).min(self.s.len());
                    continue;
                }
            }
            while self.peek().is_some_and(|c| c != '\n') {
                self.i += 1;
            }
        }
    }

    /// `name =` (not `==`) at the cursor: the name, the cursor past the `=`.
    fn assignment(&mut self) -> Option<String> {
        let start = self.i;
        let first = self.peek()?;
        if !(first.is_ascii_alphabetic() || first == '_') {
            return None;
        }
        let mut j = self.i;
        while self.s.get(j).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
            j += 1;
        }
        let name: String = self.s[start..j].iter().collect();
        let mut k = j;
        while self.s.get(k).is_some_and(|c| c.is_whitespace()) {
            k += 1;
        }
        if self.s.get(k) == Some(&'=') && self.s.get(k + 1) != Some(&'=') {
            self.i = k + 1;
            Some(name)
        } else {
            None
        }
    }

    fn value(&mut self) -> Result<Lua, String> {
        self.skip();
        match self.peek() {
            Some('{') => self.table(),
            Some('"') | Some('\'') => self.string().map(Lua::Str),
            Some(_) => {
                if let Some(n) = self.number() {
                    return Ok(Lua::Num(n));
                }
                for (word, v) in [("true", Lua::Bool(true)), ("false", Lua::Bool(false)), ("nil", Lua::Nil)] {
                    let end = self.i + word.len();
                    if self.starts_with(word) && !self.s.get(end).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
                        self.i = end;
                        return Ok(v);
                    }
                }
                Err(self.fail("unexpected value"))
            }
            None => Err(self.fail("unexpected end")),
        }
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.i;
        let mut j = self.i;
        let at = |j: usize| self.s.get(j).copied();
        if at(j) == Some('-') {
            j += 1;
        }
        if at(j) == Some('0') && matches!(at(j + 1), Some('x') | Some('X')) && at(j + 2).is_some_and(|c| c.is_ascii_hexdigit()) {
            let mut k = j + 2;
            while at(k).is_some_and(|c| c.is_ascii_hexdigit()) {
                k += 1;
            }
            let digits: String = self.s[j + 2..k].iter().collect();
            let v = i64::from_str_radix(&digits, 16).ok()? as f64;
            self.i = k;
            return Some(if at(start) == Some('-') { -v } else { v });
        }
        let digits_from = j;
        while at(j).is_some_and(|c| c.is_ascii_digit()) {
            j += 1;
        }
        let int_digits = j > digits_from;
        if at(j) == Some('.') {
            let k = j + 1;
            let mut m = k;
            while at(m).is_some_and(|c| c.is_ascii_digit()) {
                m += 1;
            }
            if !int_digits && m == k {
                return None; // a lone "."
            }
            j = m;
        } else if !int_digits {
            return None;
        }
        if matches!(at(j), Some('e') | Some('E')) {
            let mut k = j + 1;
            if matches!(at(k), Some('+') | Some('-')) {
                k += 1;
            }
            if at(k).is_some_and(|c| c.is_ascii_digit()) {
                while at(k).is_some_and(|c| c.is_ascii_digit()) {
                    k += 1;
                }
                j = k;
            }
        }
        let text: String = self.s[start..j].iter().collect();
        let v = text.parse().ok()?;
        self.i = j;
        Some(v)
    }

    fn string(&mut self) -> Result<String, String> {
        let quote = self.s[self.i];
        self.i += 1;
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if ch == quote {
                self.i += 1;
                return Ok(out);
            }
            self.i += 1;
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            let next = self.peek().ok_or_else(|| self.fail("unterminated string"))?;
            self.i += 1;
            match next {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'a' => out.push('\x07'),
                'b' => out.push('\x08'),
                'f' => out.push('\x0c'),
                'v' => out.push('\x0b'),
                '\\' | '"' | '\'' | '\n' => out.push(next),
                d if d.is_ascii_digit() => {
                    let mut digits = d.to_string();
                    while digits.len() < 3 && self.peek().is_some_and(|c| c.is_ascii_digit()) {
                        digits.push(self.s[self.i]);
                        self.i += 1;
                    }
                    let code: u32 = digits.parse().unwrap_or(0);
                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                _ => return Err(self.fail("bad escape")),
            }
        }
        Err(self.fail("unterminated string"))
    }

    fn table(&mut self) -> Result<Lua, String> {
        self.i += 1; // {
        let mut table = BTreeMap::new();
        let mut position = 1;
        loop {
            self.skip();
            match self.peek() {
                Some('}') => {
                    self.i += 1;
                    return Ok(Lua::Table(table));
                }
                None => return Err(self.fail("unterminated table")),
                Some('[') => {
                    self.i += 1;
                    let key = match self.value()? {
                        Lua::Str(s) => s,
                        Lua::Num(n) => num_key(n),
                        Lua::Bool(b) => b.to_string(),
                        _ => return Err(self.fail("bad key")),
                    };
                    self.skip();
                    if self.peek() != Some(']') {
                        return Err(self.fail("expected ]"));
                    }
                    self.i += 1;
                    self.skip();
                    if self.peek() != Some('=') {
                        return Err(self.fail("expected ="));
                    }
                    self.i += 1;
                    let v = self.value()?;
                    table.insert(key, v);
                }
                Some(_) => match self.assignment() {
                    Some(name) => {
                        let v = self.value()?;
                        table.insert(name, v);
                    }
                    None => {
                        let v = self.value()?;
                        table.insert(position.to_string(), v);
                        position += 1;
                    }
                },
            }
            self.skip();
            if matches!(self.peek(), Some(',') | Some(';')) {
                self.i += 1;
            }
        }
    }
}

/// A number key as JS would spell it (`1`, not `1.0`).
fn num_key(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { n.to_string() }
}

/// Text without control characters, trimmed, at most `max` characters.
fn text(value: Option<&Lua>, max: usize) -> String {
    let Some(s) = value.and_then(Lua::str) else { return String::new() };
    let clean: String = s.chars().filter(|c| !(c.is_control())).collect();
    clean.trim().chars().take(max).collect()
}

/// A character record, reduced to what the profile may show; None when
/// unusable (no name, a level out of range, an unknown class).
pub fn sanitize_character(raw: &Lua) -> Option<Character> {
    if !matches!(raw, Lua::Table(_)) {
        return None;
    }
    let name = text(raw.get("name"), 24);
    let level = raw.get("level").and_then(Lua::num).map(f64::trunc)?;
    let class_file = raw.get("classFile").and_then(Lua::str).map(str::to_uppercase).unwrap_or_default();
    if name.is_empty() || !level.is_finite() || !(1.0..=200.0).contains(&level) || !CLASS_FILES.contains(&class_file.as_str()) {
        return None;
    }
    let race_file = raw
        .get("raceFile")
        .and_then(Lua::str)
        .filter(|r| (1..=24).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or("")
        .to_string();
    let at = raw.get("at").and_then(Lua::num).map(f64::trunc).filter(|a| a.is_finite() && *a > 0.0).unwrap_or(0.0);
    Some(Character {
        name,
        realm: text(raw.get("realm"), MAX_TEXT),
        race: text(raw.get("race"), MAX_TEXT),
        race_file,
        class: text(raw.get("class"), MAX_TEXT),
        class_file,
        level: level as i64,
        faction: text(raw.get("faction"), 20),
        zone: text(raw.get("zone"), MAX_TEXT),
        subzone: text(raw.get("subzone"), MAX_TEXT),
        at: at as i64,
    })
}

/// Every valid character the file holds (the addon keeps one per name + realm).
pub fn all_characters_from_saved_variables(source: &str) -> Vec<Character> {
    let Some(db) = parse_lua(source).ok().and_then(|mut v| v.remove("DissonanceDB")) else { return Vec::new() };
    match db.get("characters") {
        Some(Lua::Table(all)) => all.values().filter_map(sanitize_character).collect(),
        _ => Vec::new(),
    }
}

/// The character the file says was played last (else the most recently
/// saved one), or None.
pub fn character_from_saved_variables(source: &str) -> Option<Character> {
    let db = parse_lua(source).ok()?.remove("DissonanceDB")?;
    let characters = db.get("characters").filter(|c| matches!(c, Lua::Table(_)))?;
    if let Some(last) = db.get("last").and_then(Lua::str).and_then(|key| characters.get(key)).and_then(sanitize_character) {
        return Some(last);
    }
    let Lua::Table(all) = characters else { return None };
    all.values().filter_map(sanitize_character).fold(None, |best: Option<Character>, c| match best {
        Some(b) if b.at >= c.at => Some(b),
        _ => Some(c),
    })
}

// ---------------------------------------------------------------------------
// Finding the game
// ---------------------------------------------------------------------------

/// The game folder (`...\_forever_`) of a running `Wow.exe`, or None when
/// the process isn't WoW: Forever (other editions load other addons).
pub fn flavor_dir_of(exe: &str) -> Option<PathBuf> {
    let (dir, file) = exe.rsplit_once(['\\', '/'])?;
    if !file.eq_ignore_ascii_case("wow.exe") || !(exe.len() > 2 && (exe.as_bytes()[1] == b':' || exe.starts_with('\\') || exe.starts_with('/'))) {
        return None;
    }
    let base = dir.rsplit(['\\', '/']).next()?;
    base.eq_ignore_ascii_case(FOREVER_DIR).then(|| PathBuf::from(dir))
}

/// Drives looked at: a fixed list (probing every letter can hang on dead
/// network drives).
const DRIVES: &[char] = &['C', 'D', 'E', 'F', 'G', 'H'];
const INSTALL_ROOTS: &[&str] = &["Program Files (x86)", "Program Files", "", "Games", "Battle.net"];

/// Where the Battle.net launcher usually puts WoW: Forever.
pub fn candidate_flavor_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for drive in DRIVES {
        for root in INSTALL_ROOTS {
            // Joined by hand: `PathBuf::push` uses `/` off Windows, and these
            // are Windows paths (the unit test runs on Linux too).
            let root = if root.is_empty() { String::new() } else { format!("{root}\\") };
            dirs.push(PathBuf::from(format!("{drive}:\\{root}World of Warcraft\\{FOREVER_DIR}")));
        }
    }
    dirs
}

/// The WoW: Forever folders on this machine (game running or not); a folder
/// counts only with `Wow.exe` inside, so a leftover one is never touched.
pub fn find_installed_flavor_dirs() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    candidate_flavor_dirs().into_iter().filter(|d| d.join("Wow.exe").is_file()).collect()
}

// ---------------------------------------------------------------------------
// Installing the addon
// ---------------------------------------------------------------------------

/// `## Version: 1.2.3` of a .toc file, or None.
pub fn parse_toc_version(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("##")?.trim_start().strip_prefix("Version:")?.trim();
        let ok = !rest.is_empty() && rest.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
        ok.then(|| rest.to_string())
    })
}

/// Compares dotted numeric versions ("0.10.0" > "0.9.0").
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (pa, pb) = (parse(a), parse(b));
    for i in 0..pa.len().max(pb.len()) {
        let ord = pa.get(i).unwrap_or(&0).cmp(pb.get(i).unwrap_or(&0));
        if ord.is_ne() {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

fn addon_folder(flavor_dir: &Path) -> PathBuf {
    flavor_dir.join("Interface").join("AddOns").join(ADDON)
}

/// Every shipped file is in `folder` with the same bytes.
fn same_files(folder: &Path) -> bool {
    ADDON_FILES.iter().all(|(name, bytes)| std::fs::read(folder.join(name)).is_ok_and(|b| b == *bytes))
}

fn bundled_version() -> Option<String> {
    ADDON_FILES.iter().find(|(n, _)| n.ends_with(".toc")).and_then(|(_, b)| parse_toc_version(&String::from_utf8_lossy(b)))
}

/// The version of the addon in this game folder when it is OLDER than the one
/// this app ships (a missing or newer copy is not outdated): the page offers
/// "Atualizar addon" for it. `(installed, bundled)`.
pub fn outdated_in(flavor_dir: &Path) -> Option<(String, String)> {
    let bundled = bundled_version()?;
    let installed = std::fs::read_to_string(addon_folder(flavor_dir).join(format!("{ADDON}.toc"))).ok().and_then(|t| parse_toc_version(&t))?;
    (compare_versions(&bundled, &installed) == std::cmp::Ordering::Greater).then_some((installed, bundled))
}

/// What happened to the addon in one game folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// Already there and as new as ours (or newer, never overwritten).
    Current,
    /// Copied in (`updated`: over an older one).
    Installed { version: String, updated: bool },
    /// No `Interface` folder yet (not a real install): look again later.
    NotReady,
}

/// Puts the addon in the game when it's missing or older than ours.
pub fn install_addon(flavor_dir: &Path) -> std::io::Result<Install> {
    let Some(bundled) = bundled_version() else { return Ok(Install::Current) };
    let target = addon_folder(flavor_dir);
    let installed = std::fs::read_to_string(target.join(format!("{ADDON}.toc"))).ok().and_then(|t| parse_toc_version(&t));
    if !flavor_dir.join("Interface").is_dir() {
        return Ok(Install::NotReady);
    }
    match installed.as_deref().map(|v| compare_versions(&bundled, v)) {
        // A newer copy is never overwritten.
        Some(std::cmp::Ordering::Less) => return Ok(Install::Current),
        // The same version only counts when its files are ours: a copy cut
        // short or a stray test fixture (it happened) would stay forever.
        Some(std::cmp::Ordering::Equal) if same_files(&target) => return Ok(Install::Current),
        _ => {}
    }
    std::fs::create_dir_all(&target)?;
    for (name, bytes) in ADDON_FILES {
        std::fs::write(target.join(name), bytes)?;
    }
    Ok(Install::Installed { version: bundled, updated: installed.is_some() })
}

// ---------------------------------------------------------------------------
// The watcher
// ---------------------------------------------------------------------------

/// Keeps the addon installed and reads the character, called from the game
/// tick. Remembers the folder in use and each SavedVariables file's last
/// parse (parsed again only when it changed on disk).
#[derive(Default)]
pub struct WowAddon {
    flavor_dir: Option<PathBuf>,
    /// Folders where the addon is current: not looked at again.
    done: HashSet<PathBuf>,
    /// Per file: the last played character and every character it holds.
    cache: HashMap<PathBuf, ((Option<SystemTime>, u64), Option<Character>, Vec<Character>)>,
}

impl WowAddon {
    /// Finds the game (on disk, else from a running `Wow.exe` among
    /// `processes`) and makes sure the addon is there.
    pub fn check(&mut self, processes: &[String]) {
        let mut dirs = find_installed_flavor_dirs();
        if dirs.is_empty() {
            dirs.extend(processes.iter().find_map(|p| flavor_dir_of(p)));
        }
        let Some(first) = dirs.first() else { return };
        self.flavor_dir = Some(first.clone());
        for dir in dirs {
            if self.done.contains(&dir) {
                continue;
            }
            match install_addon(&dir) {
                Ok(Install::NotReady) => {}
                Ok(Install::Current) => {
                    self.done.insert(dir);
                }
                Ok(Install::Installed { version, updated }) => {
                    tracing::info!("WoW addon {} {version} in {}", if updated { "updated to" } else { "installed," }, dir.display());
                    self.done.insert(dir);
                }
                Err(e) => tracing::warn!("could not install the WoW addon in {}: {e}", dir.display()),
            }
        }
    }

    /// The character saved last across the game's accounts, or None.
    pub fn character(&mut self) -> Option<Character> {
        self.characters().0
    }

    /// The character saved last across the game's accounts, and the player's
    /// other saved characters (so the profile can list them all).
    pub fn characters(&mut self) -> (Option<Character>, Vec<Character>) {
        let Some(dir) = self.flavor_dir.clone() else { return (None, Vec::new()) };
        let accounts = dir.join("WTF").join("Account");
        let Ok(entries) = std::fs::read_dir(accounts) else { return (None, Vec::new()) };
        let mut best: Option<Character> = None;
        let mut every: Vec<Character> = Vec::new();
        for entry in entries.flatten() {
            let file = entry.path().join("SavedVariables").join(SAVED_FILE);
            let Ok(meta) = std::fs::metadata(&file) else { continue };
            if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
                continue;
            }
            let key = (meta.modified().ok(), meta.len());
            let (character, all) = match self.cache.get(&file) {
                Some((k, c, all)) if *k == key => (c.clone(), all.clone()),
                _ => {
                    // Unreadable right now (the game may be writing it):
                    // not cached, tried again next time.
                    let Ok(bytes) = std::fs::read(&file) else { continue };
                    let source = String::from_utf8_lossy(&bytes);
                    let c = character_from_saved_variables(&source);
                    let all = all_characters_from_saved_variables(&source);
                    self.cache.insert(file, (key, c.clone(), all.clone()));
                    (c, all)
                }
            };
            every.extend(all);
            if let Some(c) = character {
                if best.as_ref().is_none_or(|b| c.at > b.at) {
                    best = Some(c);
                }
            }
        }
        let others = match &best {
            Some(b) => every.into_iter().filter(|c| !(c.name == b.name && c.realm == b.realm)).take(MAX_OTHER_CHARACTERS).collect(),
            None => Vec::new(),
        };
        (best, others)
    }

    /// The user turned the addon back on: look at every folder again.
    pub fn recheck(&mut self) {
        self.done.clear();
    }
}

/// The first game folder on disk whose addon is older than ours, as
/// `(installed, bundled)`. The game need not run and the addon option may be
/// off: the profile offers "Atualizar addon" either way.
pub fn outdated() -> Option<(String, String)> {
    find_installed_flavor_dirs().iter().find_map(|d| outdated_in(d))
}

/// "Atualizar addon": installs the newer addon into every game folder where
/// it is older, whatever the option says. True when something was updated.
pub fn update_outdated() -> bool {
    let mut updated = false;
    for dir in find_installed_flavor_dirs() {
        if outdated_in(&dir).is_none() {
            continue;
        }
        match install_addon(&dir) {
            Ok(Install::Installed { version, .. }) => {
                tracing::info!("WoW addon updated to {version} in {} (asked by the user)", dir.display());
                updated = true;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("could not update the WoW addon in {}: {e}", dir.display()),
        }
    }
    updated
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAVED: &str = r#"
DissonanceDB = {
	["characters"] = {
		["Merma-Forever"] = {
			["v"] = 1,
			["name"] = "Merma",
			["realm"] = "Forever",
			["race"] = "Morto-vivo",
			["raceFile"] = "Scourge",
			["class"] = "Guerreiro",
			["classFile"] = "WARRIOR",
			["level"] = 13,
			["faction"] = "Horde",
			["zone"] = "Clareiras de Tirisfal",
			["subzone"] = "",
			["at"] = 1793980308,
		},
		["Old-Forever"] = {
			["name"] = "Old",
			["classFile"] = "mage",
			["level"] = 5,
			["at"] = 1700000000,
		},
	},
	["last"] = "Merma-Forever",
}
-- a comment
"#;

    #[test]
    fn reads_the_last_character() {
        let c = character_from_saved_variables(SAVED).unwrap();
        assert_eq!((c.name.as_str(), c.level, c.class_file.as_str()), ("Merma", 13, "WARRIOR"));
        assert_eq!((c.race_file.as_str(), c.zone.as_str(), c.at), ("Scourge", "Clareiras de Tirisfal", 1793980308));
        // No (valid) "last": the most recently saved one.
        let no_last = SAVED.replace(r#"["last"] = "Merma-Forever","#, r#"["last"] = "Nobody","#);
        assert_eq!(character_from_saved_variables(&no_last).unwrap().name, "Merma");
        let only_old = SAVED.replace(r#"["level"] = 13,"#, r#"["level"] = 0,"#);
        let old = character_from_saved_variables(&only_old).unwrap();
        assert_eq!((old.name.as_str(), old.class_file.as_str()), ("Old", "MAGE"));
    }

    #[test]
    fn lists_every_character_and_the_others_apart_from_the_last() {
        let all = all_characters_from_saved_variables(SAVED);
        let mut names: Vec<_> = all.iter().map(|c| c.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["Merma", "Old"]);
        assert!(all_characters_from_saved_variables("DissonanceDB = {").is_empty());
        assert!(all_characters_from_saved_variables("Other = 1").is_empty());

        let dir = std::env::temp_dir().join(format!("dissonance-wow-others-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let saved = dir.join("WTF").join("Account").join("ACC1").join("SavedVariables");
        std::fs::create_dir_all(&saved).unwrap();
        std::fs::write(saved.join(SAVED_FILE), SAVED).unwrap();
        let mut w = WowAddon { flavor_dir: Some(dir.clone()), ..Default::default() };
        let (last, others) = w.characters();
        assert_eq!(last.map(|c| c.name), Some("Merma".into()));
        assert_eq!(others.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Old"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_lua_literals() {
        let v = parse_lua("A = { 1, 'two', [3] = -0x10, x = 1.5e2, y = true, z = nil; --[[ long\n comment ]] w = \"a\\nb\\65\" }\nB = false").unwrap();
        let a = &v["A"];
        assert_eq!(a.get("1"), Some(&Lua::Num(1.0)));
        assert_eq!(a.get("2"), Some(&Lua::Str("two".into())));
        assert_eq!(a.get("3"), Some(&Lua::Num(-16.0)));
        assert_eq!(a.get("x"), Some(&Lua::Num(150.0)));
        assert_eq!(a.get("y"), Some(&Lua::Bool(true)));
        assert_eq!(a.get("w"), Some(&Lua::Str("a\nbA".into())));
        assert_eq!(v["B"], Lua::Bool(false));
        // Code is refused, never run.
        assert!(parse_lua("A = os.execute('x')").is_err());
        assert!(parse_lua("A = { ").is_err());
        assert!(parse_lua("A = \"open").is_err());
        assert!(character_from_saved_variables("DissonanceDB = function() end").is_none());
    }

    #[test]
    fn checks_every_field() {
        let raw = |body: &str| parse_lua(&format!("X = {{ {body} }}")).unwrap().remove("X").unwrap();
        assert!(sanitize_character(&raw(r#"name = "A", classFile = "WARRIOR", level = 10"#)).is_some());
        assert!(sanitize_character(&raw(r#"name = "", classFile = "WARRIOR", level = 10"#)).is_none());
        assert!(sanitize_character(&raw(r#"name = "A", classFile = "BARD", level = 10"#)).is_none());
        assert!(sanitize_character(&raw(r#"name = "A", classFile = "WARRIOR", level = 201"#)).is_none());
        let c = sanitize_character(&raw(r#"name = "A\1B", classFile = "warrior", level = "12.7", raceFile = "Bad Race!", zone = "  Elwynn  ""#)).unwrap();
        assert_eq!((c.name.as_str(), c.level, c.race_file.as_str(), c.zone.as_str(), c.at), ("AB", 12, "", "Elwynn", 0));
        let long = sanitize_character(&raw(&format!(r#"name = "{}", classFile = "MAGE", level = 1"#, "x".repeat(40)))).unwrap();
        assert_eq!(long.name.chars().count(), 24);
    }

    #[test]
    fn finds_the_game_folder() {
        assert_eq!(flavor_dir_of(r"C:\Games\World of Warcraft\_forever_\Wow.exe"), Some(PathBuf::from(r"C:\Games\World of Warcraft\_forever_")));
        assert_eq!(flavor_dir_of(r"D:\WoW\_FOREVER_\wow.EXE"), Some(PathBuf::from(r"D:\WoW\_FOREVER_")));
        assert_eq!(flavor_dir_of(r"C:\World of Warcraft\_retail_\Wow.exe"), None);
        assert_eq!(flavor_dir_of(r"C:\World of Warcraft\_forever_\WowClassic.exe"), None);
        assert_eq!(flavor_dir_of("Wow.exe"), None);
        assert!(candidate_flavor_dirs().contains(&PathBuf::from(r"C:\Program Files (x86)\World of Warcraft\_forever_")));
        assert!(candidate_flavor_dirs().contains(&PathBuf::from(r"D:\World of Warcraft\_forever_")));
    }

    #[test]
    fn versions_and_install() {
        assert_eq!(parse_toc_version("## Title: X\n## Version: 0.2.0\n"), Some("0.2.0".into()));
        assert_eq!(parse_toc_version("## Version: beta"), None);
        assert!(compare_versions("0.10.0", "0.9.0").is_gt());
        assert!(compare_versions("1.0", "1.0.0").is_eq());
        assert!(bundled_version().is_some(), "the shipped .toc has a version");

        let dir = std::env::temp_dir().join(format!("dissonance-wow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // No Interface folder: not a real install, nothing written.
        assert_eq!(install_addon(&dir).unwrap(), Install::NotReady);
        assert!(!addon_folder(&dir).exists());
        std::fs::create_dir_all(dir.join("Interface")).unwrap();
        assert!(matches!(install_addon(&dir).unwrap(), Install::Installed { updated: false, .. }));
        assert!(addon_folder(&dir).join("Dissonance.lua").is_file());
        assert_eq!(install_addon(&dir).unwrap(), Install::Current);
        // Current: nothing to offer.
        assert_eq!(outdated_in(&dir), None);
        // Same version, other files (a stray stub): replaced.
        std::fs::write(addon_folder(&dir).join("Dissonance.lua"), "-- addon").unwrap();
        assert!(matches!(install_addon(&dir).unwrap(), Install::Installed { updated: true, .. }));
        assert_eq!(std::fs::read(addon_folder(&dir).join("Dissonance.lua")).unwrap(), ADDON_FILES[1].1);
        // A newer copy (put there by hand) is never overwritten.
        std::fs::write(addon_folder(&dir).join("Dissonance.toc"), "## Version: 99.0.0\n").unwrap();
        assert_eq!(install_addon(&dir).unwrap(), Install::Current);
        assert_eq!(outdated_in(&dir), None);
        // An older one is offered for update, then updated.
        std::fs::write(addon_folder(&dir).join("Dissonance.toc"), "## Version: 0.0.1\n").unwrap();
        assert_eq!(outdated_in(&dir), Some(("0.0.1".to_string(), bundled_version().unwrap())));
        assert!(matches!(install_addon(&dir).unwrap(), Install::Installed { updated: true, .. }));
        assert_eq!(outdated_in(&dir), None);

        // The character, read from an account's SavedVariables.
        let saved = dir.join("WTF").join("Account").join("ACC1").join("SavedVariables");
        std::fs::create_dir_all(&saved).unwrap();
        std::fs::write(saved.join(SAVED_FILE), SAVED).unwrap();
        let mut w = WowAddon { flavor_dir: Some(dir.clone()), ..Default::default() };
        assert_eq!(w.character().map(|c| c.name), Some("Merma".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
