//! The server rail's layout: the order of my servers and folders
//! of servers, kept on the server per person (`GET/PUT /api/rail`, backend
//! `Dissonance.Rail`). The same rules as the web's `lib/rail.ts`: every change
//! makes a new list, tidied the way the server tidies it.

use crate::models::{RailFolder, RailItem};

/// Folder colors (index 0–7, none = the first). The web has the same list.
pub const FOLDER_COLORS: [u32; 8] = [0x5865F2, 0x3BA55D, 0xE67E22, 0xED4245, 0xEB459E, 0x9B59B6, 0x1ABC9C, 0x95A5A6];

/// Folder names are at most this long (the server checks it too).
pub const FOLDER_NAME_MAX: usize = 32;

/// A folder's color as `0xRRGGBB`.
pub fn folder_color(folder: &RailFolder) -> u32 {
    FOLDER_COLORS[folder.color.map_or(0, |c| (c as usize).min(FOLDER_COLORS.len() - 1))]
}

/// What is being dragged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dragged {
    Server(String),
    Folder(String),
}

/// Where it is dropped (web `DropTarget`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropTarget {
    /// Between items: at `index` of the top-level list, or of a folder's servers.
    Gap { index: usize, in_folder: Option<String> },
    /// Onto a top-level server: the two become a new folder.
    Merge { server: String },
    /// Onto a folder: the server goes in, at the end.
    Into { folder: String },
}

/// Drops servers I'm not in and repeats, then empty folders; a folder of one
/// becomes its server. Servers missing from the layout (joined since) go on
/// top, in `server_ids` order.
pub fn arrange(items: &[RailItem], server_ids: &[String]) -> Vec<RailItem> {
    let known: std::collections::HashSet<&str> = server_ids.iter().map(String::as_str).collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items {
        match item {
            RailItem::Server { server } => {
                if known.contains(server.as_str()) && seen.insert(server.clone()) {
                    out.push(RailItem::Server { server: server.clone() });
                }
            }
            RailItem::Folder(f) => {
                let kept: Vec<String> = f.servers.iter().filter(|s| known.contains(s.as_str()) && !seen.contains(*s)).cloned().collect();
                let mut uniq = Vec::new();
                for s in kept {
                    if seen.insert(s.clone()) {
                        uniq.push(s);
                    }
                }
                match uniq.len() {
                    0 => {}
                    1 => out.push(RailItem::Server { server: uniq.remove(0) }),
                    _ => out.push(RailItem::Folder(RailFolder { servers: uniq, ..f.clone() })),
                }
            }
        }
    }
    let mut missing: Vec<RailItem> = server_ids.iter().filter(|id| !seen.contains(*id)).map(|id| RailItem::Server { server: id.clone() }).collect();
    missing.extend(out);
    missing
}

/// A new folder's id (the server keeps what the client makes).
pub fn new_folder_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Empty folders go, a folder of one becomes its server.
fn tidy(items: Vec<RailItem>) -> Vec<RailItem> {
    items
        .into_iter()
        .filter_map(|item| match item {
            RailItem::Folder(f) if f.servers.is_empty() => None,
            RailItem::Folder(mut f) if f.servers.len() == 1 => Some(RailItem::Server { server: f.servers.remove(0) }),
            other => Some(other),
        })
        .collect()
}

fn is_server(item: &RailItem, id: &str) -> bool {
    matches!(item, RailItem::Server { server } if server == id)
}

fn is_folder(item: &RailItem, id: &str) -> bool {
    matches!(item, RailItem::Folder(f) if f.folder == id)
}

