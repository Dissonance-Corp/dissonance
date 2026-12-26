//! The game's pictures, for the voice list (the web's `GameArt`): the icon of
//! the game's executable (sent to the server once per game) and, for a game
//! installed through Steam, its Steam app id (the server turns it into the
//! game's Steam cover). Only the icon and the number leave the machine; the
//! paths never do.

use super::find_game;

/// The executable of `game` among the running processes: the first process
/// named after that game whose full path we could read. A game behind an
/// anti-cheat (AION 2) hides the path of the process that has the window,
/// but another process of the same executable shows it.
pub fn game_exe_path(processes: &[String], game: &str) -> Option<String> {
    processes
        .iter()
        .filter(|p| p.contains('\\') || p.contains('/'))
        .find(|p| find_game(std::iter::once(p.as_str())).as_deref() == Some(game))
        .cloned()
}

/// The library's `steamapps` folder and the game's install folder, from the
/// path of its executable (`…\steamapps\common\<folder>\…`).
pub fn steam_library_of(exe_path: &str) -> Option<(std::path::PathBuf, String)> {
    let unified = exe_path.replace('\\', "/");
    let idx = unified.to_ascii_lowercase().find("/steamapps/common/")?;
    let rest = &unified[idx + "/steamapps/common/".len()..];
    let folder = rest.split('/').next()?;
    // The game is inside its folder; a path that ends at the folder is not.
    if folder.is_empty() || !rest.contains('/') {
        return None;
    }
    let steamapps = &exe_path[..idx + "/steamapps".len()];
    Some((std::path::PathBuf::from(steamapps), folder.to_string()))
}

/// `(appid, installdir)` from the text of an `appmanifest_*.acf`.
pub fn parse_app_manifest(text: &str) -> Option<(u64, String)> {
    // Lines look like: `"appid"		"3393110"` (key and value quoted, tabs between).
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let mut parts = line.split('"').filter(|s| !s.trim().is_empty());
            let k = parts.next()?;
            if !k.eq_ignore_ascii_case(key) {
                return None;
            }
            parts.next().map(str::to_string)
        })
    };
    let appid = value("appid")?.parse::<u64>().ok().filter(|id| *id > 0)?;
    Some((appid, value("installdir")?))
}

/// The Steam app id of the game at `exe_path`, from the manifests of its
/// library (`None` outside Steam, or when no manifest names its folder).
pub fn steam_app_id_of(exe_path: &str) -> Option<u64> {
    let (steamapps, folder) = steam_library_of(exe_path)?;
    let entries = std::fs::read_dir(&steamapps).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        if let Some((appid, installdir)) = parse_app_manifest(&text) {
            if installdir.eq_ignore_ascii_case(&folder) {
                return Some(appid);
            }
        }
    }
    None
}

/// The icon of the executable at `path`, `size`×`size`, as a PNG.
#[cfg(target_os = "windows")]
pub fn exe_icon_png(path: &str, size: u32) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let side = size as i32;
    // SAFETY: every handle is checked before use and released on every path
    // out: the icon with DestroyIcon, its two bitmaps with DeleteObject, the
    // memory DC with DeleteDC. GetDIBits writes `size`×`size` 32-bit pixels
    // into a buffer of exactly that size.
    unsafe {
        let mut icon: HICON = std::ptr::null_mut();
        let mut id = 0u32;
        let got = PrivateExtractIconsW(wide.as_ptr(), 0, side, side, &mut icon, &mut id, 1, 0);
        if got == 0 || got == u32::MAX || icon.is_null() {
            return None;
        }
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            DestroyIcon(icon);
            return None;
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let read = |bitmap| {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut px = vec![0u8; (size * size * 4) as usize];
            let lines = GetDIBits(dc, bitmap, 0, size, px.as_mut_ptr().cast(), &mut bmi, DIB_RGB_COLORS);
            (lines == side).then_some(px)
        };
        let color = if info.hbmColor.is_null() || dc.is_null() { None } else { read(info.hbmColor) };
        let mask = if info.hbmMask.is_null() || dc.is_null() { None } else { read(info.hbmMask) };
        if !dc.is_null() {
            DeleteDC(dc);
        }
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        DestroyIcon(icon);
        encode_png(&bgra_to_rgba(color?, mask.as_deref()), size)
    }
}

/// Elsewhere there is no executable icon to read.
#[cfg(not(target_os = "windows"))]
pub fn exe_icon_png(_path: &str, _size: u32) -> Option<Vec<u8>> {
    None
}

