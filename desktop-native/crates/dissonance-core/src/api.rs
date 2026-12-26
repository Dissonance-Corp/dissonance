//! Dissonance REST client (Bearer token auth — see the AuthPlug change in
//! `backend/`). All methods return typed payloads; errors carry status codes.

use crate::config::normalize_server_url;
use crate::models::*;
use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{}", crate::text::tr("core.unauthorized", "unauthorized — sign in again", &[]))]
    Unauthorized,
    #[error("{}", status_message(.0, .1))]
    Status(serde_json::Value, u16),
    #[error("bad payload: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Network(#[from] reqwest::Error),
}

/// Human text for an error response: named refusal codes, `{"error": "…"}`,
/// changeset refusals (`{"errors": {field: [messages]}}`, typical of 422),
/// and only then the generic "server error".
fn status_message(body: &serde_json::Value, code: &u16) -> String {
    match body.get("error").and_then(|v| v.as_str()) {
        // The server's hosting plan refused it: which limit, and how many it allows.
        Some("plan_limit") => crate::plans::refusal_message(body),
        // Moderation refusals come back as bare codes.
        // Known messages and codes come back in the app's language.
        Some(msg) => match crate::text::server_error(msg) {
            translated if translated != msg => translated,
            _ => match msg {
                "member_hierarchy" => "their highest role is not below yours".into(),
                "cannot_moderate_self" => "you can't remove yourself".into(),
                "invalid_welcome_channel" => "welcome messages can only go to a text channel of this server".into(),
                other => other.to_string(),
            },
        },
        None => field_errors(body)
            .unwrap_or_else(|| crate::text::tr("core.serverError", "server error ({code})", &[("code", &code.to_string())])),
    }
}

/// Flattens changeset errors into "field message · field message".
fn field_errors(body: &serde_json::Value) -> Option<String> {
    let errors = body.get("errors")?.as_object()?;
    let mut parts: Vec<String> = errors
        .iter()
        .filter_map(|(field, msgs)| {
            let msg = match msgs {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(a) => a.first()?.as_str()?.to_string(),
                _ => return None,
            };
            Some(format!("{field} {msg}"))
        })
        .collect();
    parts.sort();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[derive(Clone)]
pub struct ApiClient {
    http: reqwest::Client,
    base: String,
    token: String,
}

/// How the app names itself to the server: "dissonance-native/0.8.4 (windows)". The
/// server's sessions screen reads the version and the system from it.
pub fn user_agent() -> String {
    format!("dissonance-native/{} ({})", env!("CARGO_PKG_VERSION"), std::env::consts::OS)
}

/// A plain client that says who it is (sign-in requests, before there is a session).
pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder().user_agent(user_agent()).build().unwrap_or_default()
}

impl ApiClient {
    pub fn new(base_url: &str, token: impl Into<String>) -> anyhow::Result<Self> {
        let base = normalize_server_url(base_url)?;
        let http = reqwest::Client::builder().user_agent(user_agent()).build()?;
        Ok(Self { http, base, token: token.into() })
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> Url {
        Url::parse(&format!("{}{}", self.base.trim_end_matches('/'), path)).expect("valid api path")
    }

    fn req(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, self.url(path))
            .bearer_auth(&self.token)
    }