/// Moves `dragged` to `target`; `None` when the move makes no sense.
pub fn move_item(items: &[RailItem], dragged: &Dragged, target: &DropTarget, make_id: impl FnOnce() -> String) -> Option<Vec<RailItem>> {
    let id = match dragged {
        Dragged::Folder(folder) => {
            // A folder only moves between top-level items.
            let DropTarget::Gap { index, in_folder: None } = target else { return None };
            let from = items.iter().position(|i| is_folder(i, folder))?;
            let mut out = items.to_vec();
            let f = out.remove(from);
            let at = if *index > from { index - 1 } else { *index };
            out.insert(at.min(out.len()), f);
            return Some(out);
        }
        Dragged::Server(id) => id,
    };
    if matches!(target, DropTarget::Merge { server } if server == id) {
        return None;
    }
    let top_from = items.iter().position(|i| is_server(i, id));
    let folder_from = items.iter().find_map(|i| match i {
        RailItem::Folder(f) if f.servers.contains(id) => Some((f.folder.clone(), f.servers.iter().position(|s| s == id).unwrap_or(0))),
        _ => None,
    });
    if top_from.is_none() && folder_from.is_none() {
        return None;
    }

    // Take it out (its folder keeps its place for now, even if empty).
    let mut out: Vec<RailItem> = items
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != top_from)
        .map(|(_, item)| match item {
            RailItem::Folder(f) if f.servers.contains(id) => {
                RailItem::Folder(RailFolder { servers: f.servers.iter().filter(|s| *s != id).cloned().collect(), ..f.clone() })
            }
            other => other.clone(),
        })
        .collect();

    match target {
        DropTarget::Gap { index, in_folder: Some(folder) } => {
            let RailItem::Folder(f) = out.iter_mut().find(|i| is_folder(i, folder))? else { return None };
            let same = folder_from.as_ref().is_some_and(|(fid, _)| fid == folder);
            let at = match &folder_from {
                Some((_, pos)) if same && index > pos => index - 1,
                _ => *index,
            };
            let at = at.min(f.servers.len());
            f.servers.insert(at, id.clone());
        }
        DropTarget::Gap { index, in_folder: None } => {
            let at = match top_from {
                Some(from) if *index > from => index - 1,
                _ => *index,
            };
            out.insert(at.min(out.len()), RailItem::Server { server: id.clone() });
        }
        DropTarget::Merge { server } => {
            let at = out.iter().position(|i| is_server(i, server))?;
            out[at] = RailItem::Folder(RailFolder { folder: make_id(), name: None, color: None, servers: vec![server.clone(), id.clone()] });
        }
        DropTarget::Into { folder } => {
            let RailItem::Folder(f) = out.iter_mut().find(|i| is_folder(i, folder))? else { return None };
            f.servers.push(id.clone());
        }
    }
    Some(tidy(out))
}

/// "Move up / down" from the menu: one step among the server's neighbours
/// (in its folder, or at the top level); `None` when it can't move.
pub fn step(items: &[RailItem], server_id: &str, by: isize) -> Option<Vec<RailItem>> {
    if let Some(at) = items.iter().position(|i| is_server(i, server_id)) {
        let to = at.checked_add_signed(by).filter(|t| *t < items.len())?;
        let mut out = items.to_vec();
        out.swap(at, to);
        return Some(out);
    }
    let mut out = items.to_vec();
    for item in &mut out {
        if let RailItem::Folder(f) = item {
            if let Some(at) = f.servers.iter().position(|s| s == server_id) {
                let to = at.checked_add_signed(by).filter(|t| *t < f.servers.len())?;
                f.servers.swap(at, to);
                return Some(out);
            }
        }
    }
    None
}

/// Renames (`Some(name)`) or recolors (`Some(color)`) a folder.
pub fn update_folder(items: &[RailItem], folder_id: &str, name: Option<Option<String>>, color: Option<Option<u8>>) -> Vec<RailItem> {
    items
        .iter()
        .map(|item| match item {
            RailItem::Folder(f) if f.folder == folder_id => {
                let mut f = f.clone();
                if let Some(n) = name.clone() {
                    f.name = n;
                }
                if let Some(c) = color {
                    f.color = c;
                }
                RailItem::Folder(f)
            }
            other => other.clone(),
        })
        .collect()
}

