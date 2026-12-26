//! Browser sign-in for native apps (RFC 8252): loopback redirect + PKCE.
//!
//! 1. Listen on `127.0.0.1:<random port>`; make a PKCE verifier/challenge
//!    and a `state`.
//! 2. The UI opens `{server}/auth/desktop/google?port&state&code_challenge`.
//! 3. The backend sends the browser back to `127.0.0.1:<port>/callback` with
//!    a one-time `code` (never a session token).
//! 4. We POST `code` + `code_verifier` to `/auth/desktop/exchange` and get
//!    the session token in the response body, then continue exactly like a
//!    stored-token start (`Cmd::Authenticate`).
//!
//! No OS URL-scheme registration involved, identical on Linux/Windows/macOS.

use crate::text::tr;
use crate::cmd::{Cmd, CoreEvent};
use crate::store::Store;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedSender;

/// How long we wait for the user to finish in the browser.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

/// The single in-flight sign-in (a new one replaces it).
static PENDING: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);

/// Random URL-safe string (`bytes` of entropy).
fn random(bytes: usize) -> String {
    let mut out = Vec::with_capacity(bytes);
    while out.len() < bytes {
        out.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    }
    out.truncate(bytes);
    URL_SAFE_NO_PAD.encode(out)
}

pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Starts a sign-in against `base_url`; the browser URL goes to the UI via
/// `CoreEvent::OpenUrl`. Success sends `Cmd::Authenticate` on `cmd_tx`.
pub async fn start(store: Arc<Store>, cmd_tx: UnboundedSender<Cmd>, base_url: String) {
    cancel();
    let listener = match TcpListener::bind(("127.0.0.1", 0)).await {
        Ok(l) => l,
        Err(e) => {
            store.emit(CoreEvent::Error { message: crate::text::tr("core.signInListen", "sign-in: can't listen locally: {error}", &[("error", &e.to_string())]) });
            return;
        }
    };
    let port = match listener.local_addr() {
        Ok(a) => a.port(),
        Err(e) => {
            store.emit(CoreEvent::Error { message: crate::text::tr("core.signIn", "sign-in: {error}", &[("error", &e.to_string())]) });
            return;
        }
    };
    let verifier = random(48);
    let state = random(24);
    let url = format!(
        "{}/auth/desktop/google?port={port}&state={state}&code_challenge={}",
        base_url.trim_end_matches('/'),
        pkce_challenge(&verifier)
    );
    store.emit(CoreEvent::OpenUrl { url });

    let task = tokio::spawn(async move {
        let result = tokio::time::timeout(LOGIN_TIMEOUT, wait_for_code(&listener, &state)).await;
        let code = match result {
            Ok(Ok(code)) => code,
            Ok(Err(e)) => {
                store.emit(CoreEvent::LoginFinished { ok: false });
                store.emit(CoreEvent::Error { message: crate::text::tr("core.signInFailed", "sign-in failed: {error}", &[("error", &e.to_string())]) });
                return;
            }
            Err(_) => {
                store.emit(CoreEvent::LoginFinished { ok: false });
                store.emit(CoreEvent::Toast { message: crate::text::tr("core.signInTimeout", "sign-in timed out — try again", &[]) });
                return;
            }
        };
        match exchange(&base_url, &code, &verifier).await {
            Ok(token) => {
                if crate::secrets::save_token(&token).is_err() {
                    store.emit(CoreEvent::Toast {
                        message: crate::text::tr("core.keychainRefused", "signed in, but the OS credential store refused to save the token", &[])
                            .into(),
                    });
                }
                store.emit(CoreEvent::LoginFinished { ok: true });
                let _ = cmd_tx.send(Cmd::Authenticate { base_url, token });
            }
            Err(e) => {
                store.emit(CoreEvent::LoginFinished { ok: false });
                store.emit(CoreEvent::Error { message: crate::text::tr("core.signInFailed", "sign-in failed: {error}", &[("error", &e.to_string())]) });
            }
        }
    });
    *PENDING.lock() = Some(task);
}