/// Windows' 32-bit BGRA pixels to RGBA. Old icons have no alpha (all zero):
/// their AND mask says which pixels show (black in the mask = visible).
pub fn bgra_to_rgba(mut px: Vec<u8>, mask: Option<&[u8]>) -> Vec<u8> {
    let has_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        p.swap(0, 2);
        if !has_alpha {
            let hidden = mask.and_then(|m| m.get(i * 4)).is_some_and(|v| *v != 0);
            p[3] = if hidden { 0 } else { 255 };
        }
    }
    px
}

/// RGBA pixels of a `size`×`size` image as a PNG.
pub fn encode_png(rgba: &[u8], size: u32) -> Option<Vec<u8>> {
    if rgba.len() != (size * size * 4) as usize || rgba.chunks_exact(4).all(|p| p[3] == 0) {
        return None;
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, size, size);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AION: &str = r"C:\Program Files (x86)\Steam\steamapps\common\AION2\Aion2\Binaries\Win64\AION2.exe";

    #[test]
    fn the_game_exe_is_a_process_with_a_full_path() {
        // The window's process (anti-cheat) shows only its name; the other one its path.
        let processes = vec!["explorer.exe".to_string(), "AION2.exe".to_string(), AION.to_string()];
        assert_eq!(game_exe_path(&processes, "AION 2").as_deref(), Some(AION));
        assert_eq!(game_exe_path(&["AION2.exe".to_string()], "AION 2"), None);
        assert_eq!(game_exe_path(&processes, "Dota 2"), None);
    }

    #[test]
    fn steam_library_and_manifest() {
        let (steamapps, folder) = steam_library_of(AION).unwrap();
        assert_eq!(steamapps, std::path::PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps"));
        assert_eq!(folder, "AION2");
        assert_eq!(steam_library_of(r"C:\Games\_forever_\Wow.exe"), None);
        assert_eq!(steam_library_of(r"C:\Steam\steamapps\common\Hades II"), None);

        let manifest = "\"AppState\"\n{\n\t\"appid\"\t\t\"3393110\"\n\t\"name\"\t\t\"AION 2\"\n\t\"installdir\"\t\t\"AION2\"\n}";
        assert_eq!(parse_app_manifest(manifest), Some((3393110, "AION2".to_string())));
        assert_eq!(parse_app_manifest("\"AppState\" { \"name\" \"x\" }"), None);
    }

    #[test]
    fn steam_app_id_from_the_library_folder() {
        let lib = std::env::temp_dir().join(format!("dissonance-steam-{}", std::process::id()));
        let steamapps = lib.join("steamapps");
        std::fs::create_dir_all(&steamapps).unwrap();
        std::fs::write(steamapps.join("appmanifest_570.acf"), "\"appid\" \"570\"\n\"installdir\" \"dota 2 beta\"\n").unwrap();
        std::fs::write(steamapps.join("appmanifest_3393110.acf"), "\"appid\"\t\"3393110\"\n\"installdir\"\t\"AION2\"\n").unwrap();
        let exe = steamapps.join("common").join("aion2").join("AION2.exe");
        assert_eq!(steam_app_id_of(&exe.to_string_lossy()), Some(3393110));
        let other = steamapps.join("common").join("Valheim").join("valheim.exe");
        assert_eq!(steam_app_id_of(&other.to_string_lossy()), None);
        std::fs::remove_dir_all(&lib).ok();
    }

    #[test]
    fn pixels_become_a_png() {
        // BGRA with alpha: only the channels swap.
        assert_eq!(bgra_to_rgba(vec![1, 2, 3, 200], None), vec![3, 2, 1, 200]);
        // No alpha at all: the mask decides (0 = shows).
        assert_eq!(bgra_to_rgba(vec![1, 2, 3, 0, 4, 5, 6, 0], Some(&[0, 0, 0, 0, 255, 255, 255, 0])), vec![3, 2, 1, 255, 6, 5, 4, 0]);
        let png = encode_png(&[255, 0, 0, 255].repeat(4), 2).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        // A fully transparent icon is no icon.
        assert_eq!(encode_png(&[0u8; 16], 2), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn reads_the_icon_of_a_windows_executable() {
        let notepad = std::env::var("WINDIR").map(|w| format!(r"{w}\System32\notepad.exe")).unwrap();
        let png = exe_icon_png(&notepad, 64).expect("notepad has an icon");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }
}

