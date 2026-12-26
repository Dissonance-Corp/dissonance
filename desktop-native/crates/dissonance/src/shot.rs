//! Headless-ish visual checks: `DISSONANCE_SCREENSHOT=out.png` renders a few
//! frames, saves the window to a PNG and quits. Used by release testing and
//! to review UI changes without clicking around:
//!
//!   DISSONANCE_SCREENSHOT=/tmp/login.png cargo run
//!
//! With a token (`DISSONANCE_SCREENSHOT_TOKEN`), `DISSONANCE_SCREEN` picks
//! the view: `settings[:tab]`, `server:<id>`, `server:<id>/<channel id>`,
//! `dm:<conversation id>`, `call:<server id>/<voice channel id>` (joins
//! the call; needs a reachable LiveKit), `friends:online|all|pending|add`,
//! `profile:<user id>`, `invite:<server id>`, `switcher`, `new-dm`, `server-dialog`. Use `DISSONANCE_PROFILE` too, so the run keeps
//! its own config. Without a token, `signing-in` shows the start page
//! waiting for the browser sign-in.
//!
//! Soundboard and moderation: `soundboard:<server>/<voice channel>` (joins,
//! opens the panel; `soundboard-sidebar:` opens it from the sidebar's voice
//! panel instead), `soundboard-play:<server>/<voice channel>/<sound id>`
//! (also plays that sound to the call — run a second profile in the same
//! call to see it arrive), `add-sound:<server>/<voice channel>` (the dialog;
//! `DISSONANCE_SCREEN_FILE=<audio file>` preloads the trimmer) and
//! `moderator:<server>/<user>[:messages]`.
//! `DISSONANCE_OPEN=status` (any screen) opens the status menu; `thread:<id>` (with
//! `server:<id>/<its channel>`) opens a thread beside it; `roles:<server>/<user>`
//! (with that server open) opens the member-roles dialog. `share-options:<server>/<voice
//! channel>` shares the first screen and opens the stream menu.
//!
//! `DISSONANCE_POINTER` plays mouse input once the view has settled, then
//! captures: steps separated by `;`, in window points: `drag:x1,y1,x2,y2`
//! (left button, e.g. to select text), `click:x,y`, `rclick:x,y` (opens
//! context menus), `move:x,y` (hover), `scroll:x,y,dy` (the wheel; positive
//! dy shows what is above), `key:ArrowUp` (also ArrowDown,
//! Escape, Enter, Tab; `key:Shift+Enter` holds Shift), `type:text` (typed into the focused field; no `;`), `wait:ms` (between steps: a real
//! pause, e.g. for a live to arrive before clicking its keys; last: how
//! long to hold before capturing, default 500, e.g. to grab another window).
//!
//! Screenshot runs skip the single-instance lock and the saved session, so
//! they never interfere with a running copy of the app.

use egui::{Context, Event, PointerButton, Pos2, ViewportCommand};
use std::path::PathBuf;

pub struct Shot {
    path: PathBuf,
    frames: u32,
    started: std::time::Instant,
    requested: bool,
    /// Commands that open the view, sent in order once signed in.
    select: Vec<dissonance_core::Cmd>,
    /// `DISSONANCE_POINTER` input, one entry per frame (or a pause),
    /// played after settling.
    pointer: Vec<Step>,
    /// A `wait:` between steps holds the next one until then.
    paused_until: Option<std::time::Instant>,
    /// Frame the last pointer step was played on.
    pointer_done: Option<(u32, std::time::Instant)>,
    /// Hold between the last input and the capture (`wait:ms`).
    linger: std::time::Duration,
}

/// One `DISSONANCE_POINTER` step: a frame's events, or a pause.
enum Step {
    Events(Vec<Event>),
    Pause(std::time::Duration),
}

