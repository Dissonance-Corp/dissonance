//! Guest sessions on other instances (docs/federation.md 7.4): one home session and one
//! guest session per connected instance, each with its own core (store, socket, voice).
//!
//! The views read `app.store` and send to `app.cmd_tx`, so the instance the person is on is
//! simply the active core: `switch_to` swaps it in, and parks the one that was there. The rail
//! draws every instance's servers by making each one active in turn while it draws its part.
//!
//! The home session asks for each guest session (`Cmd::ConnectGuest`, an identity token from
//! home traded at the other instance); the app starts its core, renews it before its 24 hours
//! end, and reopens the instances home remembers when the person signs in.

use crate::app::{DissonanceApp, ToastKind};
use dissonance_core::store::Selection;
use dissonance_core::{Cmd, CoreEvent, Store};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A core that is not the active one: home while the person is on another instance, or a
/// guest session they are not on.
pub struct Parked {
    /// None: home.
    pub domain: Option<String>,
    pub store: Arc<Store>,
    pub cmd_tx: dissonance_core::CmdTx,
    pub evt_rx: std::sync::mpsc::Receiver<CoreEvent>,
}

/// What the app keeps of a guest session.
pub struct GuestMeta {
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    /// A renewal (or the first connection) is on its way.
    pub asking_since: Option<Instant>,
}

#[derive(Default)]
pub struct Federation {
    /// The instance the active core belongs to (None: home).
    pub active: Option<String>,
    pub parked: Vec<Parked>,
    pub guests: HashMap<String, GuestMeta>,
    /// Whether the rail part being drawn is the instance the person is on (only that one
    /// shows its selection), and whether its servers can be dragged (home's order only).
    pub section_live: bool,
    pub section_drag: bool,
    pub rt: Option<tokio::runtime::Handle>,
    /// When the active core last changed: a guest session that was just picked may still
    /// be on its home page until it opens the server.
    pub switched_at: Option<Instant>,
}

/// Renew a guest session this long before it ends.
const RENEW_BEFORE: chrono::Duration = chrono::Duration::hours(1);
/// Ask again after a failed or unanswered request.
const RETRY_AFTER: Duration = Duration::from_secs(60);

impl DissonanceApp {
    /// The person moves to `domain` (None: home): its core becomes the active one. Nothing
    /// happens for an instance without a core.
    pub fn switch_to(&mut self, domain: Option<String>) {
        if self.federation.active != domain && self.swap_active(domain) {
            self.federation.switched_at = Some(Instant::now());
        }
    }

    /// Makes `domain`'s core the active one without the person moving (the rail drawing each
    /// instance's part). False when there is no such core.
    pub fn swap_active(&mut self, domain: Option<String>) -> bool {
        if self.federation.active == domain {
            return true;
        }
        let Some(i) = self.federation.parked.iter().position(|p| p.domain == domain) else { return false };
        let slot = &mut self.federation.parked[i];
        std::mem::swap(&mut self.store, &mut slot.store);
        std::mem::swap(&mut self.cmd_tx, &mut slot.cmd_tx);
        std::mem::swap(&mut self.evt_rx, &mut slot.evt_rx);
        slot.domain = std::mem::replace(&mut self.federation.active, domain);
        true
    }

    /// The home session's commands, whichever instance is active.
    pub fn home_cmd(&self) -> dissonance_core::CmdTx {
        self.cmd_for(None).expect("home core")
    }

    /// The commands of `domain`'s session (None: home), if it has one.
    pub fn cmd_for(&self, domain: Option<&str>) -> Option<dissonance_core::CmdTx> {
        if self.federation.active.as_deref() == domain {
            return Some(self.cmd_tx.clone());
        }
        self.federation.parked.iter().find(|p| p.domain.as_deref() == domain).map(|p| p.cmd_tx.clone())
    }

    /// The instances with a guest session, in a stable order.
    pub fn guest_domains(&self) -> Vec<String> {
        let mut list: Vec<String> = self.federation.guests.keys().cloned().collect();
        list.sort();
        list
    }