/// Abandons an in-flight sign-in (closes the loopback port).
pub fn cancel() {
    if let Some(t) = PENDING.lock().take() {
        t.abort();
    }
}

/// Serves loopback requests until one carries our `state` and a code (or
/// an error from the server).
async fn wait_for_code(listener: &TcpListener, state: &str) -> anyhow::Result<String> {
    loop {
        let (mut sock, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), sock.read(&mut buf)).await {
            Ok(Ok(n)) => n,
            _ => continue,
        };
        let head = String::from_utf8_lossy(&buf[..n]);
        let target = head
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("GET "))
            .and_then(|l| l.split(' ').next())
            .unwrap_or("");
        let Some(query) = target.strip_prefix("/callback?") else {
            let _ = sock
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        };
        let params: std::collections::HashMap<String, String> =
            url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        // Someone else poking the port (or a stale tab): ignore it.
        if params.get("state").map(String::as_str) != Some(state) {
            respond(&mut sock, false, &tr("loginPage.stale", "This sign-in link is stale. Start again from the app.", &[])).await;
            continue;
        }
        if let Some(err) = params.get("error") {
            let msg = if err == "suspended" {
                tr("apiError.accountSuspended", "This account is suspended. Contact the Dissonance team.", &[])
            } else {
                tr("loginPage.failedWith", "Sign-in failed: {error}", &[("error", &err.to_string())])
            };
            respond(&mut sock, false, &msg).await;
            anyhow::bail!("{err}");
        }
        if let Some(code) = params.get("code") {
            respond(&mut sock, true, &tr("loginPage.close", "You can close this tab and go back to Dissonance.", &[])).await;
            return Ok(code.clone());
        }
        respond(&mut sock, false, &tr("loginPage.unexpected", "Unexpected response from the server.", &[])).await;
    }
}