/// Parses `DISSONANCE_POINTER` (see the module docs) into per-frame events
/// (and pauses) and the hold before capturing.
fn parse_pointer(v: &str) -> (Vec<Step>, std::time::Duration) {
    let mut linger = std::time::Duration::from_millis(500);
    let button = |pos: Pos2, button: PointerButton, pressed: bool| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Default::default(),
    };
    let mut frames: Vec<Vec<Event>> = Vec::new();
    let mut pauses: Vec<(usize, std::time::Duration)> = Vec::new();
    for step in v.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let Some((kind, args)) = step.split_once(':') else {
            eprintln!("DISSONANCE_POINTER: bad step {step:?}");
            continue;
        };
        // `type:text`: typed into whatever field has the focus.
        if kind == "type" {
            frames.push(vec![Event::Text(args.to_string())]);
            continue;
        }
        // `key:ArrowUp` (also ArrowDown, Escape, Enter): pressed and released. `Shift+` holds Shift.
        if kind == "key" {
            let (shift, name) = match args.trim().strip_prefix("Shift+") {
                Some(name) => (true, name),
                None => (false, args.trim()),
            };
            let key = match name {
                "ArrowUp" => Some(egui::Key::ArrowUp),
                "ArrowDown" => Some(egui::Key::ArrowDown),
                "Escape" => Some(egui::Key::Escape),
                "Enter" => Some(egui::Key::Enter),
                "Tab" => Some(egui::Key::Tab),
                _ => None,
            };
            match key {
                Some(key) => {
                    for pressed in [true, false] {
                        frames.push(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers { shift, ..Default::default() } }]);
                    }
                }
                None => eprintln!("DISSONANCE_POINTER: bad key {args:?}"),
            }
            continue;
        }
        let n: Vec<f32> = args.split(',').filter_map(|a| a.trim().parse().ok()).collect();
        match (kind, n.as_slice()) {
            ("move", [x, y]) => frames.push(vec![Event::PointerMoved(Pos2::new(*x, *y))]),
            // `scroll:x,y,dy`: the wheel over x,y; a positive dy moves the content down (up the list).
            ("scroll", [x, y, dy]) => {
                frames.push(vec![Event::PointerMoved(Pos2::new(*x, *y))]);
                frames.push(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, *dy), modifiers: Default::default() }]);
            }
            ("wait", [ms]) => pauses.push((frames.len(), std::time::Duration::from_millis(*ms as u64))),
            ("click" | "rclick", [x, y]) => {
                let p = Pos2::new(*x, *y);
                let b = if kind == "click" { PointerButton::Primary } else { PointerButton::Secondary };
                frames.push(vec![Event::PointerMoved(p)]);
                frames.push(vec![button(p, b, true)]);
                frames.push(vec![button(p, b, false)]);
            }
            ("drag", [x1, y1, x2, y2]) => {
                let (a, b) = (Pos2::new(*x1, *y1), Pos2::new(*x2, *y2));
                frames.push(vec![Event::PointerMoved(a)]);
                frames.push(vec![button(a, PointerButton::Primary, true)]);
                for i in 1..=10 {
                    frames.push(vec![Event::PointerMoved(a.lerp(b, i as f32 / 10.0))]);
                }
                frames.push(vec![button(b, PointerButton::Primary, false)]);
            }
            _ => eprintln!("DISSONANCE_POINTER: bad step {step:?}"),
        }
    }
    // A trailing wait is the hold before capturing; the others pause.
    if let Some(&(_, d)) = pauses.last().filter(|(at, _)| *at == frames.len()) {
        linger = d;
        pauses.pop();
    }
    let mut steps = Vec::new();
    for (i, f) in frames.into_iter().enumerate() {
        steps.extend(pauses.iter().filter(|(at, _)| *at == i).map(|(_, d)| Step::Pause(*d)));
        steps.push(Step::Events(f));
    }
    (steps, linger)
}

