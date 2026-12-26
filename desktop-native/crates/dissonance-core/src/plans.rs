//! Hosting plans (docs/hosting-plans.md), as the server tells them: a server's plan with
//! its limits and usage (`GET /api/servers/:id/plan`), and the refusal when a limit is hit
//! (`403 {"error": "plan_limit", "limit": "members", "max": 20}`).
//!
//! Only an instance that charges for hosting has any of this: elsewhere a server's `plan`
//! is `None` and nothing here is shown. The web's twin is `frontend/src/lib/plans.ts`.

use serde::Deserialize;
use std::collections::HashMap;

/// A server's plan, what it limits and what the server uses of each counted limit.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPlan {
    /// `"legacy"`, `"free"`, `"trial"` or `"paid"`.
    pub plan: String,
    /// A paid server's seats: its member limit.
    #[serde(default)]
    pub seats: u64,
    /// When the trial ends, for a server on trial.
    #[serde(default)]
    pub trial_ends_at: Option<String>,
    /// A number for a limit, `false` for something the plan doesn't include; absent = not
    /// limited. Names as the server sends them (`textChannels`, `customCover`…).
    #[serde(default)]
    pub limits: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub usage: HashMap<String, u64>,
}

/// What a server has a count of, in the order the plan page shows them.
pub const USAGE_ORDER: [&str; 6] = ["members", "textChannels", "voiceChannels", "emojis", "stickers", "sounds"];

/// One counted limit: how much the server uses, and how much the plan allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageRow {
    pub key: &'static str,
    pub used: u64,
    /// `None`: this plan doesn't limit it.
    pub max: Option<u64>,
}

impl UsageRow {
    /// How full the row is, 0 to 1 (a server over its limit, after falling back to free, is 1).
    pub fn fraction(&self) -> f32 {
        match self.max {
            None => 0.0,
            Some(0) => 1.0,
            Some(max) => (self.used as f32 / max as f32).min(1.0),
        }
    }

    /// At (or over) its limit: nothing more fits.
    pub fn full(&self) -> bool {
        self.max.is_some_and(|max| self.used >= max)
    }
}

/// What a plan limits besides the counts: one sentence each (`plan.also.*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanNote {
    MessagesShown(u64),
    CustomCover,
    Clips,
    Gifs(u64),
}

impl PlanNote {
    /// The catalog key of its sentence, and the number it names (if any).
    pub fn text(&self) -> (&'static str, Option<u64>) {
        match self {
            PlanNote::MessagesShown(max) => ("plan.also.messagesShown", Some(*max)),
            PlanNote::CustomCover => ("plan.also.customCover", None),
            PlanNote::Clips => ("plan.also.clips", None),
            PlanNote::Gifs(max) => ("plan.also.gifs", Some(*max)),
        }
    }
}

impl ServerPlan {
    fn number(&self, key: &str) -> Option<u64> {
        self.limits.get(key).and_then(|v| v.as_u64())
    }

    fn excluded(&self, key: &str) -> bool {
        self.limits.get(key).and_then(|v| v.as_bool()) == Some(false)
    }

    pub fn usage_rows(&self) -> Vec<UsageRow> {
        USAGE_ORDER
            .iter()
            .map(|key| UsageRow { key, used: self.usage.get(*key).copied().unwrap_or(0), max: self.number(key) })
            .collect()
    }

    pub fn notes(&self) -> Vec<PlanNote> {
        let mut notes = Vec::new();
        if let Some(max) = self.number("messagesShown") {
            notes.push(PlanNote::MessagesShown(max));
        }
        if self.excluded("customCover") {
            notes.push(PlanNote::CustomCover);
        }
        if self.excluded("clips") {
            notes.push(PlanNote::Clips);
        }
        if let Some(max) = self.number("gifSearchesPerDay") {
            notes.push(PlanNote::Gifs(max));
        }
        notes
    }

    /// Whether the server may choose its cover's colors (a plan may leave it the default one).
    pub fn allows_cover(&self) -> bool {
        !self.excluded("customCover")
    }
}