async fn respond(sock: &mut tokio::net::TcpStream, ok: bool, msg: &str) {
    let (title, color) = if ok {
        (tr("loginPage.signedIn", "You're signed in", &[]), "#7667F5")
    } else {
        (tr("loginPage.failedTitle", "Something went wrong", &[]), "#F04747")
    };
    let title = html_escape(&title);
    let body = format!(
        "<!doctype html><html><head><meta charset=utf-8><title>Dissonance</title>\
         <meta name=viewport content='width=device-width'></head>\
         <body style=\"margin:0;height:100vh;display:grid;place-items:center;background:#1B1C20;\
         color:#F2F3F5;font-family:Inter,system-ui,sans-serif\"><div style=\"text-align:center\">\
         <div style=\"font-size:28px;font-weight:600;color:{color}\">{title}</div>\
         <p style=\"color:#B5BAC3\">{}</p></div></body></html>",
        html_escape(msg)
    );
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes()).await;
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Username/password sign-in or registration. Runs off the session loop. `who` is the
/// typed username / e-mail, which names the keychain entry of the device secret.
pub fn password(
    store: Arc<Store>,
    cmd_tx: UnboundedSender<Cmd>,
    base_url: String,
    path: &'static str,
    who: String,
    body: serde_json::Value,
) {
    tokio::spawn(async move {
        #[derive(serde::Deserialize, Default)]
        #[serde(default)]
        struct Resp {
            token: Option<String>,
            error: Option<String>,
            fields: std::collections::HashMap<String, Vec<String>>,
            /// "totp" with a `challenge`: two-factor is on, ask for the app's code.
            /// "code" with a `challenge`: a new device, ask for the e-mailed code.
            verification: Option<String>,
            challenge: Option<String>,
            /// Marks this device as known to the account (sent back at the next sign-in).
            #[serde(rename = "deviceSecret")]
            device_secret: Option<String>,
        }
        let url = format!("{}{path}", base_url.trim_end_matches('/'));
        let sent = crate::api::http_client()
            .post(url)
            .json(&body)
            .timeout(Duration::from_secs(20))
            .send()
            .await;
        let (status, body) = match sent {
            Ok(r) => (r.status(), r.json::<serde_json::Value>().await.unwrap_or_default()),
            Err(e) => {
                let message = if e.is_connect() || e.is_timeout() {
                    crate::text::tr("apiError.network", "can't reach the server", &[])
                } else {
                    e.to_string()
                };
                store.emit(CoreEvent::LoginError { message, fields: Default::default(), status: 0 });
                return;
            }
        };
        // The invite is of a server whose hosting plan has no room for one more member.
        let full = (body["error"] == "plan_limit").then(|| crate::plans::refusal_message(&body));
        let resp: Resp = serde_json::from_value(body).unwrap_or_default();
        // Two-factor on: the password was right, the app's code comes next.
        if status.as_u16() == 202 && resp.verification.as_deref() == Some("totp") {
            if let Some(challenge) = resp.challenge {
                store.emit(CoreEvent::LoginTwoFactor { challenge });
                return;
            }
        }
        // A new device: the password was right and the code is on its way by e-mail.
        if status.as_u16() == 202 && resp.verification.as_deref() == Some("code") {
            if let Some(challenge) = resp.challenge {
                store.emit(CoreEvent::LoginDeviceCode { challenge });
                return;
            }
        }
        // The step expired or ran out of tries: back to the password.
        if status.as_u16() == 410 && path.ends_with("/verify") {
            let message = resp.error.map(|e| crate::text::server_error(&e)).unwrap_or_default();
            store.emit(CoreEvent::LoginStepGone { message });
            return;
        }
        match (status.is_success(), resp.token) {
            (true, Some(token)) => {
                if let Some(secret) = resp.device_secret.clone() {
                    let kept = tokio::task::spawn_blocking(move || crate::secrets::save_device_secret(&who, &secret)).await;
                    // Not fatal: the next sign-in just asks for a code again.
                    if !matches!(kept, Ok(Ok(()))) {
                        tracing::warn!("could not keep the device secret in the credential store");
                    }
                }
                if crate::secrets::save_token(&token).is_err() {
                    store.emit(CoreEvent::Toast {
                        message: crate::text::tr("core.keychainRefused", "signed in, but the OS credential store refused to save the token", &[])
                            .into(),
                    });
                }
                store.emit(CoreEvent::LoginFinished { ok: true });
                let _ = cmd_tx.send(Cmd::Authenticate { base_url, token });
            }
            _ => {
                let fields = resp
                    .fields
                    .into_iter()
                    .filter_map(|(k, v)| v.into_iter().next().map(|m| (k, crate::text::server_error(&m))))
                    .collect();
                let message = full.or_else(|| resp.error.map(|e| crate::text::server_error(&e))).unwrap_or_else(|| {
                    if status.as_u16() == 404 {
                        "this server doesn't support password accounts".into()
                    } else {
                        crate::text::tr("landing.loginFailed", "sign-in failed", &[])
                    }
                });
                store.emit(CoreEvent::LoginError { message, fields, status: status.as_u16() });
            }
        }
    });
}

/// "Forgot my password": asks the server to mail a link. Like the web form,
/// the answer is the same whether or not the address has an account; a 429
/// carries the wait (`retryAfter`, seconds).
pub fn forgot(store: Arc<Store>, base_url: String, email: String) {
    tokio::spawn(async move {
        #[derive(serde::Deserialize, Default)]
        #[serde(default, rename_all = "camelCase")]
        struct Resp {
            retry_after: Option<u64>,
        }
        let url = format!("{}/auth/password/forgot", base_url.trim_end_matches('/'));
        let sent = crate::api::http_client()
            .post(url)
            .json(&serde_json::json!({ "email": email }))
            .timeout(Duration::from_secs(20))
            .send()
            .await;
        match sent {
            Ok(r) if r.status().as_u16() == 429 => {
                let wait = r.json::<Resp>().await.unwrap_or_default().retry_after.filter(|s| *s > 0);
                store.emit(CoreEvent::ForgotResult { sent: false, retry_after: wait });
            }
            Ok(r) if r.status().is_success() => {
                store.emit(CoreEvent::ForgotResult { sent: true, retry_after: None });
            }
            Ok(r) => {
                let status = r.status().as_u16();
                let message = crate::text::tr("landing.loginFailed", "sign-in failed", &[]);
                store.emit(CoreEvent::LoginError { message, fields: Default::default(), status });
            }
            Err(_) => {
                let message = crate::text::tr("apiError.network", "can't reach the server", &[]);
                store.emit(CoreEvent::LoginError { message, fields: Default::default(), status: 0 });
            }
        }
    });
}