    async fn send_json<T: serde::de::DeserializeOwned>(rb: reqwest::RequestBuilder) -> Result<T, ApiError> {
        let resp = rb.send().await?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            return Err(ApiError::Status(body, status.as_u16()));
        }
        resp.json().await.map_err(ApiError::from)
    }

    // -- account -----------------------------------------------------------

    pub async fn me(&self) -> Result<Me, ApiError> {
        let wrapped: Wrapped<Me> = Self::send_json(self.req(reqwest::Method::GET, "/api/me")).await?;
        Ok(wrapped.data)
    }

    pub async fn update_me(&self, patch: &UpdateMe) -> Result<Me, ApiError> {
        let wrapped: Wrapped<Me> =
            Self::send_json(self.req(reqwest::Method::PATCH, "/api/me").json(patch)).await?;
        Ok(wrapped.data)
    }

    // -- two-factor ---------------------------------------------

    pub async fn two_factor(&self) -> Result<serde_json::Value, ApiError> {
        Self::send_json(self.req(reqwest::Method::GET, "/api/me/2fa")).await
    }

    /// POST to a two-factor settings route. Its 401 is "wrong password" (the
    /// setup asks for it), not a lost session: kept as a refusal.
    pub async fn two_factor_post(&self, path: &str, body: serde_json::Value) -> Result<serde_json::Value, ApiError> {
        let resp = self.req(reqwest::Method::POST, path).json(&body).send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            if status.as_u16() == 401 && body.get("error").and_then(|e| e.as_str()) != Some("wrong password") {
                return Err(ApiError::Unauthorized);
            }
            return Err(ApiError::Status(body, status.as_u16()));
        }
        resp.json().await.map_err(ApiError::from)
    }

    // -- threads --------------------------------------------------

    pub async fn thread(&self, id: &str) -> Result<crate::models::ThreadSummary, ApiError> {
        let w: Wrapped<crate::models::ThreadSummary> = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/threads/{id}"))).await?;
        Ok(w.data)
    }

    pub async fn channel_threads(&self, channel_id: &str) -> Result<Vec<crate::models::ThreadSummary>, ApiError> {
        let w: Wrapped<Vec<crate::models::ThreadSummary>> = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/channels/{channel_id}/threads"))).await?;
        Ok(w.data)
    }

    pub async fn start_thread(&self, channel_id: &str, message_id: &str, name: &str) -> Result<crate::models::ThreadSummary, ApiError> {
        let path = format!("/api/channels/{channel_id}/messages/{message_id}/thread");
        let w: Wrapped<crate::models::ThreadSummary> =
            Self::send_json(self.req(reqwest::Method::POST, &path).json(&serde_json::json!({ "name": name }))).await?;
        Ok(w.data)
    }

    pub async fn update_thread(&self, id: &str, body: serde_json::Value) -> Result<crate::models::ThreadSummary, ApiError> {
        let w: Wrapped<crate::models::ThreadSummary> = Self::send_json(self.req(reqwest::Method::PATCH, &format!("/api/threads/{id}")).json(&body)).await?;
        Ok(w.data)
    }

    pub async fn delete_thread(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/threads/{id}"))).await
    }

    pub async fn follow_thread(&self, id: &str, follow: bool) -> Result<crate::models::ThreadSummary, ApiError> {
        let method = if follow { reqwest::Method::PUT } else { reqwest::Method::DELETE };
        let w: Wrapped<crate::models::ThreadSummary> = Self::send_json(self.req(method, &format!("/api/threads/{id}/follow"))).await?;
        Ok(w.data)
    }

    // -- blocking -------------------------------------------------

    pub async fn blocks(&self) -> Result<Vec<crate::models::BlockedUser>, ApiError> {
        let wrapped: Wrapped<Vec<crate::models::BlockedUser>> = Self::send_json(self.req(reqwest::Method::GET, "/api/me/blocks")).await?;
        Ok(wrapped.data)
    }

    pub async fn set_blocked(&self, user_id: &str, blocked: bool) -> Result<(), ApiError> {
        let method = if blocked { reqwest::Method::POST } else { reqwest::Method::DELETE };
        let _: serde_json::Value = Self::send_json(self.req(method, &format!("/api/users/{user_id}/block"))).await?;
        Ok(())
    }

    // -- sessions -------------------------------------------------

    pub async fn sessions(&self) -> Result<Vec<crate::models::UserSession>, ApiError> {
        let wrapped: Wrapped<Vec<crate::models::UserSession>> = Self::send_json(self.req(reqwest::Method::GET, "/api/me/sessions")).await?;
        Ok(wrapped.data)
    }

    pub async fn sign_out_session(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/me/sessions/{id}"))).await
    }

    /// Signs out every other session; how many ended.
    pub async fn sign_out_other_sessions(&self) -> Result<u64, ApiError> {
        let v: serde_json::Value = Self::send_json(self.req(reqwest::Method::DELETE, "/api/me/sessions")).await?;
        Ok(v.get("count").and_then(|c| c.as_u64()).unwrap_or(0))
    }

    pub async fn logout(&self) -> Result<(), ApiError> {
        let resp = self.req(reqwest::Method::DELETE, "/auth/logout").send().await?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            return Err(ApiError::Status(body, status.as_u16()));
        }
        Ok(())
    }

    /// GET an arbitrary messages path (`/api/channels/...` or `/api/dm/...`)
    /// with `before` cursor and limit already encoded in it.
    pub async fn get_messages(&self, full_path: &str) -> Result<WrappedMessages, ApiError> {
        Self::send_json(self.req(reqwest::Method::GET, full_path)).await
    }

    // -- servers ------------------------------------------------------------

    pub async fn servers(&self) -> Result<Vec<ServerSummary>, ApiError> {
        let wrapped: Wrapped<Vec<ServerSummary>> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/servers")).await?;
        Ok(wrapped.data)
    }

    /// A server's hosting plan, its limits and usage; `None` on an instance that does not
    /// charge for hosting (docs/hosting-plans.md).
    pub async fn server_plan(&self, server_id: &str) -> Result<Option<crate::plans::ServerPlan>, ApiError> {
        let wrapped: Wrapped<Option<crate::plans::ServerPlan>> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/plan"))).await?;
        Ok(wrapped.data)
    }

    /// What is on sale for a server and who pays for its seats; `None` on an instance that
    /// does not charge for hosting (docs/hosting-plans.md).
    pub async fn server_billing(&self, server_id: &str) -> Result<Option<crate::billing::Billing>, ApiError> {
        let wrapped: Wrapped<Option<crate::billing::Billing>> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/billing"))).await?;
        Ok(wrapped.data)
    }

    /// Starts a purchase of seats: answers with the provider's page to pay on.
    pub async fn start_checkout(&self, server_id: &str, cycle: &str, seats: u64) -> Result<crate::billing::Checkout, ApiError> {
        let wrapped: Wrapped<crate::billing::Checkout> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/billing/checkout"))
                .json(&serde_json::json!({ "cycle": cycle, "seats": seats })),
        )
        .await?;
        Ok(wrapped.data)
    }

    /// Asks the server to confirm a subscription with the payment provider.
    pub async fn sync_subscription(&self, server_id: &str, subscription_id: &str) -> Result<crate::billing::Subscription, ApiError> {
        let path = format!("/api/servers/{server_id}/billing/subscriptions/{subscription_id}/sync");
        let wrapped: Wrapped<crate::billing::Subscription> = Self::send_json(self.req(reqwest::Method::POST, &path)).await?;
        Ok(wrapped.data)
    }

    /// Whoever pays stops the renewal. The seats stay until the end of the period already paid.
    pub async fn cancel_subscription(&self, server_id: &str, subscription_id: &str) -> Result<crate::billing::Subscription, ApiError> {
        let path = format!("/api/servers/{server_id}/billing/subscriptions/{subscription_id}");
        let wrapped: Wrapped<crate::billing::Subscription> = Self::send_json(self.req(reqwest::Method::DELETE, &path)).await?;
        Ok(wrapped.data)
    }

    /// My server rail: order and folders.
    pub async fn rail(&self) -> Result<Vec<crate::models::RailItem>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            items: Vec<crate::models::RailItem>,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, "/api/rail")).await?;
        Ok(r.items)
    }

    /// Replaces my server rail; answers with it as the server keeps it.
    pub async fn put_rail(&self, items: &[crate::models::RailItem]) -> Result<Vec<crate::models::RailItem>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            items: Vec<crate::models::RailItem>,
        }
        let r: Reply =
            Self::send_json(self.req(reqwest::Method::PUT, "/api/rail").json(&serde_json::json!({ "items": items }))).await?;
        Ok(r.items)
    }

    // -- my app sounds (`Dissonance.AppSounds`, `crate::cues`) ------------------------

    /// My app sounds: settings, my own files and the limits.
    pub async fn app_sounds(&self) -> Result<crate::cues::SoundsView, ApiError> {
        Self::send_json(self.req(reqwest::Method::GET, "/api/me/sounds")).await
    }

    /// Replaces my sound settings; answers with them as the account keeps them.
    pub async fn put_sound_settings(&self, settings: &crate::cues::SoundSettings) -> Result<crate::cues::SoundsView, ApiError> {
        Self::send_json(self.req(reqwest::Method::PUT, "/api/me/sounds/settings").json(&serde_json::json!({ "settings": settings }))).await
    }

    /// Adds a sound of mine (MP3, OGG or WAV); answers with the sound and the new view.
    pub async fn upload_app_sound(&self, name: &str, bytes: Vec<u8>) -> Result<(crate::cues::OwnSound, crate::cues::SoundsView), ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            sound: crate::cues::OwnSound,
            #[serde(flatten)]
            view: crate::cues::SoundsView,
        }
        let form = reqwest::multipart::Form::new()
            .text("name", name.to_string())
            .part("file", reqwest::multipart::Part::bytes(bytes).file_name("sound"));
        let r: Reply = Self::send_json(self.req(reqwest::Method::POST, "/api/me/sounds").multipart(form)).await?;
        Ok((r.sound, r.view))
    }

    pub async fn rename_app_sound(&self, id: &str, name: &str) -> Result<crate::cues::SoundsView, ApiError> {
        Self::send_json(self.req(reqwest::Method::PATCH, &format!("/api/me/sounds/{id}")).json(&serde_json::json!({ "name": name }))).await
    }

    /// Deletes a sound of mine (the account clears it from every event).
    pub async fn delete_app_sound(&self, id: &str) -> Result<crate::cues::SoundsView, ApiError> {
        Self::send_json(self.req(reqwest::Method::DELETE, &format!("/api/me/sounds/{id}"))).await
    }

    /// The bytes of a file this server keeps (`/uploads/...`).
    pub async fn file_bytes(&self, url: &str) -> Result<Vec<u8>, ApiError> {
        let resp = self.req(reqwest::Method::GET, url).send().await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(ApiError::Status(serde_json::Value::Null, status.as_u16()));
        }
        Ok(resp.bytes().await?.to_vec())
    }

    pub async fn server(&self, id: &str) -> Result<ServerDetail, ApiError> {
        let wrapped: Wrapped<ServerDetail> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{id}"))).await?;
        Ok(wrapped.data)
    }

    /// `trial`: start with the trial of the paid plan (`None` where the instance offers none).
    pub async fn create_server(&self, name: &str, description: Option<&str>, trial: Option<bool>) -> Result<ServerSummary, ApiError> {
        let wrapped: Wrapped<ServerSummary> = Self::send_json(
            self.req(reqwest::Method::POST, "/api/servers").json(&crate::plans::new_server_body(name, description, trial)),
        )
        .await?;
        Ok(wrapped.data)
    }

    pub async fn join_server(&self, code: &str) -> Result<ServerSummary, ApiError> {
        let wrapped: Wrapped<ServerSummary> = Self::send_json(
            self.req(reqwest::Method::POST, "/api/servers/join")
                .json(&serde_json::json!({ "code": code })),
        )
        .await?;
        Ok(wrapped.data)
    }

    /// Public invite preview (no auth needed).
    pub async fn invite_preview(&self, code: &str) -> Result<serde_json::Value, ApiError> {
        Self::send_json(self.req(reqwest::Method::GET, &format!("/api/invites/{code}"))).await
    }

    // -- DMs ----------------------------------------------------------------

    pub async fn dm_list(&self) -> Result<Vec<Conversation>, ApiError> {
        // Groups come only when asked (apps from before groups read a list without them).
        let wrapped: Wrapped<Vec<Conversation>> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/dm?groups=true")).await?;
        Ok(wrapped.data)
    }

    /// Creates a group DM of me and `user_ids` (two or more friends), with an optional name.
    pub async fn dm_create_group(&self, user_ids: &[String], name: Option<&str>) -> Result<Conversation, ApiError> {
        let mut body = serde_json::json!({ "userIds": user_ids });
        if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
            body["name"] = name.into();
        }
        let wrapped: Wrapped<Conversation> = Self::send_json(self.req(reqwest::Method::POST, "/api/dm").json(&body)).await?;
        Ok(wrapped.data)
    }

    /// Renames a group or changes its icon: only the keys in `changes` (`name`,
    /// `iconUrl`; null clears).
    pub async fn dm_update_group(&self, conversation_id: &str, changes: serde_json::Value) -> Result<Conversation, ApiError> {
        let wrapped: Wrapped<Conversation> =
            Self::send_json(self.req(reqwest::Method::PATCH, &format!("/api/dm/{conversation_id}")).json(&changes)).await?;
        Ok(wrapped.data)
    }

    /// Adds friends of mine to a group.
    pub async fn dm_add_members(&self, conversation_id: &str, user_ids: &[String]) -> Result<Conversation, ApiError> {
        let wrapped: Wrapped<Conversation> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/dm/{conversation_id}/members"))
                .json(&serde_json::json!({ "userIds": user_ids })),
        )
        .await?;
        Ok(wrapped.data)
    }

    /// Takes someone out of a group: the owner removes another person, anyone leaves (their own id).
    pub async fn dm_remove_member(&self, conversation_id: &str, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/dm/{conversation_id}/members/{user_id}"))).await
    }

    pub async fn dm_open(&self, user_id: &str) -> Result<Conversation, ApiError> {
        let wrapped: Wrapped<Conversation> = Self::send_json(
            self.req(reqwest::Method::POST, "/api/dm")
                .json(&serde_json::json!({ "userId": user_id })),
        )
        .await?;
        Ok(wrapped.data)
    }

    pub async fn dm_messages(&self, conversation_id: &str, before: Option<&str>) -> Result<WrappedMessages, ApiError> {
        let mut path = format!("/api/dm/{conversation_id}/messages?limit=100");
        if let Some(before) = before {
            path.push_str(&format!("&before={before}"));
        }
        Self::send_json(self.req(reqwest::Method::GET, &path)).await
    }

    pub async fn dm_send(&self, conversation_id: &str, body: &ChannelMessageIn) -> Result<Message, ApiError> {
        let wrapped: Wrapped<Message> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/dm/{conversation_id}/messages")).json(body),
        )
        .await?;
        Ok(wrapped.data)
    }

    // -- messages ------------------------------------------------------------

    pub async fn channel_messages(&self, channel_id: &str, before: Option<&str>) -> Result<WrappedMessages, ApiError> {
        let mut path = format!("/api/channels/{channel_id}/messages?limit=100");
        if let Some(before) = before {
            path.push_str(&format!("&before={before}"));
        }
        Self::send_json(self.req(reqwest::Method::GET, &path)).await
    }

    pub async fn channel_send(&self, channel_id: &str, body: &ChannelMessageIn) -> Result<Message, ApiError> {
        // This endpoint replies `{"message": …}`, unlike the usual `{"data": …}`.
        #[derive(serde::Deserialize)]
        struct Reply {
            message: Message,
        }
        let reply: Reply = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/channels/{channel_id}/messages")).json(body),
        )
        .await?;
        Ok(reply.message)
    }

    // -- presence / activity --------------------------------------------------

    /// Server-side presence snapshot.
    pub async fn presence(&self) -> Result<serde_json::Value, ApiError> {
        let wrapped: Wrapped<serde_json::Value> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/presence")).await?;
        Ok(wrapped.data)
    }

    pub async fn server_activity(&self) -> Result<ServerActivity, ApiError> {
        let wrapped: Wrapped<ServerActivity> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/me/server-activity")).await?;
        Ok(wrapped.data)
    }

    /// Game activity heartbeat (only honored server-side when enabled).
    /// The game being played (and, for WoW, the character the addon saved
    /// last plus the player's other saved characters).
    pub async fn report_activity(
        &self,
        game: &str,
        character: Option<&crate::games::wow::Character>,
        others: &[crate::games::wow::Character],
    ) -> Result<serde_json::Value, ApiError> {
        let body = match character {
            Some(c) => serde_json::json!({ "game": game, "character": c, "characters": others }),
            None => serde_json::json!({ "game": game }),
        };
        Self::send_json(self.req(reqwest::Method::POST, "/api/me/activity").json(&body)).await
    }

    // -- voice ----------------------------------------------------------------

    pub async fn voice_token(&self, channel_id: &str) -> Result<VoiceToken, ApiError> {
        let wrapped: Wrapped<VoiceToken> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/channels/{channel_id}/voice/token")),
        )
        .await?;
        Ok(wrapped.data)
    }

    // -- calls with friends (crate::dm_call) ----------------------------------

    /// Into a call with the friend of a direct conversation: `action` "start" (call them; answers
    /// them if they are calling), "accept" or "join" (back into one going on). The call, and the
    /// token of its room (the same as a voice channel's).
    pub async fn dm_call(&self, conversation_id: &str, action: &str, video: bool) -> Result<(crate::dm_call::DmCall, VoiceToken), ApiError> {
        #[derive(serde::Deserialize)]
        struct Joined {
            call: crate::dm_call::DmCall,
            voice: VoiceToken,
        }
        let path = if action == "start" { format!("/api/dm/{conversation_id}/call") } else { format!("/api/dm/{conversation_id}/call/{action}") };
        let wrapped: Wrapped<Joined> =
            // This app encrypts calls in encrypted conversations (docs/e2ee.md §16); the server
            // gives an older app no token for one.
            Self::send_json(self.req(reqwest::Method::POST, &path).json(&serde_json::json!({ "video": video, "e2ee": "mls1" }))).await?;
        Ok((wrapped.data.call, wrapped.data.voice))
    }

    /// Says no to a call ringing for me.
    pub async fn dm_call_decline(&self, conversation_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/dm/{conversation_id}/call/decline"))).await
    }

    /// Leaves a call (or gives up calling).
    pub async fn dm_call_leave(&self, conversation_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/dm/{conversation_id}/call/leave"))).await
    }

    /// My themes (private and published), saved with the account (`crate::themes`).
    pub async fn themes_mine(&self) -> Result<Vec<crate::themes::CustomTheme>, ApiError> {
        #[derive(serde::Deserialize)]
        struct List {
            themes: Vec<crate::themes::CustomTheme>,
        }
        let l: List = Self::send_json(self.req(reqwest::Method::GET, "/api/themes/mine")).await?;
        Ok(l.themes)
    }

    /// A page of the community gallery: (themes, more after it).
    pub async fn themes_gallery(&self, sort: crate::themes::GallerySort, query: &str, base: Option<&str>, page: u32) -> Result<(Vec<crate::themes::CustomTheme>, bool), ApiError> {
        #[derive(serde::Deserialize)]
        struct Page {
            themes: Vec<crate::themes::CustomTheme>,
            #[serde(default)]
            more: bool,
        }
        let mut params: Vec<(&str, String)> = vec![("sort", sort.as_str().into()), ("page", page.to_string())];
        if !query.trim().is_empty() {
            params.push(("q", query.trim().to_string()));
        }
        if let Some(b) = base {
            params.push(("base", b.to_string()));
        }
        let p: Page = Self::send_json(self.req(reqwest::Method::GET, "/api/themes").query(&params)).await?;
        Ok((p.themes, p.more))
    }

    /// Saves a new theme (`id: None`) or changes mine; `body` may also carry `published`.
    pub async fn theme_save(&self, id: Option<&str>, body: &serde_json::Value) -> Result<crate::themes::CustomTheme, ApiError> {
        #[derive(serde::Deserialize)]
        struct One {
            theme: crate::themes::CustomTheme,
        }
        let rb = match id {
            Some(id) => self.req(reqwest::Method::PATCH, &format!("/api/themes/{id}")),
            None => self.req(reqwest::Method::POST, "/api/themes"),
        };
        let o: One = Self::send_json(rb.json(body)).await?;
        Ok(o.theme)
    }

    pub async fn theme_delete(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/themes/{id}"))).await
    }

    /// I use this published theme (counts once per person).
    pub async fn theme_use(&self, id: &str) -> Result<crate::themes::CustomTheme, ApiError> {
        #[derive(serde::Deserialize)]
        struct One {
            theme: crate::themes::CustomTheme,
        }
        let o: One = Self::send_json(self.req(reqwest::Method::POST, &format!("/api/themes/{id}/use"))).await?;
        Ok(o.theme)
    }

    /// My calendar: the events from date polls still in it (`crate::calendar`).
    pub async fn calendar(&self) -> Result<Vec<crate::calendar::CalendarEvent>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Events {
            events: Vec<crate::calendar::CalendarEvent>,
        }
        let e: Events = Self::send_json(self.req(reqwest::Method::GET, "/api/calendar")).await?;
        Ok(e.events)
    }

    /// "Não vou mais" (`attend == false`), or back in it (`true`). The poll's author is told.
    pub async fn calendar_going(&self, event_id: &str, attend: bool) -> Result<crate::calendar::CalendarEvent, ApiError> {
        #[derive(serde::Deserialize)]
        struct One {
            event: crate::calendar::CalendarEvent,
        }
        let action = if attend { "attend" } else { "decline" };
        let e: One = Self::send_json(self.req(reqwest::Method::POST, &format!("/api/calendar/{event_id}/{action}"))).await?;
        Ok(e.event)
    }

    /// The author calls the event off for everyone.
    pub async fn calendar_cancel(&self, event_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/calendar/{event_id}"))).await
    }

    /// A new event of mine (`startsAt` RFC 3339), with the people invited: each gets an invite.
    /// `server`: all of that server is invited too.
    pub async fn calendar_create(&self, title: &str, starts_at: &str, description: Option<&str>, invitees: &[String], server: Option<&str>) -> Result<crate::calendar::CalendarEvent, ApiError> {
        #[derive(serde::Deserialize)]
        struct One {
            event: crate::calendar::CalendarEvent,
        }
        let mut body = serde_json::json!({ "title": title, "startsAt": starts_at, "description": description, "invitees": invitees });
        if let Some(server) = server {
            body["server"] = serde_json::Value::String(server.to_string());
        }
        let e: One = Self::send_json(self.req(reqwest::Method::POST, "/api/calendar").json(&body)).await?;
        Ok(e.event)
    }

    /// I accept an invite (the author is told). Refusing is `calendar_going(id, false)`.
    pub async fn calendar_accept(&self, event_id: &str) -> Result<crate::calendar::CalendarEvent, ApiError> {
        #[derive(serde::Deserialize)]
        struct One {
            event: crate::calendar::CalendarEvent,
        }
        let e: One = Self::send_json(self.req(reqwest::Method::POST, &format!("/api/calendar/{event_id}/accept"))).await?;
        Ok(e.event)
    }

    /// Who I can invite whose name has `query` in it: friends, then people of my servers.
    pub async fn calendar_people(&self, query: &str) -> Result<Vec<crate::calendar::Person>, ApiError> {
        #[derive(serde::Deserialize)]
        struct People {
            people: Vec<crate::calendar::Person>,
        }
        let p: People = Self::send_json(self.req(reqwest::Method::GET, "/api/calendar/people").query(&[("q", query.trim())])).await?;
        Ok(p.people)
    }

    /// The servers I can invite whole (I own or manage them).
    pub async fn calendar_servers(&self) -> Result<Vec<crate::calendar::InvitedServer>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Servers {
            servers: Vec<crate::calendar::InvitedServer>,
        }
        let s: Servers = Self::send_json(self.req(reqwest::Method::GET, "/api/calendar/servers")).await?;
        Ok(s.servers)
    }

    /// The calls with friends I am part of (ringing or going on).
    pub async fn dm_calls(&self) -> Result<Vec<crate::dm_call::DmCall>, ApiError> {
        let wrapped: Wrapped<Vec<crate::dm_call::DmCall>> = Self::send_json(self.req(reqwest::Method::GET, "/api/dm-calls")).await?;
        Ok(wrapped.data)
    }

    /// The Cast application id when the server offers Cast to a TV, else `None`
    /// (`GET /api/screen-cast/config`; docs/cast.md).
    pub async fn screen_cast_config(&self) -> Result<Option<String>, ApiError> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Config {
            #[serde(default)]
            enabled: bool,
            application_id: Option<String>,
        }
        let wrapped: Wrapped<Config> = Self::send_json(self.req(reqwest::Method::GET, "/api/screen-cast/config")).await?;
        Ok(wrapped.data.application_id.filter(|id| wrapped.data.enabled && !id.is_empty()))
    }

    /// A launch token (single use, short lived) for a TV to play `sharer`'s
    /// live in voice channel `channel_id`.
    pub async fn screen_cast_launch(&self, channel_id: &str, sharer: &str) -> Result<String, ApiError> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Launch {
            launch_token: String,
        }
        let wrapped: Wrapped<Launch> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/channels/{channel_id}/screen-cast/launch")).json(&serde_json::json!({ "sharer": sharer })),
        )
        .await?;
        Ok(wrapped.data.launch_token)
    }

    /// Admin: mint an account invite; returns its code.
    pub async fn create_account_invite(&self, max_uses: u32, expires_in_hours: u32, note: Option<&str>) -> Result<String, ApiError> {
        let resp = self
            .req(reqwest::Method::POST, "/api/admin/account-invites")
            .json(&serde_json::json!({ "max_uses": max_uses, "expires_in_hours": expires_in_hours, "note": note }))
            .send()
            .await?;
        let status = resp.status();
        let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
        if !status.is_success() {
            return Err(ApiError::Status(body, status.as_u16()));
        }
        body["data"]["code"]
            .as_str()
            .map(str::to_string)
            .ok_or(ApiError::Status(body.clone(), status.as_u16()))
    }

    /// Every custom emoji the user can use (all their servers).
    /// The server's GIF search provider ("klipy" / "giphy"), `None` = off.
    pub async fn gif_status(&self) -> Result<Option<String>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Data {
            provider: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Data,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, "/api/gifs/status")).await?;
        Ok(r.data.provider)
    }

    /// Trending (empty `query`) or a search, one page; `next` continues.
    pub async fn gif_browse(&self, query: &str, next: Option<&str>) -> Result<(Vec<crate::models::Gif>, Option<String>), ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::Gif>,
            #[serde(default)]
            next: Option<String>,
        }
        let q = query.trim();
        let path = if q.is_empty() { "/api/gifs/trending" } else { "/api/gifs/search" };
        let mut req = self.req(reqwest::Method::GET, path);
        if !q.is_empty() {
            req = req.query(&[("q", q)]);
        }
        if let Some(next) = next {
            req = req.query(&[("next", next)]);
        }
        let r: Reply = Self::send_json(req).await?;
        Ok((r.data, r.next))
    }

    pub async fn gif_favorites(&self) -> Result<Vec<crate::models::Gif>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::Gif>,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, "/api/me/gifs/favorites")).await?;
        Ok(r.data)
    }

    pub async fn add_gif_favorite(&self, gif: &crate::models::Gif) -> Result<(), ApiError> {
        let body = serde_json::json!({
            "url": gif.url, "preview": gif.preview, "width": gif.width, "height": gif.height,
            "title": gif.title.chars().take(200).collect::<String>(),
        });
        let _: serde_json::Value = Self::send_json(self.req(reqwest::Method::POST, "/api/me/gifs/favorites").json(&body)).await?;
        Ok(())
    }

    /// Fresh signed links for private attachments (`POST /api/attachments/links`): only the
    /// ones of messages this person can read come back, keyed by the link that was sent.
    pub async fn attachment_links(&self, urls: &[String]) -> Result<std::collections::HashMap<String, String>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Resp {
            #[serde(default)]
            links: std::collections::HashMap<String, String>,
        }
        let body = serde_json::json!({ "urls": urls });
        let resp: Resp = Self::send_json(self.req(reqwest::Method::POST, "/api/attachments/links").json(&body)).await?;
        Ok(resp.links)
    }

    pub async fn remove_gif_favorite(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/me/gifs/favorites/{id}"))).await
    }

    /// GIFs already posted in `server_id`, filtered by what was said with them.
    pub async fn server_gifs(&self, server_id: &str, query: &str) -> Result<Vec<crate::models::Gif>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::Gif>,
        }
        let mut req = self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/gifs"));
        if !query.trim().is_empty() {
            req = req.query(&[("q", query.trim())]);
        }
        let r: Reply = Self::send_json(req).await?;
        Ok(r.data)
    }

    pub async fn usable_emojis(&self) -> Result<Vec<crate::models::CustomEmoji>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::CustomEmoji>,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, "/api/me/emojis")).await?;
        Ok(r.data)
    }

    /// A server's custom emoji and its limit.
    pub async fn server_emojis(&self, server_id: &str) -> Result<(Vec<crate::models::CustomEmoji>, usize), ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::CustomEmoji>,
            #[serde(default)]
            limit: usize,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/emojis"))).await?;
        Ok((r.data, r.limit))
    }

    /// Adds an emoji whose image was already uploaded (`url` = `/uploads/...`).
    pub async fn create_emoji(&self, server_id: &str, name: &str, url: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "name": name, "url": url });
        let _: serde_json::Value =
            Self::send_json(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/emojis")).json(&body)).await?;
        Ok(())
    }

    pub async fn rename_emoji(&self, server_id: &str, emoji_id: &str, name: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "name": name });
        let _: serde_json::Value =
            Self::send_json(self.req(reqwest::Method::PATCH, &format!("/api/servers/{server_id}/emojis/{emoji_id}")).json(&body)).await?;
        Ok(())
    }

    pub async fn delete_emoji(&self, server_id: &str, emoji_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/emojis/{emoji_id}"))).await
    }

    /// Every sticker the user can send (all their servers).
    pub async fn usable_stickers(&self) -> Result<Vec<crate::models::Sticker>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::Sticker>,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, "/api/me/stickers")).await?;
        Ok(r.data)
    }

    /// One server's stickers and its limit.
    pub async fn server_stickers(&self, server_id: &str) -> Result<(Vec<crate::models::Sticker>, usize), ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::Sticker>,
            #[serde(default)]
            limit: usize,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/stickers"))).await?;
        Ok((r.data, r.limit))
    }

    pub async fn create_sticker(&self, server_id: &str, name: &str, url: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "name": name, "url": url });
        let _: serde_json::Value =
            Self::send_json(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/stickers")).json(&body)).await?;
        Ok(())
    }

    /// Name, emoji or description (`None` keeps; `Some("")` clears the optional ones).
    pub async fn update_sticker(
        &self,
        server_id: &str,
        sticker_id: &str,
        name: Option<&str>,
        emoji: Option<&str>,
        description: Option<&str>,
    ) -> Result<(), ApiError> {
        let mut body = serde_json::Map::new();
        if let Some(v) = name {
            body.insert("name".into(), v.into());
        }
        for (key, v) in [("emoji", emoji), ("description", description)] {
            if let Some(v) = v {
                let v = v.trim();
                body.insert(key.into(), if v.is_empty() { serde_json::Value::Null } else { v.into() });
            }
        }
        let _: serde_json::Value = Self::send_json(
            self.req(reqwest::Method::PATCH, &format!("/api/servers/{server_id}/stickers/{sticker_id}")).json(&serde_json::Value::Object(body)),
        )
        .await?;
        Ok(())
    }

    pub async fn delete_sticker(&self, server_id: &str, sticker_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/stickers/{sticker_id}"))).await
    }

    /// The server's soundboard (with play counts) and its size limit.
    pub async fn sounds(&self, server_id: &str) -> Result<(Vec<crate::models::Sound>, usize), ApiError> {
        #[derive(serde::Deserialize)]
        struct Reply {
            data: Vec<crate::models::Sound>,
            #[serde(default)]
            limit: Option<usize>,
        }
        let r: Reply = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/sounds"))).await?;
        Ok((r.data, r.limit.unwrap_or(48)))
    }

    /// Adds a sound whose file was already uploaded (`url` = `/uploads/…`).
    pub async fn create_sound(&self, server_id: &str, name: &str, emoji: Option<&str>, url: &str, volume: f32) -> Result<crate::models::Sound, ApiError> {
        let body = serde_json::json!({ "name": name, "emoji": emoji, "url": url, "volume": volume });
        let wrapped: Wrapped<crate::models::Sound> =
            Self::send_json(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/sounds")).json(&body)).await?;
        Ok(wrapped.data)
    }

    /// Changes a sound's name, emoji or volume (the file never changes).
    pub async fn update_sound(
        &self,
        server_id: &str,
        sound_id: &str,
        name: Option<&str>,
        emoji: Option<Option<&str>>,
        volume: Option<f32>,
    ) -> Result<(), ApiError> {
        let mut body = serde_json::Map::new();
        if let Some(name) = name {
            body.insert("name".into(), name.into());
        }
        if let Some(emoji) = emoji {
            body.insert("emoji".into(), serde_json::json!(emoji));
        }
        if let Some(volume) = volume {
            body.insert("volume".into(), serde_json::json!(volume));
        }
        let _: Wrapped<crate::models::Sound> = Self::send_json(
            self.req(reqwest::Method::PATCH, &format!("/api/servers/{server_id}/sounds/{sound_id}")).json(&serde_json::Value::Object(body)),
        )
        .await?;
        Ok(())
    }

    pub async fn delete_sound(&self, server_id: &str, sound_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/sounds/{sound_id}"))).await
    }

    /// Checks the "speak" permission and counts the play; only then is the
    /// sound broadcast to the call.
    pub async fn play_sound(&self, server_id: &str, sound_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/sounds/{sound_id}/play"))).await
    }

    /// Admin: every account invite, newest first.
    pub async fn account_invites(&self) -> Result<Vec<crate::models::AccountInvite>, ApiError> {
        let wrapped: Wrapped<Vec<crate::models::AccountInvite>> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/admin/account-invites")).await?;
        Ok(wrapped.data)
    }

    /// Admin: revoke an account invite by id.
    pub async fn delete_account_invite(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/admin/account-invites/{id}"))).await
    }

    /// Fire-and-forget server-side voice-state bookkeeping on leave.
    pub async fn voice_leave(&self, channel_id: &str) -> Result<(), ApiError> {
        let resp = self
            .req(reqwest::Method::POST, &format!("/api/channels/{channel_id}/voice/leave"))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            return Err(ApiError::Status(body, status.as_u16()));
        }
        Ok(())
    }

    // -- uploads ----------------------------------------------------------------

    /// Multipart file upload (`POST /api/upload`, field `file`, 25 MB limit).
    pub async fn upload_file(
        &self,
        file_name: String,
        content_type: Option<&str>,
        bytes: Vec<u8>,
    ) -> Result<UploadResult, ApiError> {
        // Validate the mime on a throwaway part first (reqwest consumes the
        // part it validates), then attach it to the real one exactly once.
        let mime_ok = content_type
            .map(|m| reqwest::multipart::Part::bytes(Vec::new()).mime_str(m).is_ok())
            .unwrap_or(false);
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name);
        let part = match (mime_ok, content_type) {
            (true, Some(mime)) => part.mime_str(mime).expect("mime validated above"),
            _ => part,
        };
        let form = reqwest::multipart::Form::new().part("file", part);
        // The backend returns `{"attachment": {...}}` directly (not wrapped in
        // `data`), so parse it by hand.
        let resp = self.req(reqwest::Method::POST, "/api/upload").multipart(form).send().await?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            return Err(ApiError::Status(body, status.as_u16()));
        }
        let json: serde_json::Value = resp.json().await?;
        let attachment = json.get("attachment").cloned().unwrap_or(json);
        serde_json::from_value(attachment).map_err(ApiError::from)
    }
}