/// The refusal of a hosting plan in the app's language, from the response body
/// (`{"error": "plan_limit", "limit": "members", "max": 20}`): which limit, and how many
/// the plan allows. A limit this app doesn't know gets a plain sentence.
pub fn refusal_message(body: &serde_json::Value) -> String {
    use crate::text::tr;
    let limit = body.get("limit").and_then(|v| v.as_str()).unwrap_or("");
    let max = body.get("max").and_then(|v| v.as_u64()).map(|n| n.to_string());
    let max = max.as_deref();
    match (limit, max) {
        ("members", Some(max)) => tr("planLimit.members", "This server is full: its plan allows {max} members.", &[("max", max)]),
        ("textChannels", Some(max)) => tr("planLimit.textChannels", "This server's plan allows {max} text channels.", &[("max", max)]),
        ("voiceChannels", Some(max)) => tr("planLimit.voiceChannels", "This server's plan allows {max} voice channels.", &[("max", max)]),
        ("ownedServers", Some(max)) => tr("planLimit.ownedServers", "One person can own {max} free servers.", &[("max", max)]),
        ("gifSearchesPerDay", Some(max)) => tr(
            "planLimit.gifSearchesPerDay",
            "You've used today's {max} GIF searches. GIFs you already searched, favorites and the server's GIFs still work.",
            &[("max", max)],
        ),
        ("customCover", _) => tr("planLimit.customCover", "A cover of its own isn't part of this server's plan.", &[]),
        ("clips", _) => tr("planLimit.clips", "Clips can't be sent in this server: they aren't part of its plan.", &[]),
        _ => tr("planLimit.other", "This server's plan doesn't allow that.", &[]),
    }
}

/// What a new server is created with (`POST /api/servers`). `trial`: whether it starts with
/// the trial of the paid plan; left out where the instance offers none, as the web does.
pub fn new_server_body(name: &str, description: Option<&str>, trial: Option<bool>) -> serde_json::Value {
    let mut body = serde_json::json!({ "name": name, "description": description });
    if let Some(trial) = trial {
        body["trial"] = trial.into();
    }
    body
}

/// Where a channel's history ends, as a page of messages says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryEnd {
    /// There are older messages to load.
    pub has_more: bool,
    /// It ends here because of the server's plan: older messages are hidden, not gone.
    pub older_hidden: bool,
}