async fn exchange(base_url: &str, code: &str, verifier: &str) -> anyhow::Result<String> {
    #[derive(serde::Deserialize)]
    struct Resp {
        token: String,
    }
    let url = format!("{}/auth/desktop/exchange", base_url.trim_end_matches('/'));
    let resp = crate::api::http_client()
        .post(url)
        .json(&serde_json::json!({ "code": code, "code_verifier": verifier }))
        .timeout(Duration::from_secs(20))
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("server refused the sign-in code ({})", resp.status());
    }
    Ok(resp.json::<Resp>().await?.token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        // RFC 7636 appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    /// One canned HTTP answer on loopback; the request body is handed back.
    async fn canned(status: &str, body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let status = status.to_string();
        let handle = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            request
        });
        (base, handle)
    }

    fn first_event(rx: &std::sync::mpsc::Receiver<CoreEvent>) -> CoreEvent {
        rx.recv_timeout(Duration::from_secs(5)).expect("an event")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_new_device_gets_the_code_step() {
        let (base, server) = canned("202 Accepted", r#"{"verification":"code","challenge":"abc"}"#).await;
        let (tx, rx) = std::sync::mpsc::channel();
        let store = Arc::new(Store::new(tx, false, false));
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        password(store, cmd_tx, base, "/auth/password/login", "ana".into(), serde_json::json!({ "device": "" }));
        match first_event(&rx) {
            CoreEvent::LoginDeviceCode { challenge } => assert_eq!(challenge, "abc"),
            other => panic!("expected the code step, got {other:?}"),
        }
        // The device field is what asks the server for the code.
        assert!(server.await.unwrap().contains(r#""device":"""#));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_dead_code_step_goes_back_to_the_password() {
        let (base, _server) = canned("410 Gone", r#"{"error":"that code has expired — sign in again to get a new one"}"#).await;
        let (tx, rx) = std::sync::mpsc::channel();
        let store = Arc::new(Store::new(tx, false, false));
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        password(store, cmd_tx, base, "/auth/password/login/verify", "ana".into(), serde_json::json!({}));
        assert!(matches!(first_event(&rx), CoreEvent::LoginStepGone { .. }));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_wrong_code_keeps_the_step() {
        let (base, _server) = canned("401 Unauthorized", r#"{"error":"that code is not right"}"#).await;
        let (tx, rx) = std::sync::mpsc::channel();
        let store = Arc::new(Store::new(tx, false, false));
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        password(store, cmd_tx, base, "/auth/password/login/verify", "ana".into(), serde_json::json!({}));
        match first_event(&rx) {
            CoreEvent::LoginError { status, .. } => assert_eq!(status, 401),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn randoms_are_urlsafe_and_long_enough() {
        let v = random(48);
        assert!(v.len() >= 43 && v.len() <= 128, "{}", v.len());
        assert!(v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_ne!(random(24), random(24));
    }

    /// Loopback server: ignores stray/stale requests, returns the code for
    /// the right state, and answers the browser with HTML.
    #[tokio::test]
    async fn loopback_accepts_only_matching_state() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let waiter = tokio::spawn(async move { wait_for_code(&listener, "good-state-123").await });
        let get = |path: String| async move {
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).await.unwrap();
            out
        };
        assert!(get("/favicon.ico".into()).await.starts_with("HTTP/1.1 404"));
        assert!(get("/callback?code=x&state=evil-state".into()).await.contains("stale"));
        let ok = get("/callback?code=the-code&state=good-state-123".into()).await;
        assert!(ok.contains("You're signed in"));
        assert_eq!(waiter.await.unwrap().unwrap(), "the-code");
    }
}