// -- end-to-end encryption (docs/e2ee.md §14) --------------------------------------

impl ApiClient {
    /// One request with a JSON body (or none) and a JSON answer (`Null` when the answer
    /// has no body). The requests of end-to-end encryption are made of these by the
    /// crate every client shares (`dissonance_e2ee::rest`).
    pub async fn json(&self, method: reqwest::Method, path: &str, body: Option<&serde_json::Value>) -> Result<serde_json::Value, ApiError> {
        let mut request = self.req(method, path);
        if let Some(body) = body {
            request = request.json(body);
        }
        let resp = request.send().await?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            return Err(ApiError::Status(body, status.as_u16()));
        }
        let bytes = resp.bytes().await?;
        if bytes.is_empty() {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(ApiError::from)
    }
}

// -- friends, profiles, invites, search ------------------------------------------

impl ApiClient {
    /// A page of my inbox (`crate::inbox`), newest first: after the item `before`, only `kinds`.
    pub async fn inbox(&self, before: Option<&str>, kinds: Option<&[&str]>) -> Result<crate::inbox::InboxPage, ApiError> {
        let mut params = vec![("limit", crate::inbox::PAGE_SIZE.to_string())];
        if let Some(before) = before {
            params.push(("before", before.to_string()));
        }
        if let Some(kinds) = kinds {
            params.push(("kinds", kinds.join(",")));
        }
        Self::send_json(self.req(reqwest::Method::GET, "/api/inbox").query(&params)).await
    }

