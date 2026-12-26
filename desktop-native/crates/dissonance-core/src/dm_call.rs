//! Calls between two friends from their direct conversation (backend `Dissonance.DmCalls`,
//! web `lib/dmCall.ts`). A call has a LiveKit room of its own, `dm:<conversation id>`, joined
//! like a voice channel's: the voice session's "channel" is that room, with no server. The same
//! string is the conversation's chat key, so the call and its conversation are found by one id.

use serde::Deserialize;

use crate::models::Message;
use crate::text::tr;

const PREFIX: &str = "dm:";

/// A call as the server tells it (`dm_call` on `user:<id>`, `GET /api/dm-calls`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DmCall {
    pub conversation_id: String,
    /// "ringing", "active" or "ended".
    pub state: String,
    pub caller_id: String,
    pub caller_name: Option<String>,
    pub caller_avatar: Option<String>,
    pub callee_id: String,
    /// The caller started it with the camera on.
    pub video: bool,
    pub started_at: String,
    pub answered_at: Option<String>,
    /// Who is in the room.
    pub participants: Vec<String>,
    /// Once it is over: "missed", "declined" or "ended".
    pub reason: Option<String>,
}

impl DmCall {
    /// Ringing for `me` (someone else is calling).
    pub fn rings_for(&self, me: &str) -> bool {
        self.state == "ringing" && !me.is_empty() && self.callee_id == me
    }

    /// I am calling, and it rings on the other side.
    pub fn calling_from(&self, me: &str) -> bool {
        self.state == "ringing" && !me.is_empty() && self.caller_id == me
    }
}

/// The room (and voice session "channel") of a conversation's call.
pub fn room(conversation_id: &str) -> String {
    format!("{PREFIX}{conversation_id}")
}

/// The conversation of a call's room; `None` for a voice channel.
pub fn conversation_of(room: &str) -> Option<&str> {
    room.strip_prefix(PREFIX)
}

/// "40 s", "5 min", "1 h 05 min".
pub fn duration(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < 60 {
        return format!("{s} s");
    }
    let minutes = s / 60;
    if minutes < 60 {
        return format!("{minutes} min");
    }
    format!("{} h {:02} min", minutes / 60, minutes % 60)
}

/// "00:42", "12:05", "1:02:09": how long a call has been going.
pub fn clock(seconds: i64) -> String {
    let s = seconds.max(0);
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// The text of a call line (`kind: "call"`): "Ana started a call that lasted 5 min", or a missed
/// one, which reads differently for who called (`me`) and who missed it.
pub fn line_text(msg: &Message, me: &str) -> String {
    let caller = if msg.author_name.is_empty() { tr("chat.unknownUser", "Unknown user", &[]) } else { msg.author_name.clone() };
    let flag = |k: &str| msg.meta.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    if flag("missed") {
        if msg.author_id == me {
            return if flag("declined") {
                tr("dmCall.line.declinedByOther", "You called, but the call was declined", &[])
            } else {
                tr("dmCall.line.notAnswered", "You called, but nobody answered", &[])
            };
        }
        return tr("dmCall.line.missed", "Missed call from {name}", &[("name", &caller)]);
    }
    let seconds = msg.meta.get("seconds").and_then(|v| v.as_i64()).unwrap_or(0);
    tr("dmCall.line.lasted", "{name} started a call that lasted {duration}", &[("name", &caller), ("duration", &duration(seconds))])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(meta: serde_json::Value) -> Message {
        Message { id: "m".into(), kind: "call".into(), author_id: "ana".into(), author_name: "Ana".into(), meta, ..Default::default() }
    }

    #[test]
    fn a_call_has_a_room_of_its_own() {
        assert_eq!(room("c1"), "dm:c1");
        assert_eq!(conversation_of("dm:c1"), Some("c1"));
        assert_eq!(conversation_of("2310b853-c6f9-4428-85f2-a5fcaaf74f10"), None);
    }

    #[test]
    fn it_rings_only_for_the_one_called() {
        let call = DmCall { state: "ringing".into(), caller_id: "ana".into(), callee_id: "bruno".into(), ..Default::default() };
        assert!(call.rings_for("bruno") && !call.rings_for("ana") && !call.rings_for(""));
        assert!(call.calling_from("ana") && !call.calling_from("bruno"));
        let active = DmCall { state: "active".into(), ..call };
        assert!(!active.rings_for("bruno") && !active.calling_from("ana"));
    }

    #[test]
    fn how_long_a_call_lasted_and_its_clock() {
        assert_eq!(duration(42), "42 s");
        assert_eq!(duration(5 * 60 + 20), "5 min");
        assert_eq!(duration(65 * 60), "1 h 05 min");
        assert_eq!(clock(42), "00:42");
        assert_eq!(clock(12 * 60 + 5), "12:05");
        assert_eq!(clock(3600 + 2 * 60 + 9), "1:02:09");
    }

    #[test]
    fn a_call_line_reads_differently_for_each_side() {
        let lasted = line(serde_json::json!({ "missed": false, "seconds": 300, "video": true }));
        assert_eq!(line_text(&lasted, "bruno"), "Ana started a call that lasted 5 min");
        let missed = line(serde_json::json!({ "missed": true }));
        assert_eq!(line_text(&missed, "bruno"), "Missed call from Ana");
        assert_eq!(line_text(&missed, "ana"), "You called, but nobody answered");
        let declined = line(serde_json::json!({ "missed": true, "declined": true }));
        assert_eq!(line_text(&declined, "ana"), "You called, but the call was declined");
    }

    #[test]
    fn the_server_s_shape_is_read() {
        let call: DmCall = serde_json::from_value(serde_json::json!({
            "conversationId": "c1", "state": "active", "callerId": "ana", "callerName": "Ana",
            "callerAvatar": null, "calleeId": "bruno", "video": true, "startedAt": "2026-11-14T10:00:00Z",
            "answeredAt": "2026-11-14T10:00:05Z", "participants": ["ana", "bruno"], "reason": null
        }))
        .unwrap();
        assert_eq!(call.conversation_id, "c1");
        assert_eq!(call.participants.len(), 2);
        assert!(call.video);
    }
}