impl From<bool> for HistoryEnd {
    fn from(has_more: bool) -> Self {
        HistoryEnd { has_more, older_hidden: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn free() -> ServerPlan {
        serde_json::from_value(json!({
            "plan": "free",
            "seats": 0,
            "limits": {
                "members": 20, "textChannels": 3, "voiceChannels": 3, "messagesShown": 10000,
                "emojis": 10, "stickers": 10, "sounds": 10, "gifSearchesPerDay": 20,
                "ownedServers": 3, "customCover": false, "clips": false
            },
            "usage": {"members": 7, "textChannels": 3, "voiceChannels": 0, "emojis": 12, "stickers": 1, "sounds": 0}
        }))
        .unwrap()
    }

    fn legacy() -> ServerPlan {
        serde_json::from_value(json!({
            "plan": "legacy",
            "seats": 0,
            "limits": {"emojis": 50, "stickers": 30, "sounds": 100},
            "usage": {"members": 143, "textChannels": 9, "voiceChannels": 4, "emojis": 20, "stickers": 0, "sounds": 3}
        }))
        .unwrap()
    }

    #[test]
    fn reads_what_the_server_sends() {
        let plan = free();
        assert_eq!(plan.plan, "free");
        assert_eq!(plan.seats, 0);
        // A plan the server sends with nothing else is still a plan.
        let bare: ServerPlan = serde_json::from_value(json!({"plan": "paid"})).unwrap();
        assert_eq!((bare.seats, bare.limits.len(), bare.usage.len()), (0, 0, 0));
    }

    #[test]
    fn a_trial_says_when_it_ends() {
        let trial: ServerPlan = serde_json::from_value(json!({
            "plan": "trial", "seats": 0, "trialEndsAt": "2026-11-24T22:00:00Z",
            "limits": {"members": 20}, "usage": {"members": 4}
        }))
        .unwrap();
        assert_eq!(trial.trial_ends_at.as_deref(), Some("2026-11-24T22:00:00Z"));
        assert_eq!(trial.usage_rows()[0], UsageRow { key: "members", used: 4, max: Some(20) });
        // Like a paid server for the rest.
        assert!(trial.notes().is_empty());
        assert!(trial.allows_cover());
        assert_eq!(free().trial_ends_at, None);
    }

    #[test]
    fn one_row_per_count_with_the_plans_limit() {
        let rows = free().usage_rows();
        assert_eq!(rows.iter().map(|r| r.key).collect::<Vec<_>>(), USAGE_ORDER);
        assert_eq!(rows[0], UsageRow { key: "members", used: 7, max: Some(20) });
        assert_eq!(rows[1], UsageRow { key: "textChannels", used: 3, max: Some(3) });
        assert_eq!(rows[3], UsageRow { key: "emojis", used: 12, max: Some(10) });
    }

    #[test]
    fn no_limit_where_the_plan_sets_none() {
        let rows = legacy().usage_rows();
        assert_eq!(rows[0], UsageRow { key: "members", used: 143, max: None });
        assert_eq!(rows[3], UsageRow { key: "emojis", used: 20, max: Some(50) });
        assert!(!rows[0].full());
        assert_eq!(rows[0].fraction(), 0.0);
    }

    #[test]
    fn a_row_knows_how_full_it_is() {
        let rows = free().usage_rows();
        assert!((rows[0].fraction() - 0.35).abs() < 1e-6);
        assert_eq!(rows[1].fraction(), 1.0);
        assert_eq!(rows[2].fraction(), 0.0);
        // Over its limit (it fell back to free): simply full.
        assert_eq!(rows[3].fraction(), 1.0);
        assert_eq!(rows.iter().map(UsageRow::full).collect::<Vec<_>>(), [false, true, false, true, false, false]);
        assert_eq!(UsageRow { key: "members", used: 0, max: Some(0) }.fraction(), 1.0);
    }

    #[test]
    fn lists_what_else_the_plan_limits() {
        assert_eq!(free().notes(), [PlanNote::MessagesShown(10000), PlanNote::CustomCover, PlanNote::Clips, PlanNote::Gifs(20)]);
        assert!(legacy().notes().is_empty());
        assert_eq!(PlanNote::Gifs(20).text(), ("plan.also.gifs", Some(20)));
        assert_eq!(PlanNote::Clips.text(), ("plan.also.clips", None));
    }

    #[test]
    fn the_cover_is_the_servers_unless_the_plan_says_no() {
        assert!(!free().allows_cover());
        assert!(legacy().allows_cover());
        assert!(ServerPlan::default().allows_cover());
    }

    #[test]
    fn a_refusal_names_the_limit_and_the_number() {
        assert_eq!(
            refusal_message(&json!({"error": "plan_limit", "limit": "members", "max": 20})),
            "This server is full: its plan allows 20 members."
        );
        assert_eq!(
            refusal_message(&json!({"error": "plan_limit", "limit": "textChannels", "max": 3})),
            "This server's plan allows 3 text channels."
        );
        assert_eq!(
            refusal_message(&json!({"error": "plan_limit", "limit": "ownedServers", "max": 3})),
            "One person can own 3 free servers."
        );
        assert_eq!(
            refusal_message(&json!({"error": "plan_limit", "limit": "customCover", "max": null})),
            "A cover of its own isn't part of this server's plan."
        );
        assert!(refusal_message(&json!({"error": "plan_limit", "limit": "clips", "max": null})).starts_with("Clips can't be sent"));
    }

    #[test]
    fn a_refusal_this_app_does_not_know_gets_a_plain_sentence() {
        let plain = "This server's plan doesn't allow that.";
        assert_eq!(refusal_message(&json!({"error": "plan_limit", "limit": "ponies", "max": 3})), plain);
        assert_eq!(refusal_message(&json!({"error": "plan_limit"})), plain);
        // A counted limit that came without its number.
        assert_eq!(refusal_message(&json!({"error": "plan_limit", "limit": "members"})), plain);
    }

    #[test]
    fn it_is_what_an_api_error_says() {
        // Every place that shows a server error shows this (`ApiError`'s Display).
        let error = crate::api::ApiError::Status(json!({"error": "plan_limit", "limit": "voiceChannels", "max": 3}), 403);
        assert_eq!(error.to_string(), "This server's plan allows 3 voice channels.");
        // Other errors are untouched.
        let other = crate::api::ApiError::Status(json!({"error": "emoji_limit"}), 422);
        assert_eq!(other.to_string(), "emoji_limit");
    }

    #[test]
    fn the_instance_says_how_long_a_trial_lasts() {
        let info: crate::store::ServerInfo = serde_json::from_value(json!({"version": "0.3.0", "billing": true, "trialDays": 3})).unwrap();
        assert_eq!(info.trial_days, Some(3));
        // Hosting isn't charged, or no trial is offered: the server sends null or nothing.
        let none: crate::store::ServerInfo = serde_json::from_value(json!({"version": "0.3.0", "trialDays": null})).unwrap();
        assert_eq!(none.trial_days, None);
        let old: crate::store::ServerInfo = serde_json::from_value(json!({"version": "0.2.0"})).unwrap();
        assert_eq!(old.trial_days, None);
    }

    #[test]
    fn a_new_server_says_whether_it_starts_on_trial_only_where_one_is_offered() {
        assert_eq!(new_server_body("Casa", None, Some(true)), json!({"name": "Casa", "description": null, "trial": true}));
        assert_eq!(new_server_body("Casa", None, Some(false)), json!({"name": "Casa", "description": null, "trial": false}));
        assert_eq!(new_server_body("Casa", Some("x"), None), json!({"name": "Casa", "description": "x"}));
    }

    #[test]
    fn a_page_of_messages_without_the_flag_hides_nothing() {
        assert_eq!(HistoryEnd::from(true), HistoryEnd { has_more: true, older_hidden: false });
        assert_eq!(HistoryEnd::from(false), HistoryEnd::default());
    }
}