    /// Marks those items read (`None`: all of them).
    pub async fn inbox_read(&self, ids: Option<&[String]>) -> Result<(), ApiError> {
        let body = match ids {
            Some(ids) => serde_json::json!({ "ids": ids }),
            None => serde_json::json!({ "all": true }),
        };
        Self::send_empty(self.req(reqwest::Method::POST, "/api/inbox/read").json(&body)).await
    }

    pub async fn inbox_remove(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/inbox/{id}"))).await
    }

    /// Requests that answer 204 / an ignorable body.
    async fn send_empty(rb: reqwest::RequestBuilder) -> Result<(), ApiError> {
        let resp = rb.send().await?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            return Err(ApiError::Status(body, status.as_u16()));
        }
        Ok(())
    }

    pub async fn friends(&self) -> Result<Vec<Friend>, ApiError> {
        let wrapped: Wrapped<Vec<Friend>> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/friends")).await?;
        Ok(wrapped.data)
    }

    pub async fn friend_requests(&self) -> Result<FriendRequests, ApiError> {
        let wrapped: Wrapped<FriendRequests> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/friends/requests")).await?;
        Ok(wrapped.data)
    }

    /// `target` is a username, user id or federated `name@instance` (not an e-mail).
    pub async fn send_friend_request(&self, target: &str) -> Result<(), ApiError> {
        Self::send_empty(
            self.req(reqwest::Method::POST, "/api/friends/requests")
                .json(&serde_json::json!({ "target": target })),
        )
        .await
    }

    pub async fn accept_friend_request(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/friends/requests/{id}/accept"))).await
    }

    /// Declines an incoming request or cancels one we sent.
    pub async fn decline_friend_request(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/friends/requests/{id}"))).await
    }

    pub async fn remove_friend(&self, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/friends/{user_id}"))).await
    }

    /// 429 carries `{"error":"cooldown","retryAfter":<s>}`; 403 `nudges_disabled`.
    pub async fn nudge(&self, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/friends/{user_id}/nudge"))).await
    }

    pub async fn profile(&self, user_id: &str) -> Result<Profile, ApiError> {
        let wrapped: Wrapped<Profile> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/users/{user_id}/profile"))).await?;
        Ok(wrapped.data)
    }

    /// `user_id`'s WoW character from Blizzard's Armory (`character_key`
    /// picks one from the profile list; none: the most recent), item texts in
    /// `locale`. The server reads the Armory, so this can take a few seconds.
    pub async fn wow_armory(&self, user_id: &str, character_key: Option<&str>, locale: &str) -> Result<crate::models::ArmoryCharacter, ApiError> {
        let mut query = vec![("locale", locale)];
        if let Some(key) = character_key {
            query.push(("character", key));
        }
        let rb = self.req(reqwest::Method::GET, &format!("/api/users/{user_id}/wow-armory")).query(&query);
        let wrapped: Wrapped<crate::models::ArmoryCharacter> = Self::send_json(rb).await?;
        if wrapped.data.name.is_empty() {
            // Not an Armory character (web `parseArmoryCharacter`): as a bad gateway.
            return Err(ApiError::Status(serde_json::Value::Null, 502));
        }
        Ok(wrapped.data)
    }

    pub async fn server_invites(&self, server_id: &str) -> Result<Vec<Invite>, ApiError> {
        let wrapped: Wrapped<Vec<Invite>> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/invites"))).await?;
        Ok(wrapped.data)
    }

    /// An invite that never expires and has no use limit (like the web).
    pub async fn create_invite(&self, server_id: &str) -> Result<Invite, ApiError> {
        let wrapped: Wrapped<Invite> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/invites"))
                .json(&serde_json::json!({})),
        )
        .await?;
        Ok(wrapped.data)
    }

    pub async fn delete_invite(&self, server_id: &str, code: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/invites/{code}"))).await
    }

    pub async fn search(&self, server_id: &str, query: &SearchQuery, before: Option<&str>) -> Result<SearchPage, ApiError> {
        let path = format!("/api/servers/{server_id}/search?{}", query.to_query_string(before, 20));
        Self::send_json(self.req(reqwest::Method::GET, &path)).await
    }

    pub async fn leave_server(&self, server_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/members/me"))).await
    }

    /// Owner only; the backend insists on `confirm=true`.
    pub async fn delete_server(&self, server_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}?confirm=true"))).await
    }

    /// Passes the server to another member (the owner, or a platform admin).
    pub async fn transfer_server(&self, server_id: &str, user_id: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "user_id": user_id });
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/transfer")).json(&body)).await
    }
}

