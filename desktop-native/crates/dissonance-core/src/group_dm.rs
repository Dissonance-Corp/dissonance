//! Group DMs (web `lib/groupDm.ts`): what a conversation is
//! called, who may do what in a group, and the lines a group gets about
//! itself ("Ana added Bruno").

use crate::models::{Conversation, DmUser, Message};

/// The most people a group holds (backend `DirectMessaging.max_group_members/0`).
pub const MAX_MEMBERS: usize = 10;
/// The longest name a group can have (backend `Conversation.max_name/0`).
pub const MAX_NAME: usize = 64;

/// The people of a conversation other than me.
pub fn others<'a>(conv: &'a Conversation, my_id: &str) -> Vec<&'a DmUser> {
    conv.members.iter().filter(|m| m.id != my_id).collect()
}

/// What a conversation is called: a group's name, or without one the other
/// people's names; a one-to-one conversation is called after the other person.
pub fn title(conv: &Conversation, my_id: &str) -> String {
    if !conv.is_group() {
        return conv.recipient.display_name.clone();
    }
    match conv.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => name.to_string(),
        None => others(conv, my_id).iter().map(|m| m.display_name.as_str()).collect::<Vec<_>>().join(", "),
    }
}

/// Only the owner removes someone else (leaving is always allowed, and is another action).
pub fn can_remove(conv: &Conversation, my_id: &str, user_id: &str) -> bool {
    conv.is_group() && !my_id.is_empty() && conv.owner_id.as_deref() == Some(my_id) && user_id != my_id
}

/// How many more people fit.
pub fn room_left(conv: &Conversation) -> usize {
    MAX_MEMBERS.saturating_sub(conv.members.len())
}

/// Whether a message of this kind is a line about the group instead of
/// something someone wrote.
pub fn is_line(kind: &str) -> bool {
    matches!(kind, "member_added" | "member_removed" | "member_left" | "renamed") || crate::e2ee::glue::is_line(kind)
}