    /// Home's domain, as other instances name it (the host without "www.").
    pub fn home_domain(&self) -> Option<String> {
        let store = if self.federation.active.is_none() {
            &self.store
        } else {
            &self.federation.parked.iter().find(|p| p.domain.is_none())?.store
        };
        store.base_url().as_deref().and_then(domain_of)
    }

    /// Once a frame: what the parked cores said, renewals, and keeping one call at a time.
    pub fn federation_tick(&mut self) {
        let mut events = Vec::new();
        for p in &self.federation.parked {
            while let Ok(ev) = p.evt_rx.try_recv() {
                events.push((p.domain.clone(), ev));
            }
        }
        for (domain, ev) in events {
            self.parked_event(domain, ev);
        }

        // Renew before the end, and try again a minute after a failure.
        let now = chrono::Utc::now();
        let due: Vec<String> = self
            .federation
            .guests
            .iter()
            .filter(|(_, m)| m.asking_since.is_none_or(|t| t.elapsed() > RETRY_AFTER))
            .filter(|(_, m)| m.expires_at.is_none_or(|e| e - now < RENEW_BEFORE))
            .map(|(d, _)| d.clone())
            .collect();
        for domain in due {
            if let Some(m) = self.federation.guests.get_mut(&domain) {
                m.asking_since = Some(Instant::now());
            }
            let _ = self.home_cmd().send(Cmd::ConnectGuest { domain, join_code: None });
        }

        if self.federation.active.is_some() {
            // Settings, the admin panel and the home page belong to home (a guest session
            // just picked is given a moment to open its server).
            let settled = self.federation.switched_at.is_none_or(|t| t.elapsed() > Duration::from_secs(3));
            if self.settings_open || self.admin_open || (settled && self.store.selection() == Selection::Home) {
                self.switch_to(None);
            }
        }
        // One call at a time: joining one leaves the call on another instance.
        if self.store.voice_session().is_some() {
            for p in &self.federation.parked {
                if p.store.voice_session().is_some() {
                    let _ = p.cmd_tx.send(Cmd::VoiceLeave);
                }
            }
        }
    }

    fn parked_event(&mut self, domain: Option<String>, ev: CoreEvent) {
        if self.federation_event(&ev) {
            return;
        }
        match ev {
            CoreEvent::Error { message } | CoreEvent::Toast { message } => {
                let title = domain.or_else(|| self.home_domain()).unwrap_or_default();
                self.toast_detail(ToastKind::Info, title, message);
            }
            CoreEvent::ServerJoined { server_id } => {
                self.switch_to(domain);
                self.server_dialog = None;
                self.call_view = false;
                let _ = self.cmd_tx.send(Cmd::SelectServer { server_id, channel_id: None });
            }
            _ => {}
        }
    }