// -- server settings -------------------------------------------------------------

impl ApiClient {
    /// `patch`: any of `name`, `description`, `icon_url` (null removes the icon).
    pub async fn update_server(&self, server_id: &str, patch: &serde_json::Value) -> Result<ServerSummary, ApiError> {
        let wrapped: Wrapped<ServerSummary> =
            Self::send_json(self.req(reqwest::Method::PATCH, &format!("/api/servers/{server_id}")).json(patch)).await?;
        Ok(wrapped.data)
    }

    pub async fn create_channel(&self, server_id: &str, body: &serde_json::Value) -> Result<Channel, ApiError> {
        let wrapped: Wrapped<Channel> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/channels")).json(body),
        )
        .await?;
        Ok(wrapped.data)
    }

    pub async fn update_channel(&self, server_id: &str, channel_id: &str, body: &serde_json::Value) -> Result<Channel, ApiError> {
        let wrapped: Wrapped<Channel> = Self::send_json(
            self.req(reqwest::Method::PATCH, &format!("/api/servers/{server_id}/channels/{channel_id}")).json(body),
        )
        .await?;
        Ok(wrapped.data)
    }

    /// My live's still picture (web `liveThumbnails`): a JPEG, sent as a
    /// data URL every 30 s while I'm live.
    pub async fn put_live_thumbnail(&self, channel_id: &str, jpeg: &[u8]) -> Result<(), ApiError> {
        use base64::Engine;
        let image = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg));
        Self::send_empty(
            self.req(reqwest::Method::PUT, &format!("/api/channels/{channel_id}/live/thumbnail")).json(&serde_json::json!({ "image": image })),
        )
        .await
    }

    /// The live ended: the server forgets its picture.
    pub async fn delete_live_thumbnail(&self, channel_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/channels/{channel_id}/live/thumbnail"))).await
    }

    /// Sends the icon of the game being played (a PNG), once per game; the
    /// server keeps it for this user and that game (web `useGameActivity`).
    pub async fn put_game_icon(&self, game: &str, png: &[u8]) -> Result<(), ApiError> {
        use base64::Engine;
        let image = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
        Self::send_empty(
            self.req(reqwest::Method::PUT, "/api/me/game-icon").json(&serde_json::json!({ "game": game, "image": image })),
        )
        .await
    }

    /// The icon `user_id`'s app sent for `game`; `None` when there is none (404).
    pub async fn game_icon(&self, user_id: &str, game: &str) -> Result<Option<Vec<u8>>, ApiError> {
        let rb = self.req(reqwest::Method::GET, &format!("/api/users/{user_id}/game-icon")).query(&[("game", game)]);
        Self::send_bytes(rb).await
    }

    /// The Steam cover of `app_id` (the server redirects to Steam's image;
    /// the token is not sent to Steam). `None` when Steam has none (404).
    pub async fn steam_header(&self, app_id: u64) -> Result<Option<Vec<u8>>, ApiError> {
        Self::send_bytes(self.req(reqwest::Method::GET, &format!("/api/steam/apps/{app_id}/header"))).await
    }

    /// The body of a picture request; `None` on 404.
    async fn send_bytes(rb: reqwest::RequestBuilder) -> Result<Option<Vec<u8>>, ApiError> {
        let resp = rb.send().await?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            return Err(ApiError::Status(serde_json::Value::Null, status.as_u16()));
        }
        Ok(Some(resp.bytes().await?.to_vec()))
    }

    /// Someone's live picture; `None` while there's none yet (404).
    pub async fn live_thumbnail(&self, channel_id: &str, user_id: &str) -> Result<Option<Vec<u8>>, ApiError> {
        let resp = self.req(reqwest::Method::GET, &format!("/api/channels/{channel_id}/live/{user_id}/thumbnail")).send().await?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            return Err(ApiError::Status(serde_json::Value::Null, status.as_u16()));
        }
        Ok(Some(resp.bytes().await?.to_vec()))
    }

    pub async fn delete_channel(&self, server_id: &str, channel_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/channels/{channel_id}"))).await
    }

    pub async fn create_category(&self, server_id: &str, name: &str) -> Result<Category, ApiError> {
        let wrapped: Wrapped<Category> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/categories"))
                .json(&serde_json::json!({ "name": name })),
        )
        .await?;
        Ok(wrapped.data)
    }

    /// Roles with member counts.
    pub async fn roles(&self, server_id: &str) -> Result<Vec<Role>, ApiError> {
        let wrapped: Wrapped<Vec<Role>> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/roles"))).await?;
        Ok(wrapped.data)
    }

    /// `body`: optional `name`, `color`, `hoist`, `permissions`.
    pub async fn create_role(&self, server_id: &str, body: &serde_json::Value) -> Result<Role, ApiError> {
        let wrapped: Wrapped<Role> = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/roles")).json(body),
        )
        .await?;
        Ok(wrapped.data)
    }

    pub async fn update_role(&self, server_id: &str, role_id: &str, body: &serde_json::Value) -> Result<Role, ApiError> {
        let wrapped: Wrapped<Role> = Self::send_json(
            self.req(reqwest::Method::PATCH, &format!("/api/servers/{server_id}/roles/{role_id}")).json(body),
        )
        .await?;
        Ok(wrapped.data)
    }

    pub async fn delete_role(&self, server_id: &str, role_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/roles/{role_id}"))).await
    }

    /// Top to bottom.
    pub async fn reorder_roles(&self, server_id: &str, role_ids: &[String]) -> Result<(), ApiError> {
        Self::send_empty(
            self.req(reqwest::Method::PUT, &format!("/api/servers/{server_id}/roles/order"))
                .json(&serde_json::json!({ "roleIds": role_ids })),
        )
        .await
    }

    pub async fn set_member_role(&self, server_id: &str, user_id: &str, role_id: &str, add: bool) -> Result<(), ApiError> {
        let method = if add { reqwest::Method::PUT } else { reqwest::Method::DELETE };
        Self::send_empty(self.req(method, &format!("/api/servers/{server_id}/members/{user_id}/roles/{role_id}"))).await
    }

    /// Moderator view: activity counts, permissions, how they joined.
    pub async fn member_overview(&self, server_id: &str, user_id: &str) -> Result<MemberOverview, ApiError> {
        let wrapped: Wrapped<MemberOverview> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/members/{user_id}/overview"))).await?;
        Ok(wrapped.data)
    }

    /// A member's messages in the server, newest first; `before` pages, `query` searches.
    pub async fn member_messages(&self, server_id: &str, user_id: &str, before: Option<&str>, query: &str) -> Result<Vec<MemberMessage>, ApiError> {
        let mut req = self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/members/{user_id}/messages"));
        if let Some(b) = before {
            req = req.query(&[("before", b)]);
        }
        if !query.trim().is_empty() {
            req = req.query(&[("q", query.trim())]);
        }
        let wrapped: Wrapped<Vec<MemberMessage>> = Self::send_json(req).await?;
        Ok(wrapped.data)
    }

    /// Remove a member from the server (they can come back with an invite).
    /// Moderator: mute `user_id` in this server's calls for everyone (or undo).
    pub async fn set_voice_mute(&self, server_id: &str, user_id: &str, muted: bool) -> Result<(), ApiError> {
        let body = serde_json::json!({ "muted": muted });
        Self::send_empty(self.req(reqwest::Method::PUT, &format!("/api/servers/{server_id}/members/{user_id}/voice-mute")).json(&body)).await
    }

    /// Moderator: throw `user_id` out of the voice channel they are in.
    pub async fn voice_disconnect(&self, server_id: &str, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/members/{user_id}/voice-disconnect"))).await
    }

    /// Moderator: move `user_id` from the server's call they are in to the
    /// voice channel `channel_id` (needs `MOVE_MEMBERS`).
    pub async fn voice_move(&self, server_id: &str, user_id: &str, channel_id: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "channel_id": channel_id });
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/members/{user_id}/voice-move")).json(&body)).await
    }

    /// The server's bans, newest first (needs "manage members").
    pub async fn server_bans(&self, server_id: &str) -> Result<Vec<crate::models::ServerBan>, ApiError> {
        let wrapped: Wrapped<Vec<crate::models::ServerBan>> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/bans"))).await?;
        Ok(wrapped.data)
    }

    /// Assisted moderation's settings and the count of flags waiting (owner, "manage
    /// server", or a moderator).
    pub async fn automod(&self, server_id: &str) -> Result<crate::models::AutoModSettings, ApiError> {
        let wrapped: Wrapped<crate::models::AutoModSettings> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/automod"))).await?;
        Ok(wrapped.data)
    }

    /// Turns assisted moderation on or off, or sets its banned words ("manage server").
    pub async fn update_automod(&self, server_id: &str, enabled: Option<bool>, words: Option<&[String]>) -> Result<crate::models::AutoModSettings, ApiError> {
        let mut body = serde_json::Map::new();
        if let Some(on) = enabled {
            body.insert("enabled".into(), serde_json::json!(on));
        }
        if let Some(words) = words {
            body.insert("words".into(), serde_json::json!(words));
        }
        let wrapped: Wrapped<crate::models::AutoModSettings> = Self::send_json(
            self.req(reqwest::Method::PATCH, &format!("/api/servers/{server_id}/automod")).json(&serde_json::Value::Object(body)),
        )
        .await?;
        Ok(wrapped.data)
    }

    /// The flags waiting for review (newest first), or the last reviewed ones (`closed`).
    pub async fn mod_flags(&self, server_id: &str, closed: bool) -> Result<Vec<crate::models::ModFlag>, ApiError> {
        let status = if closed { "closed" } else { "open" };
        let wrapped: Wrapped<Vec<crate::models::ModFlag>> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/servers/{server_id}/automod/flags?status={status}"))).await?;
        Ok(wrapped.data)
    }

    /// A moderator's decision on a flag: dismiss, delete (deletes the message), or records
    /// timeout / kick / ban (done through their own routes).
    pub async fn resolve_flag(&self, server_id: &str, flag_id: &str, action: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "action": action });
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/automod/flags/{flag_id}/resolve")).json(&body)).await
    }

    /// Lifts a ban: they can join again through an invite.
    pub async fn unban(&self, server_id: &str, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/bans/{user_id}"))).await
    }

    /// Times a member out for `seconds` (60, 300, 600, 3600, 86400, 604800),
    /// or lifts it with 0.
    pub async fn timeout_member(&self, server_id: &str, user_id: &str, seconds: u64) -> Result<(), ApiError> {
        Self::send_empty(
            self.req(reqwest::Method::PUT, &format!("/api/servers/{server_id}/members/{user_id}/timeout"))
                .json(&serde_json::json!({ "seconds": seconds })),
        )
        .await
    }

    pub async fn kick_member(&self, server_id: &str, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/members/{user_id}"))).await
    }

    /// Remove a member and keep them out for good.
    /// Bans with an optional reason (shown in the server's list of bans).
    pub async fn ban_member(&self, server_id: &str, user_id: &str, reason: Option<&str>) -> Result<(), ApiError> {
        let body = match reason.map(str::trim).filter(|r| !r.is_empty()) {
            Some(r) => serde_json::json!({ "reason": r }),
            None => serde_json::json!({}),
        };
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/servers/{server_id}/members/{user_id}/ban")).json(&body)).await
    }
}