/// "Ungroup": the folder's servers take its place.
pub fn ungroup(items: &[RailItem], folder_id: &str) -> Vec<RailItem> {
    items
        .iter()
        .flat_map(|item| match item {
            RailItem::Folder(f) if f.folder == folder_id => f.servers.iter().map(|s| RailItem::Server { server: s.clone() }).collect(),
            other => vec![other.clone()],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str) -> RailItem {
        RailItem::Server { server: id.into() }
    }
    fn f(id: &str, servers: &[&str]) -> RailItem {
        RailItem::Folder(RailFolder { folder: id.into(), name: None, color: None, servers: servers.iter().map(|x| x.to_string()).collect() })
    }
    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|x| x.to_string()).collect()
    }
    fn gap(index: usize) -> DropTarget {
        DropTarget::Gap { index, in_folder: None }
    }

    #[test]
    fn arrange_drops_left_servers_puts_new_on_top_and_undoes_folders_of_one() {
        let items = vec![s("a"), f("f", &["b", "gone"]), s("gone"), s("a")];
        assert_eq!(arrange(&items, &ids(&["n", "a", "b"])), vec![s("n"), s("a"), s("b")]);
        let kept = vec![f("f", &["b", "a"]), s("c")];
        assert_eq!(arrange(&kept, &ids(&["a", "b", "c"])), kept);
    }

    #[test]
    fn moves_match_the_web() {
        let rail = vec![s("a"), s("b"), f("f", &["c", "d"]), s("e")];
        let srv = |x: &str| Dragged::Server(x.into());
        let mv = |d: Dragged, t: DropTarget| move_item(&rail, &d, &t, || "new".into());

        assert_eq!(mv(srv("a"), gap(2)), Some(vec![s("b"), s("a"), f("f", &["c", "d"]), s("e")]));
        assert_eq!(mv(srv("e"), gap(0)), Some(vec![s("e"), s("a"), s("b"), f("f", &["c", "d"])]));
        assert_eq!(mv(srv("e"), DropTarget::Merge { server: "b".into() }), Some(vec![s("a"), f("new", &["b", "e"]), f("f", &["c", "d"])]));
        assert_eq!(mv(srv("a"), DropTarget::Into { folder: "f".into() }), Some(vec![s("b"), f("f", &["c", "d", "a"]), s("e")]));
        assert_eq!(mv(srv("c"), gap(0)), Some(vec![s("c"), s("a"), s("b"), s("d"), s("e")]));
        assert_eq!(mv(Dragged::Folder("f".into()), gap(0)), Some(vec![f("f", &["c", "d"]), s("a"), s("b"), s("e")]));
        assert_eq!(mv(Dragged::Folder("f".into()), gap(4)), Some(vec![s("a"), s("b"), s("e"), f("f", &["c", "d"])]));
        assert_eq!(mv(Dragged::Folder("f".into()), DropTarget::Into { folder: "f".into() }), None);
        assert_eq!(mv(srv("a"), DropTarget::Merge { server: "a".into() }), None);
    }

    #[test]
    fn reorders_inside_a_folder() {
        let three = vec![f("f", &["c", "d", "x"])];
        let inside = |index| DropTarget::Gap { index, in_folder: Some("f".into()) };
        assert_eq!(move_item(&three, &Dragged::Server("c".into()), &inside(3), new_folder_id), Some(vec![f("f", &["d", "x", "c"])]));
        assert_eq!(move_item(&three, &Dragged::Server("x".into()), &inside(0), new_folder_id), Some(vec![f("f", &["x", "c", "d"])]));
    }

    #[test]
    fn step_moves_among_neighbours() {
        let rail = vec![s("a"), f("f", &["c", "d"]), s("e")];
        assert_eq!(step(&rail, "a", 1), Some(vec![f("f", &["c", "d"]), s("a"), s("e")]));
        assert_eq!(step(&rail, "e", -1), Some(vec![s("a"), s("e"), f("f", &["c", "d"])]));
        assert_eq!(step(&rail, "d", -1), Some(vec![s("a"), f("f", &["d", "c"]), s("e")]));
        assert_eq!(step(&rail, "a", -1), None);
        assert_eq!(step(&rail, "e", 1), None);
        assert_eq!(step(&rail, "c", -1), None);
    }

    #[test]
    fn folders_rename_color_and_ungroup() {
        let rail = vec![s("a"), f("f", &["c", "d"]), s("e")];
        let named = update_folder(&rail, "f", Some(Some("Jogos".into())), Some(Some(3)));
        let RailItem::Folder(folder) = &named[1] else { panic!() };
        assert_eq!((folder.name.as_deref(), folder.color), (Some("Jogos"), Some(3)));
        assert_eq!(folder_color(folder), 0xED4245);
        assert_eq!(ungroup(&rail, "f"), vec![s("a"), s("c"), s("d"), s("e")]);
    }

    #[test]
    fn the_wire_format_is_the_servers() {
        let json = r#"[{"server":"a"},{"folder":"f","name":null,"color":2,"servers":["b","c"]}]"#;
        let items: Vec<RailItem> = serde_json::from_str(json).unwrap();
        assert_eq!(items, vec![s("a"), RailItem::Folder(RailFolder { folder: "f".into(), name: None, color: Some(2), servers: ids(&["b", "c"]) })]);
        assert_eq!(serde_json::to_string(&items).unwrap(), json);
    }
}