    /// The federation events, from whichever core sends them. True when handled.
    pub fn federation_event(&mut self, ev: &CoreEvent) -> bool {
        match ev {
            CoreEvent::GuestSession { domain, base_url, token, expires_at, join_code } => {
                self.guest_session(domain, base_url, token, expires_at, join_code.clone());
                true
            }
            CoreEvent::GuestFailed { domain, message, joining } => {
                if let Some(m) = self.federation.guests.get_mut(domain) {
                    m.asking_since = Some(Instant::now());
                }
                if *joining {
                    if let Some(crate::app::ServerDialog::Join { busy, error, .. }) = self.server_dialog.as_mut() {
                        *busy = false;
                        *error = Some(format!("{domain}: {message}"));
                    }
                } else {
                    tracing::info!("guest session on {domain} failed: {message}");
                }
                true
            }
            CoreEvent::FederationConnections { domains } => {
                for domain in domains {
                    if !self.federation.guests.contains_key(domain) {
                        self.federation.guests.insert(domain.clone(), GuestMeta { expires_at: None, asking_since: Some(Instant::now()) });
                        let _ = self.home_cmd().send(Cmd::ConnectGuest { domain: domain.clone(), join_code: None });
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn guest_session(&mut self, domain: &str, base_url: &str, token: &str, expires_at: &str, join_code: Option<String>) {
        let expires = chrono::DateTime::parse_from_rfc3339(expires_at).ok().map(|d| d.with_timezone(&chrono::Utc));
        self.federation.guests.insert(domain.to_string(), GuestMeta { expires_at: expires, asking_since: None });
        let auth = Cmd::Authenticate { base_url: base_url.to_string(), token: token.to_string() };

        let cmd = match self.cmd_for(Some(domain)) {
            // A renewal: the session starts again with the new token.
            Some(cmd) => cmd,
            None => {
                let Some(rt) = self.federation.rt.clone() else { return };
                let (tx, rx) = std::sync::mpsc::channel::<CoreEvent>();
                let cfg = dissonance_core::config::Config::load();
                let store = Arc::new(Store::new(tx, false, cfg.notifications));
                store.set_guest_of(domain.to_string());
                store.set_base_url(base_url.to_string());
                store.set_voice_quality(cfg.voice_quality);
                store.set_audio_config(cfg.audio.clone());
                store.set_live_settings(cfg.live);
                let core = dissonance_core::spawn_guest(store.clone(), rt);
                let cmd = core.cmd_tx.clone();
                self.federation.parked.push(Parked { domain: Some(domain.to_string()), store, cmd_tx: core.cmd_tx, evt_rx: rx });
                cmd
            }
        };
        let _ = cmd.send(auth);
        if let Some(code) = join_code {
            // Queued behind the sign-in; `ServerJoined` then opens the server there.
            let _ = cmd.send(Cmd::JoinServer { code });
        }
    }

    /// The join dialog's link or code: an invite here, on an instance already connected, or on
    /// another instance (connected first, as a guest).
    pub fn join_invite(&mut self, input: &str) {
        let trimmed = input.trim().trim_end_matches('/');
        let code = trimmed.rsplit('/').next().unwrap_or("").to_string();
        let target = if trimmed.contains("://") { domain_of(trimmed) } else { None };
        let home = self.home_domain();
        match target {
            Some(d) if Some(&d) != home.as_ref() => {
                if let Some(cmd) = self.cmd_for(Some(&d)) {
                    let _ = cmd.send(Cmd::JoinServer { code });
                } else {
                    self.federation.guests.insert(d.clone(), GuestMeta { expires_at: None, asking_since: Some(Instant::now()) });
                    let _ = self.home_cmd().send(Cmd::ConnectGuest { domain: d, join_code: Some(code) });
                }
            }
            _ => {
                self.switch_to(None);
                let _ = self.cmd_tx.send(Cmd::JoinServer { code });
            }
        }
    }
}

/// The domain other instances know an address by: its host (and port, when not the default),
/// lowercased, without "www.".
pub fn domain_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_lowercase();
    let default = match scheme.to_lowercase().as_str() {
        "https" => ":443",
        "http" => ":80",
        _ => return None,
    };
    let authority = authority.strip_suffix(default).unwrap_or(&authority);
    let authority = authority.strip_prefix("www.").unwrap_or(authority);
    let valid = !authority.is_empty() && authority.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    valid.then(|| authority.to_string())
}

#[cfg(test)]
mod tests {
    use super::domain_of;

    #[test]
    fn names_an_instance_like_the_server() {
        assert_eq!(domain_of("https://www.Dissonance.com.br/app/invite/abc").as_deref(), Some("dissonance.com.br"));
        assert_eq!(domain_of("http://localhost:4001/app/invite/abc").as_deref(), Some("localhost:4001"));
        assert_eq!(domain_of("https://chat.example.com:443/x").as_deref(), Some("chat.example.com"));
        assert_eq!(domain_of("not a url"), None);
    }
}