// -- polls, focus, reminders -----------------------------------------------------

#[derive(serde::Deserialize)]
struct PollsEnvelope {
    #[serde(default)]
    polls: Vec<Poll>,
}

#[derive(serde::Deserialize)]
struct PollEnvelope {
    poll: Poll,
}

#[derive(serde::Deserialize)]
struct MutedEnvelope {
    #[serde(default)]
    muted: Vec<MutedEntry>,
    #[serde(default)]
    levels: Vec<LevelEntry>,
    #[serde(default)]
    servers: Vec<ServerNotifications>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MutedEntry {
    channel_id: String,
    #[serde(default)]
    muted_until: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LevelEntry {
    channel_id: String,
    level: String,
}

/// What I want to hear from a whole server (web `ServerNotifications`).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerNotifications {
    pub server_id: String,
    pub muted: bool,
    /// When the silence ends by itself (RFC 3339); none: until turned back on.
    pub muted_until: Option<String>,
    /// "all", "mentions" or "none": its channels without a level of their own.
    pub level: String,
    /// @everyone and @here are plain messages.
    pub suppress_everyone: bool,
    /// No notice of calendar events that invite the whole server.
    pub mute_events: bool,
    /// Pushes on the phone while the app is closed.
    pub mobile_push: bool,
}

impl Default for ServerNotifications {
    fn default() -> Self {
        Self {
            server_id: String::new(),
            muted: false,
            muted_until: None,
            level: "all".into(),
            suppress_everyone: false,
            mute_events: false,
            mobile_push: true,
        }
    }
}

/// Silenced channels (with when the silence ends, if it does), the channels
/// with a level of their own, and the servers whose settings were changed.
#[derive(Debug, Clone, Default)]
pub struct FocusState {
    pub muted: Vec<(String, Option<String>)>,
    pub levels: Vec<(String, String)>,
    pub servers: Vec<ServerNotifications>,
}

#[derive(serde::Deserialize)]
struct SummaryEnvelope {
    summary: FocusSummary,
}

#[derive(serde::Deserialize)]
struct RemindersEnvelope {
    #[serde(default)]
    reminders: Vec<Reminder>,
}

#[derive(serde::Deserialize)]
struct ReminderEnvelope {
    reminder: Reminder,
}

impl ApiClient {
    /// Newest first, up to 100.
    pub async fn polls(&self, channel_id: &str) -> Result<Vec<Poll>, ApiError> {
        let e: PollsEnvelope = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/channels/{channel_id}/polls"))).await?;
        Ok(e.polls)
    }