/// The text of a line about the group, e.g. "Ana added Bruno, Carla".
pub fn line_text(msg: &Message) -> String {
    use crate::text::tr;
    let actor = if msg.author_name.is_empty() { tr("chat.unknownUser", "Unknown user", &[]) } else { msg.author_name.clone() };
    let names = msg
        .meta
        .get("users")
        .and_then(|u| u.as_array())
        .map(|users| {
            users
                .iter()
                .map(|u| u.get("name").and_then(|n| n.as_str()).map(str::to_string).unwrap_or_else(|| tr("chat.unknownUser", "Unknown user", &[])))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let with = |key: &str, english: &str| tr(key, english, &[("actor", &actor), ("names", &names)]);
    match msg.kind.as_str() {
        "member_added" => with("dm.line.added", "{actor} added {names}"),
        "member_removed" => with("dm.line.removed", "{actor} removed {names}"),
        "member_left" => tr("dm.line.left", "{actor} left the group", &[("actor", &actor)]),
        "renamed" => match msg.meta.get("name").and_then(|n| n.as_str()).filter(|n| !n.is_empty()) {
            Some(name) => tr("dm.line.renamed", "{actor} renamed the group to {name}", &[("actor", &actor), ("name", name)]),
            None => tr("dm.line.unnamed", "{actor} removed the group's name", &[("actor", &actor)]),
        },
        // What happened to an encrypted conversation's group (a device came or went).
        kind if crate::e2ee::glue::is_line(kind) => crate::e2ee::glue::line_text(msg),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str, name: &str) -> DmUser {
        DmUser { id: id.into(), display_name: name.into(), ..Default::default() }
    }

    fn group(name: Option<&str>, owner: &str) -> Conversation {
        Conversation {
            id: "g".into(),
            kind: "group".into(),
            name: name.map(str::to_string),
            owner_id: Some(owner.into()),
            members: vec![person("a", "Ana"), person("b", "Bruno"), person("c", "Carla")],
            ..Default::default()
        }
    }

    fn line(kind: &str, meta: serde_json::Value) -> Message {
        Message { id: "m".into(), kind: kind.into(), author_id: "a".into(), author_name: "Ana".into(), meta, ..Default::default() }
    }

    #[test]
    fn a_conversation_is_called_by_its_name_or_its_people() {
        // One-to-one (also conversations from before groups, with no kind): the other person.
        let direct = Conversation { id: "d".into(), recipient: person("b", "Bruno"), ..Default::default() };
        assert!(!direct.is_group());
        assert_eq!(title(&direct, "a"), "Bruno");

        assert_eq!(title(&group(Some(" Jogatina "), "a"), "a"), "Jogatina");
        assert_eq!(title(&group(None, "a"), "a"), "Bruno, Carla");
        assert_eq!(title(&group(Some("   "), "a"), "c"), "Ana, Bruno");
    }

    #[test]
    fn only_the_owner_removes_someone_else() {
        let g = group(None, "a");
        assert!(can_remove(&g, "a", "b"));
        assert!(!can_remove(&g, "a", "a"), "leaving is another action");
        assert!(!can_remove(&g, "b", "c"));
        assert!(!can_remove(&g, "", "b"));
        let direct = Conversation { owner_id: Some("a".into()), ..Default::default() };
        assert!(!can_remove(&direct, "a", "b"));
    }

    #[test]
    fn a_group_holds_ten_people() {
        let mut g = group(None, "a");
        assert_eq!(room_left(&g), 7);
        g.members = (0..10).map(|i| person(&i.to_string(), "x")).collect();
        assert_eq!(room_left(&g), 0);
        assert_eq!(others(&group(None, "a"), "b").iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    }

    #[test]
    fn lines_about_the_group_say_who_did_what() {
        assert!(is_line("member_added") && is_line("renamed"));
        assert!(!is_line("default") && !is_line("user") && !is_line("welcome") && !is_line(""));

        let users = serde_json::json!({ "users": [{ "id": "b", "name": "Bruno" }, { "id": "c", "name": "Carla" }] });
        // Without a translator the English text is used.
        assert_eq!(line_text(&line("member_added", users.clone())), "Ana added Bruno, Carla");
        assert_eq!(line_text(&line("member_removed", serde_json::json!({ "users": [{ "id": "b", "name": "Bruno" }] }))), "Ana removed Bruno");
        assert_eq!(line_text(&line("member_left", serde_json::json!({}))), "Ana left the group");
        assert_eq!(line_text(&line("renamed", serde_json::json!({ "name": "Sexta" }))), "Ana renamed the group to Sexta");
        assert_eq!(line_text(&line("renamed", serde_json::json!({ "name": null }))), "Ana removed the group's name");
        // Someone whose name is gone still gets a word.
        assert_eq!(line_text(&line("member_added", serde_json::json!({ "users": [{ "id": "x", "name": null }] }))), "Ana added Unknown user");
    }

    #[test]
    fn the_server_s_shapes_are_read() {
        // A group: no recipient, its people in order, a line as the last message.
        let json = serde_json::json!({
            "id": "g", "kind": "group", "name": "Trio", "iconUrl": "/uploads/x.png", "ownerId": "a",
            "members": [{ "id": "a", "displayName": "Ana", "avatarUrl": null, "status": "online", "username": "ana" }],
            "recipient": null, "canSend": true, "insertedAt": "2026-11-12T00:00:00Z",
            "lastMessage": { "id": "m", "content": null, "authorId": "a", "kind": "member_added", "insertedAt": "2026-11-12T00:00:00Z" }
        });
        let c: Conversation = serde_json::from_value(json).unwrap();
        assert!(c.is_group());
        assert_eq!((c.name.as_deref(), c.icon_url.as_deref(), c.owner_id.as_deref()), (Some("Trio"), Some("/uploads/x.png"), Some("a")));
        assert_eq!(c.members.len(), 1);
        assert_eq!(c.recipient.id, "");
        assert_eq!(c.last_message.as_ref().map(|m| (m.content.as_str(), m.kind.as_str())), Some(("", "member_added")));

        // A one-to-one conversation from a server before groups: nothing new in it.
        let old: Conversation = serde_json::from_value(serde_json::json!({ "id": "d", "recipient": { "id": "b", "displayName": "Bruno" } })).unwrap();
        assert!(!old.is_group() && old.members.is_empty());
        assert_eq!(old.recipient.display_name, "Bruno");

        // A line about the group: no text, the kind and what it is about.
        let m: Message = serde_json::from_value(serde_json::json!({
            "id": "m", "content": null, "conversationId": "g", "authorId": "a", "authorName": "Ana",
            "kind": "renamed", "meta": { "name": "Sexta" }
        }))
        .unwrap();
        assert!(is_line(&m.kind));
        assert_eq!(line_text(&m), "Ana renamed the group to Sexta");
    }
}