/// How long to render before capturing (fonts, layout and animations
/// settle). Wall time, not frames: frames can be sub-millisecond. Signed-in
/// captures wait longer (WS connect, first data, avatars).
fn settle_time() -> std::time::Duration {
    let default = if std::env::var_os("DISSONANCE_SCREENSHOT_TOKEN").is_some() { 6000 } else { 1000 };
    // `DISSONANCE_SCREENSHOT_SETTLE_MS` overrides it (calls take longer).
    let ms = std::env::var("DISSONANCE_SCREENSHOT_SETTLE_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default);
    std::time::Duration::from_millis(ms)
}

impl Shot {
    pub fn from_env() -> Option<Self> {
        let path = std::env::var_os("DISSONANCE_SCREENSHOT")?;
        let select = std::env::var("DISSONANCE_SCREEN").ok().map(|v| parse_screen(&v)).unwrap_or_default();
        let (pointer, linger) = std::env::var("DISSONANCE_POINTER")
            .map(|v| parse_pointer(&v))
            .unwrap_or_else(|_| (Vec::new(), std::time::Duration::ZERO));
        Some(Self {
            path: path.into(),
            frames: 0,
            started: std::time::Instant::now(),
            requested: false,
            select,
            pointer,
            paused_until: None,
            pointer_done: None,
            linger,
        })
    }

    /// Plays the next `DISSONANCE_POINTER` step once the view has settled
    /// (from `raw_input_hook`, before the frame runs).
    pub fn inject(&mut self, raw: &mut egui::RawInput) {
        if self.pointer.is_empty() || self.frames < 30 || self.started.elapsed() < settle_time() {
            return;
        }
        if self.paused_until.is_some_and(|until| std::time::Instant::now() < until) {
            return;
        }
        self.paused_until = None;
        match self.pointer.remove(0) {
            Step::Pause(d) => {
                self.paused_until = Some(std::time::Instant::now() + d);
                return;
            }
            Step::Events(events) => raw.events.extend(events),
        }
        if self.pointer.is_empty() {
            self.pointer_done = Some((self.frames, std::time::Instant::now()));
        }
    }

    /// The next view command, once the store has what it needs.
    pub fn take_select(&mut self, store: &dissonance_core::Store) -> Option<dissonance_core::Cmd> {
        use dissonance_core::Cmd;
        let ready = match self.select.first()? {
            Cmd::SelectServer { .. } => !store.servers().is_empty(),
            Cmd::SelectDm { .. } => !store.dms().is_empty(),
            // Joining needs the server (channel names, permissions) loaded.
            Cmd::VoiceJoin { channel_id } => store.channel_title(channel_id).is_some(),
            Cmd::LoadInvites { server_id } | Cmd::LoadRoles { server_id } | Cmd::LoadMemberOverview { server_id, .. } => {
                store.server_detail(server_id).is_some()
            }
            // Share once the room is up; draw once the preview tile exists.
            Cmd::VoiceScreenShare { .. } | Cmd::VoiceCamera { .. } => store.voice_session().is_some_and(|s| !s.connecting),
            Cmd::VoiceDraw { .. } => store.video.tiles().iter().any(|t| t.id == "local:screen"),
            Cmd::LoadProfile { .. } | Cmd::LoadPoll { .. } => store.me().is_some(),
            _ => true,
        };
        if !ready {
            return None;
        }
        let mut cmd = self.select.remove(0);
        if let Cmd::VoiceScreenShare { source } = &mut cmd {
            *source = dissonance_core::media::list_share_sources()
                .into_iter()
                .find(|s| s.kind == dissonance_core::media::ShareKind::Screen);
        }
        Some(cmd)
    }

    pub fn active() -> bool {
        std::env::var_os("DISSONANCE_SCREENSHOT").is_some()
    }

    /// Call once per frame (after painting).
    pub fn tick(&mut self, ctx: &Context) {
        self.frames += 1;
        // `DISSONANCE_SCREENSHOT_IDLE=1` (with `DISSONANCE_PERF=1`): don't drive frames, only
        // wake twice a second to capture, so the frames counted are the app's own (how idle
        // it really is). Otherwise every frame, so the view settles fast.
        if idle_measure() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        } else {
            ctx.request_repaint();
        }
        // With pointer input, capture a few frames and the hold (half a
        // second by default) after it was played: menus open, the selection
        // is painted, hover fades finish.
        let input_done = self.pointer.is_empty()
            && self.pointer_done.is_none_or(|(f, at)| self.frames >= f + 10 && at.elapsed() >= self.linger);
        if !self.requested && input_done && self.frames >= 30 && self.started.elapsed() >= settle_time() {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            self.requested = true;
        }
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            match image::RgbaImage::from_raw(w as u32, h as u32, bytes)
                .map(|buf| buf.save(&self.path))
            {
                Some(Ok(())) => eprintln!("screenshot saved to {}", self.path.display()),
                Some(Err(e)) => eprintln!("screenshot failed: {e}"),
                None => eprintln!("screenshot failed: bad buffer"),
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

fn parse_screen(v: &str) -> Vec<dissonance_core::Cmd> {
    use dissonance_core::Cmd;
    if let Some(rest) = v.strip_prefix("server:") {
        let (server, channel) = match rest.split_once('/') {
            Some((s, c)) => (s, Some(c.to_string())),
            None => (rest, None),
        };
        return vec![Cmd::SelectServer { server_id: server.to_string(), channel_id: channel }];
    }
    // `soundboard-play:<server>/<voice channel>/<sound id>`: join, then play
    // that sound to the call (the UI sends it once connected).
    if let Some(rest) = v.strip_prefix("soundboard-play:") {
        let mut parts = rest.split('/');
        if let (Some(server), Some(channel)) = (parts.next(), parts.next()) {
            return vec![
                Cmd::SelectServer { server_id: server.to_string(), channel_id: None },
                Cmd::VoiceJoin { channel_id: channel.to_string() },
            ];
        }
    }
    // `soundboard:` / `add-sound:` join like `call:`; the UI opens the rest.
    if let Some(rest) = v
        .strip_prefix("soundboard:")
        .or_else(|| v.strip_prefix("soundboard-sidebar:"))
        .or_else(|| v.strip_prefix("add-sound:"))
    {
        if let Some((server, channel)) = rest.split_once('/') {
            return vec![
                Cmd::SelectServer { server_id: server.to_string(), channel_id: None },
                Cmd::VoiceJoin { channel_id: channel.to_string() },
            ];
        }
    }
    // `moderator:<server>/<user>[:messages]`: server settings → members, then
    // that member's moderator view (and their messages).
    if let Some(rest) = v.strip_prefix("moderator:") {
        let rest = rest.trim_end_matches(":messages");
        if let Some((server, user)) = rest.split_once('/') {
            return vec![
                Cmd::SelectServer { server_id: server.to_string(), channel_id: None },
                Cmd::LoadRoles { server_id: server.to_string() },
                Cmd::LoadMemberOverview { server_id: server.to_string(), user_id: user.to_string() },
            ];
        }
    }
    // `live:` joins like `call:` but stays on the chat (the floating live).
    if let Some(rest) = v.strip_prefix("call:").or_else(|| v.strip_prefix("live:")) {
        if let Some((server, channel)) = rest.split_once('/') {
            return vec![
                Cmd::SelectServer { server_id: server.to_string(), channel_id: None },
                Cmd::VoiceJoin { channel_id: channel.to_string() },
            ];
        }
    }
    // `camera:` joins like `call:` with the default camera on (testing the
    // capture quality needs a real signed-in call).
    if let Some(rest) = v.strip_prefix("camera:") {
        if let Some((server, channel)) = rest.split_once('/') {
            return vec![
                Cmd::SelectServer { server_id: server.to_string(), channel_id: None },
                Cmd::VoiceJoin { channel_id: channel.to_string() },
                Cmd::VoiceCamera { enabled: true, device: None },
            ];
        }
    }
    // Like `call:`, then share the first screen and draw a demo stroke on it
    // (`VoiceScreenShare { source: None }` is filled in when it's sent).
    // `share-options:` is the same share with the stream menu opened.
    if let Some(rest) = v.strip_prefix("share:").or_else(|| v.strip_prefix("share-options:")) {
        if let Some((server, channel)) = rest.split_once('/') {
            let demo = crate::app::demo_stroke();
            return vec![
                Cmd::SelectServer { server_id: server.to_string(), channel_id: None },
                Cmd::VoiceJoin { channel_id: channel.to_string() },
                Cmd::VoiceScreenShare { source: None },
                Cmd::VoiceDraw { target: String::new(), stroke: demo },
            ];
        }
    }
    if let Some(rest) = v.strip_prefix("server-settings:") {
        let id = rest.split(':').next().unwrap_or("").to_string();
        return vec![Cmd::SelectServer { server_id: id.clone(), channel_id: None }, Cmd::LoadRoles { server_id: id }];
    }
    if let Some(id) = v.strip_prefix("poll:") {
        return vec![Cmd::LoadPoll { poll_id: id.to_string() }];
    }
    if let Some(id) = v.strip_prefix("poll-create:") {
        let _ = id;
        return Vec::new();
    }
    if let Some(id) = v.strip_prefix("profile:") {
        return vec![Cmd::LoadProfile { user_id: id.to_string() }];
    }
    if let Some(id) = v.strip_prefix("invite:") {
        return vec![
            Cmd::SelectServer { server_id: id.to_string(), channel_id: None },
            Cmd::LoadInvites { server_id: id.to_string() },
        ];
    }
    v.strip_prefix("dm:")
        .map(|id| vec![Cmd::SelectDm { conversation_id: id.to_string() }])
        .unwrap_or_default()
}

/// `DISSONANCE_SCREENSHOT_IDLE`: measuring idle cost (see `Shot::tick`).
fn idle_measure() -> bool {
    std::env::var_os("DISSONANCE_SCREENSHOT_IDLE").is_some()
}