    pub async fn poll(&self, poll_id: &str) -> Result<Poll, ApiError> {
        let e: PollEnvelope = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/polls/{poll_id}"))).await?;
        Ok(e.poll)
    }

    /// `body`: scope, channel_id, title, options, allow_suggestions,
    /// multiple_choice, allow_comments, expires_at.
    pub async fn create_poll(&self, body: &serde_json::Value) -> Result<Poll, ApiError> {
        let e: PollEnvelope = Self::send_json(self.req(reqwest::Method::POST, "/api/polls").json(body)).await?;
        Ok(e.poll)
    }

    /// Toggles the vote (single choice: replaces the previous one).
    pub async fn vote_poll(&self, poll_id: &str, option_id: &str) -> Result<Poll, ApiError> {
        let e: PollEnvelope = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/polls/{poll_id}/votes")).json(&serde_json::json!({ "option_id": option_id })),
        )
        .await?;
        Ok(e.poll)
    }

    pub async fn suggest_poll_option(&self, poll_id: &str, text: &str) -> Result<Poll, ApiError> {
        let e: PollEnvelope = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/polls/{poll_id}/options")).json(&serde_json::json!({ "text": text })),
        )
        .await?;
        Ok(e.poll)
    }

    pub async fn comment_poll(&self, poll_id: &str, text: &str) -> Result<Poll, ApiError> {
        let e: PollEnvelope = Self::send_json(
            self.req(reqwest::Method::POST, &format!("/api/polls/{poll_id}/comments")).json(&serde_json::json!({ "text": text })),
        )
        .await?;
        Ok(e.poll)
    }

    pub async fn set_poll_closed(&self, poll_id: &str, closed: bool) -> Result<Poll, ApiError> {
        let e: PollEnvelope = Self::send_json(
            self.req(reqwest::Method::PATCH, &format!("/api/polls/{poll_id}")).json(&serde_json::json!({ "closed": closed })),
        )
        .await?;
        Ok(e.poll)
    }

    pub async fn delete_poll(&self, poll_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/polls/{poll_id}"))).await
    }

    pub async fn focus_state(&self) -> Result<FocusState, ApiError> {
        let e: MutedEnvelope = Self::send_json(self.req(reqwest::Method::GET, "/api/focus/muted")).await?;
        Ok(FocusState {
            muted: e.muted.into_iter().map(|m| (m.channel_id, m.muted_until)).collect(),
            levels: e.levels.into_iter().map(|l| (l.channel_id, l.level)).collect(),
            servers: e.servers,
        })
    }

    /// Silence a channel, for `minutes` or until turned back on. Returns
    /// when the silence ends (RFC 3339), if it does.
    pub async fn mute_channel(&self, channel_id: &str, minutes: Option<u32>) -> Result<Option<String>, ApiError> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Reply {
            #[serde(default)]
            muted_until: Option<String>,
        }
        let body = match minutes {
            Some(m) => serde_json::json!({ "minutes": m }),
            None => serde_json::json!({}),
        };
        let r: Reply = Self::send_json(self.req(reqwest::Method::PUT, &format!("/api/channels/{channel_id}/mute")).json(&body)).await?;
        Ok(r.muted_until)
    }

    pub async fn unmute_channel(&self, channel_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/channels/{channel_id}/mute"))).await
    }

    /// `level`: "all", "mentions" or "none".
    pub async fn set_notification_level(&self, channel_id: &str, level: &str) -> Result<(), ApiError> {
        Self::send_empty(
            self.req(reqwest::Method::PUT, &format!("/api/channels/{channel_id}/notifications"))
                .json(&serde_json::json!({ "level": level })),
        )
        .await
    }

    /// Silences a whole server, for `minutes` or until turned back on.
    pub async fn mute_server(&self, server_id: &str, minutes: Option<u32>) -> Result<ServerNotifications, ApiError> {
        let body = match minutes {
            Some(m) => serde_json::json!({ "minutes": m }),
            None => serde_json::json!({}),
        };
        Self::send_json(self.req(reqwest::Method::PUT, &format!("/api/servers/{server_id}/mute")).json(&body)).await
    }

    pub async fn unmute_server(&self, server_id: &str) -> Result<ServerNotifications, ApiError> {
        Self::send_json(self.req(reqwest::Method::DELETE, &format!("/api/servers/{server_id}/mute"))).await
    }

    /// `choices`: any of `level`, `suppressEveryone`, `muteEvents`, `mobilePush`.
    pub async fn update_server_notifications(&self, server_id: &str, choices: &serde_json::Value) -> Result<ServerNotifications, ApiError> {
        Self::send_json(self.req(reqwest::Method::PUT, &format!("/api/servers/{server_id}/notifications")).json(choices)).await
    }

    /// 404 when the channel isn't muted.
    pub async fn focus_summary(&self, channel_id: &str) -> Result<FocusSummary, ApiError> {
        let e: SummaryEnvelope = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/channels/{channel_id}/focus-summary"))).await?;
        Ok(e.summary)
    }

    /// Pending reminders, due ones included (`due: true`).
    pub async fn reminders(&self) -> Result<Vec<Reminder>, ApiError> {
        let e: RemindersEnvelope = Self::send_json(self.req(reqwest::Method::GET, "/api/reminders")).await?;
        Ok(e.reminders)
    }

    /// `remind_at` RFC 3339, 30 s .. 365 d ahead.
    pub async fn create_reminder(&self, scope: &str, message_id: &str, remind_at: &str) -> Result<Reminder, ApiError> {
        let e: ReminderEnvelope = Self::send_json(
            self.req(reqwest::Method::POST, "/api/reminders")
                .json(&serde_json::json!({ "scope": scope, "message_id": message_id, "remind_at": remind_at })),
        )
        .await?;
        Ok(e.reminder)
    }

    /// Cancels, or acknowledges a fired one.
    pub async fn delete_reminder(&self, id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/reminders/{id}"))).await
    }

    pub async fn clear_games(&self) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, "/api/me/games")).await
    }

    /// Whether WoW Forever is up (the server asks wowforeverstatus.com and keeps it a minute).
    pub async fn wow_forever_status(&self) -> Result<crate::models::WowForeverStatus, ApiError> {
        let wrapped: Wrapped<crate::models::WowForeverStatus> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/wow/forever-status")).await?;
        Ok(wrapped.data)
    }
}

// -- admin -----------------------------------------------------------------------

impl ApiClient {
    /// The BI for `from..=to` (local days, `YYYY-MM-DD`), for the whole platform or one server
    /// (`GET /api/admin/analytics/v2`; the server keeps a period within a year).
    pub async fn analytics(&self, filters: &crate::cmd::AnalyticsFilters) -> Result<Analytics, ApiError> {
        // Built before any await: the serializer is not Send.
        let query = {
            let mut q = url::form_urlencoded::Serializer::new(String::new());
            q.append_pair("from", &filters.from).append_pair("to", &filters.to);
            if let Some(server) = &filters.server_id {
                q.append_pair("server", server);
            }
            q.finish()
        };
        let wrapped: Wrapped<Analytics> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/admin/analytics/v2?{query}"))).await?;
        Ok(wrapped.data)
    }

    /// Servers whose name contains `query`, at most 20, the most active first (the BI's filter).
    pub async fn analytics_servers(&self, query: &str) -> Result<Vec<crate::models::AnalyticsServer>, ApiError> {
        let q: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        let wrapped: Wrapped<Vec<crate::models::AnalyticsServer>> =
            Self::send_json(self.req(reqwest::Method::GET, &format!("/api/admin/analytics/servers?q={q}"))).await?;
        Ok(wrapped.data)
    }

    /// Admin: servers whose name or one of whose channels contains `query` (all when blank).
    pub async fn admin_servers(&self, query: &str) -> Result<Vec<crate::models::AdminServer>, ApiError> {
        let req = self.req(reqwest::Method::GET, "/api/admin/servers").query(&[("q", query)]);
        let wrapped: Wrapped<Vec<crate::models::AdminServer>> = Self::send_json(req).await?;
        Ok(wrapped.data)
    }

    /// Admin: enter a server without being seen (no welcome, not in the member list).
    pub async fn admin_enter_server(&self, server_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, &format!("/api/admin/servers/{server_id}/enter"))).await
    }

    /// Admin: leave a server entered hidden.
    pub async fn admin_leave_server(&self, server_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/admin/servers/{server_id}/enter"))).await
    }

    /// Admin: what the admins did, newest first.
    pub async fn admin_logs(&self) -> Result<Vec<crate::models::AdminLogEntry>, ApiError> {
        let wrapped: Wrapped<Vec<crate::models::AdminLogEntry>> = Self::send_json(self.req(reqwest::Method::GET, "/api/admin/logs")).await?;
        Ok(wrapped.data)
    }

    /// Federation, home side: an identity token for `domain` (docs/federation.md 7.1).
    pub async fn federation_identity_token(&self, domain: &str) -> Result<String, ApiError> {
        let body = serde_json::json!({ "audience": domain });
        let out: serde_json::Value = Self::send_json(self.req(reqwest::Method::POST, "/api/federation/identity-token").json(&body)).await?;
        out.get("token").and_then(|t| t.as_str()).map(str::to_string).ok_or(ApiError::Status(out, 200))
    }

    /// Federation, visited side: trades a home's identity token for a guest session here.
    pub async fn federation_guest_session(&self, token: &str) -> Result<crate::models::GuestSession, ApiError> {
        let body = serde_json::json!({ "token": token });
        Self::send_json(self.req(reqwest::Method::POST, "/api/federation/guest-session").json(&body)).await
    }

    /// Federation, home side: the instances this person connected to.
    pub async fn federation_connections(&self) -> Result<Vec<crate::models::FederationConnection>, ApiError> {
        let wrapped: Wrapped<Vec<crate::models::FederationConnection>> =
            Self::send_json(self.req(reqwest::Method::GET, "/api/federation/connections")).await?;
        Ok(wrapped.data)
    }

    /// Whether being mentioned on `domain` notifies me from here (docs/federation.md section 10).
    pub async fn set_federation_notify(&self, domain: &str, notify: bool) -> Result<Vec<crate::models::FederationConnection>, ApiError> {
        let wrapped: Wrapped<Vec<crate::models::FederationConnection>> = Self::send_json(
            self.req(reqwest::Method::PATCH, &format!("/api/federation/connections/{domain}")).json(&serde_json::json!({ "notify": notify })),
        )
        .await?;
        Ok(wrapped.data)
    }

    /// Admin: federation (docs/federation.md), this instance's key and the instances it talks to.
    pub async fn admin_federation(&self) -> Result<crate::models::FederationOverview, ApiError> {
        Self::send_json(self.req(reqwest::Method::GET, "/api/admin/federation")).await
    }

    /// Admin: adds an instance, with the fingerprint its team gave (blank: none).
    pub async fn admin_federation_add(&self, domain: &str, fingerprint: &str) -> Result<(), ApiError> {
        let fingerprint = fingerprint.trim();
        let body = serde_json::json!({
            "domain": domain.trim(),
            "fingerprint": if fingerprint.is_empty() { None } else { Some(fingerprint) },
        });
        let _: serde_json::Value = Self::send_json(self.req(reqwest::Method::POST, "/api/admin/federation/peers").json(&body)).await?;
        Ok(())
    }

    /// Admin: `{"status": …}` (allowed, blocked, paused) or `{"trustNewKey": true}` for one instance.
    pub async fn admin_federation_update(&self, domain: &str, change: serde_json::Value) -> Result<(), ApiError> {
        let req = self.req(reqwest::Method::PATCH, &format!("/api/admin/federation/peers/{domain}")).json(&change);
        let _: serde_json::Value = Self::send_json(req).await?;
        Ok(())
    }

    /// Admin: removes an instance (its remembered keys are forgotten).
    pub async fn admin_federation_remove(&self, domain: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/admin/federation/peers/{domain}"))).await
    }

    /// Admin: sends a signed request to the instance now (tests the connection both ways).
    pub async fn admin_federation_ping(&self, domain: &str) -> Result<crate::models::FederationPing, ApiError> {
        Self::send_json(self.req(reqwest::Method::POST, &format!("/api/admin/federation/peers/{domain}/ping"))).await
    }

    /// Admin: replaces this instance's key with a new one the old one signs.
    pub async fn admin_federation_rotate(&self) -> Result<(), ApiError> {
        let _: serde_json::Value = Self::send_json(self.req(reqwest::Method::POST, "/api/admin/federation/key/rotate")).await?;
        Ok(())
    }

    /// Reports someone else's direct message to the Dissonance team (`reason` may be blank).
    /// `texts`: what this app read of the encrypted messages of the copy (docs/e2ee.md section 9).
    pub async fn report_dm(&self, conversation_id: &str, message_id: &str, reason: &str, texts: &[(String, String)]) -> Result<(), ApiError> {
        let texts: Vec<_> = texts.iter().map(|(id, content)| serde_json::json!({ "id": id, "content": content })).collect();
        let body = serde_json::json!({ "messageId": message_id, "reason": reason, "texts": texts });
        let _: serde_json::Value = Self::send_json(self.req(reqwest::Method::POST, &format!("/api/dm/{conversation_id}/report")).json(&body)).await?;
        Ok(())
    }

    /// Admin: reports with `status` ("open" or "resolved"), newest first, without the copies.
    pub async fn admin_reports(&self, status: &str) -> Result<Vec<crate::models::AdminReport>, ApiError> {
        let req = self.req(reqwest::Method::GET, "/api/admin/reports").query(&[("status", status)]);
        let wrapped: Wrapped<Vec<crate::models::AdminReport>> = Self::send_json(req).await?;
        Ok(wrapped.data)
    }

    /// Admin: one report with its copy of the conversation (the server logs each opening).
    pub async fn admin_report(&self, id: &str) -> Result<crate::models::AdminReport, ApiError> {
        let wrapped: Wrapped<crate::models::AdminReport> = Self::send_json(self.req(reqwest::Method::GET, &format!("/api/admin/reports/{id}"))).await?;
        Ok(wrapped.data)
    }

    /// Admin: marks a report resolved.
    /// Admin: passes a report on to the team of the reported person's instance (logged).
    pub async fn pass_on_report(&self, id: &str) -> Result<crate::models::AdminReport, ApiError> {
        let wrapped: Wrapped<crate::models::AdminReport> = Self::send_json(self.req(reqwest::Method::POST, &format!("/api/admin/reports/{id}/pass-on"))).await?;
        Ok(wrapped.data)
    }

    pub async fn resolve_report(&self, id: &str) -> Result<crate::models::AdminReport, ApiError> {
        let wrapped: Wrapped<crate::models::AdminReport> = Self::send_json(self.req(reqwest::Method::POST, &format!("/api/admin/reports/{id}/resolve"))).await?;
        Ok(wrapped.data)
    }

    /// One page of the admin's user list, newest first (`after`: the `next_cursor` of the page
    /// before; `query`: matched on the server against name, username and email).
    pub async fn admin_users_page(&self, after: Option<&str>, query: &str) -> Result<AdminUsersPage, ApiError> {
        let mut params = vec![("limit", ADMIN_USERS_PAGE.to_string())];
        if let Some(a) = after {
            params.push(("after", a.to_string()));
        }
        if !query.trim().is_empty() {
            params.push(("q", query.trim().to_string()));
        }
        Self::send_json(self.req(reqwest::Method::GET, "/api/admin/users").query(&params)).await
    }

    /// Admin: suspends an account (`suspended` true; it can't sign in) or lifts it.
    pub async fn set_user_suspended(&self, user_id: &str, suspended: bool) -> Result<(), ApiError> {
        let method = if suspended { reqwest::Method::POST } else { reqwest::Method::DELETE };
        Self::send_empty(self.req(method, &format!("/api/admin/users/{user_id}/suspend"))).await
    }

    /// Admin: gives an account a platform role (`crate::platform_role`).
    pub async fn set_user_role(&self, user_id: &str, role: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::PUT, &format!("/api/admin/users/{user_id}/role")).json(&serde_json::json!({ "role": role }))).await
    }

    /// Admin: turns two-factor sign-in off for the account (lost phone and codes).
    pub async fn reset_two_factor(&self, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/admin/users/{user_id}/2fa"))).await
    }

    /// Ends the user's sessions.
    pub async fn revoke_access(&self, user_id: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/admin/users/{user_id}/access"))).await
    }

    pub async fn allowed_emails(&self) -> Result<Vec<String>, ApiError> {
        let wrapped: Wrapped<Vec<String>> = Self::send_json(self.req(reqwest::Method::GET, "/api/admin/allowed-emails")).await?;
        Ok(wrapped.data)
    }

    /// The "Ataques" tab (admins only).
    pub async fn admin_security(&self) -> Result<crate::models::SecurityOverview, ApiError> {
        let wrapped: Wrapped<crate::models::SecurityOverview> = Self::send_json(self.req(reqwest::Method::GET, "/api/admin/security")).await?;
        Ok(wrapped.data)
    }

    /// Blocks `ip` for `minutes` (60, 1440, 10080; None until unblocked).
    pub async fn admin_block_ip(&self, ip: &str, minutes: Option<u32>, reason: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "ip": ip, "minutes": minutes, "reason": reason });
        Self::send_empty(self.req(reqwest::Method::POST, "/api/admin/security/blocks").json(&body)).await
    }

    pub async fn admin_unblock_ip(&self, ip: &str) -> Result<(), ApiError> {
        let enc: String = url::form_urlencoded::byte_serialize(ip.as_bytes()).collect();
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/admin/security/blocks/{enc}"))).await
    }

    pub async fn add_allowed_email(&self, email: &str) -> Result<(), ApiError> {
        Self::send_empty(self.req(reqwest::Method::POST, "/api/admin/allowed-emails").json(&serde_json::json!({ "email": email }))).await
    }

    pub async fn remove_allowed_email(&self, email: &str) -> Result<(), ApiError> {
        let enc: String = url::form_urlencoded::byte_serialize(email.as_bytes()).collect();
        Self::send_empty(self.req(reqwest::Method::DELETE, &format!("/api/admin/allowed-emails/{enc}"))).await
    }
}

// -- account (raw patch) ---------------------------------------------------------------

impl ApiClient {
    /// `PATCH /api/me` with any JSON body (e.g. `{"avatarUrl": null}`,
    /// which the typed `UpdateMe` can't express).
    pub async fn patch_me(&self, patch: &serde_json::Value) -> Result<Me, ApiError> {
        let wrapped: Wrapped<Me> = Self::send_json(self.req(reqwest::Method::PATCH, "/api/me").json(patch)).await?;
        Ok(wrapped.data)
    }
}

#[cfg(test)]
mod error_tests {
    use super::*;

    #[test]
    fn error_messages_are_human() {
        let e = ApiError::Status(serde_json::json!({ "error": "member_hierarchy" }), 403);
        assert_eq!(e.to_string(), "their highest role is not below yours");
        // Changeset refusals (422) list per-field messages.
        let e = ApiError::Status(serde_json::json!({ "errors": { "name": ["can't be blank"], "color": ["is invalid"] } }), 422);
        assert_eq!(e.to_string(), "color is invalid · name can't be blank");
        // Nothing recognizable: fall back to the status code.
        let e = ApiError::Status(serde_json::json!({}), 500);
        assert_eq!(e.to_string(), "server error (500)");
    }
}

/// Users per page of the admin list; the next page loads as the list reaches its end.
pub const ADMIN_USERS_PAGE: usize = 50;

/// A page of `GET /api/admin/users?limit=…`.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUsersPage {
    pub data: Vec<AdminUser>,
    #[serde(default)]
    pub next_cursor: Option<String>,
    #[serde(default)]
    pub total: u64,
}
