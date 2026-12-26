//! The inbox (backend `Dissonance.Inbox`, web `lib/inbox.ts` and `stores/inboxStore.ts`):
//! mentions, replies, reminders that came due, calendar notices, friend requests and nudges,
//! kept on the server so every device shows the same list. `GET /api/inbox` loads a page;
//! `inbox_item` / `inbox_read` / `inbox_removed` on `user:<id>` keep it current. The rules the
//! panel needs (where an item leads, what the count does when something is read) live here,
//! so they are tested without a window.

use serde::Deserialize;

/// What an item says, by kind (the fields of the others stay empty):
/// - `mention` / `reply`: `server_*`, `channel_*`, `parent_channel_id`, `message_id`,
///   `author_*`, `preview`, `everyone`;
/// - `reminder`: `scope`, `server_id`, `channel_id`, `message_id`, `author_name`, `preview`;
/// - `calendar`: `notice`, `event_id`, `title`, `starts_at`, `server_name`, `by`, `by_id`;
/// - `friend_request` / `friend_accepted` / `nudge`: `from_*`, `friendship_id`;
/// - `billing`: `notice`, `server_id`, `server_name`, and `seats` and `name` for supporters.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InboxData {
    pub server_id: Option<String>,
    pub server_name: Option<String>,
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
    /// A thread's message: the text channel it hangs off.
    pub parent_channel_id: Option<String>,
    pub message_id: Option<String>,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    pub author_avatar: Option<String>,
    /// The message's start ("" for one with only attachments).
    pub preview: Option<String>,
    /// By @everyone/@here, not by name.
    pub everyone: bool,
    /// A reminder's chat: "channel" or "dm".
    pub scope: Option<String>,
    /// A calendar item: "added", "invited", "canceled", "tomorrow", "soon", "accepted",
    /// "refused", "back" or "declined".
    pub notice: Option<String>,
    pub event_id: Option<String>,
    pub title: Option<String>,
    pub starts_at: Option<String>,
    pub by: Option<String>,
    pub by_id: Option<String>,
    pub from_id: Option<String>,
    pub from_name: Option<String>,
    pub from_avatar: Option<String>,
    pub friendship_id: Option<String>,
    /// A billing notice about supporters: the seats (the server's now, or the ones kept).
    pub seats: Option<u64>,
    /// A billing notice about supporters: who paid, or still pays.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InboxItem {
    pub id: String,
    /// "mention", "reply", "reminder", "calendar", "friend_request", "friend_accepted", "nudge",
    /// "billing" (about a server's hosting plan; `data.notice` says what).
    pub kind: String,
    pub read: bool,
    pub created_at: String,
    pub data: InboxData,
}

/// `GET /api/inbox`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct InboxPage {
    pub items: Vec<InboxItem>,
    pub unread: u64,
}

/// Items per page (the web's `PAGE_SIZE`).
pub const PAGE_SIZE: usize = 30;

/// The panel's tabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InboxTab {
    #[default]
    All,
    /// Mentions and replies.
    Mentions,
}

impl InboxTab {
    /// The kinds it shows (`None`: all).
    pub fn kinds(self) -> Option<&'static [&'static str]> {
        match self {
            Self::All => None,
            Self::Mentions => Some(&["mention", "reply"]),
        }
    }

    fn fits(self, item: &InboxItem) -> bool {
        self.kinds().is_none_or(|k| k.contains(&item.kind.as_str()))
    }
}

/// Where a click on an item goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A server channel, at a message.
    Channel { server_id: String, channel_id: String, message_id: Option<String> },
    /// A thread, opened beside its channel, at a message.
    Thread { server_id: String, thread_id: String, message_id: Option<String> },
    Dm { conversation_id: String, message_id: Option<String> },
    Calendar { event_id: String },
    /// A server (a notice about its hosting plan).
    Server { server_id: String },
    /// Friends → pending requests.
    FriendRequests,
    /// Home (friends).
    Home,
}

impl InboxItem {
    pub fn target(&self) -> Target {
        let d = &self.data;
        let s = |v: &Option<String>| v.clone().unwrap_or_default();
        match self.kind.as_str() {
            "mention" | "reply" if d.parent_channel_id.is_some() => {
                Target::Thread { server_id: s(&d.server_id), thread_id: s(&d.channel_id), message_id: d.message_id.clone() }
            }
            "mention" | "reply" => Target::Channel { server_id: s(&d.server_id), channel_id: s(&d.channel_id), message_id: d.message_id.clone() },
            "reminder" if d.scope.as_deref() == Some("dm") || d.server_id.is_none() => {
                Target::Dm { conversation_id: s(&d.channel_id), message_id: d.message_id.clone() }
            }
            "reminder" => Target::Channel { server_id: s(&d.server_id), channel_id: s(&d.channel_id), message_id: d.message_id.clone() },
            "calendar" => Target::Calendar { event_id: s(&d.event_id) },
            "billing" => Target::Server { server_id: s(&d.server_id) },
            "friend_request" => Target::FriendRequests,
            _ => Target::Home,
        }
    }

    /// The person behind it, when there is one: (name, avatar url, id as the color seed).
    pub fn face(&self) -> Option<(&str, Option<&str>, &str)> {
        let d = &self.data;
        match self.kind.as_str() {
            "mention" | "reply" => Some((
                d.author_name.as_deref().unwrap_or("?"),
                d.author_avatar.as_deref(),
                d.author_id.as_deref().unwrap_or(&self.id),
            )),
            "friend_request" | "friend_accepted" | "nudge" => Some((
                d.from_name.as_deref().unwrap_or("?"),
                d.from_avatar.as_deref(),
                d.from_id.as_deref().unwrap_or(&self.id),
            )),
            _ => None,
        }
    }
}

/// My inbox as the panel shows it: one tab's items, and how many are unread in all.
#[derive(Debug, Clone, Default)]
pub struct Inbox {
    pub tab: InboxTab,
    pub items: Vec<InboxItem>,
    pub unread: u64,
    pub loaded: bool,
    pub loading: bool,
    pub failed: bool,
    /// More past the last item.
    pub has_more: bool,
}

impl Inbox {
    /// A page came for `tab`: the first one replaces the list, a later one (`more`) goes after
    /// it. A page for a tab no longer shown is dropped.
    pub fn set_page(&mut self, tab: InboxTab, page: InboxPage, more: bool) {
        if tab != self.tab {
            return;
        }
        self.has_more = page.items.len() >= PAGE_SIZE;
        if more {
            let known: std::collections::HashSet<String> = self.items.iter().map(|i| i.id.clone()).collect();
            self.items.extend(page.items.into_iter().filter(|i| !known.contains(&i.id)));
        } else {
            self.items = page.items;
        }
        self.unread = page.unread;
        self.loaded = true;
        self.loading = false;
        self.failed = false;
    }

    /// `inbox_item`: on top (when the tab shows its kind); counts when unread.
    pub fn add(&mut self, item: InboxItem) {
        if self.items.iter().any(|i| i.id == item.id) {
            return;
        }
        if !item.read {
            self.unread += 1;
        }
        if self.tab.fits(&item) {
            self.items.insert(0, item);
        }
    }

    /// `inbox_read`, or my own marking (`ids: None` = all). The server only sends ids that
    /// were unread there: those not loaded here count too, those already read here (by me, a
    /// moment ago) don't, so the echo of my own marking changes nothing.
    pub fn apply_read(&mut self, ids: Option<&[String]>) {
        let Some(ids) = ids else {
            self.items.iter_mut().for_each(|i| i.read = true);
            self.unread = 0;
            return;
        };
        let mut newly = 0;
        for id in ids {
            match self.items.iter_mut().find(|i| &i.id == id) {
                Some(i) if i.read => {}
                Some(i) => {
                    i.read = true;
                    newly += 1;
                }
                None => newly += 1,
            }
        }
        self.unread = self.unread.saturating_sub(newly);
    }

    /// `inbox_removed`, or my own removing.
    pub fn apply_removed(&mut self, ids: &[String]) {
        let unread_gone = self.items.iter().filter(|i| ids.contains(&i.id) && !i.read).count() as u64;
        self.items.retain(|i| !ids.contains(&i.id));
        self.unread = self.unread.saturating_sub(unread_gone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: &str, read: bool) -> InboxItem {
        InboxItem { id: id.into(), kind: kind.into(), read, created_at: "2026-11-19T10:00:00Z".into(), data: InboxData::default() }
    }

    #[test]
    fn a_notice_about_a_plan_goes_to_its_server() {
        let page: InboxPage = serde_json::from_str(
            r#"{"items":[{"id":"9","kind":"billing","read":false,"createdAt":"2026-11-21T10:00:00Z",
                "data":{"notice":"trial_ending","serverId":"s1","serverName":"Casa","endsAt":"2026-11-24T22:00:00Z"}}],"unread":1}"#,
        )
        .unwrap();
        let notice = &page.items[0];
        assert_eq!(notice.data.notice.as_deref(), Some("trial_ending"));
        assert_eq!(notice.data.server_name.as_deref(), Some("Casa"));
        assert_eq!(notice.target(), Target::Server { server_id: "s1".into() });
        assert!(notice.face().is_none());
    }

    #[test]
    fn a_notice_about_supporters_says_who_pays_and_how_many_seats() {
        let page: InboxPage = serde_json::from_str(
            r#"{"items":[{"id":"9","kind":"billing","read":false,"createdAt":"2026-11-21T10:00:00Z",
                "data":{"notice":"seats_kept","serverId":"s1","serverName":"Casa","seats":2,"name":"Ana","endsAt":"2030-01-15T12:00:00Z"}},
               {"id":"8","kind":"billing","read":false,"createdAt":"2026-11-21T10:00:00Z",
                "data":{"notice":"supporter_ended","serverId":"s1","serverName":"Casa","seats":3,"name":null}}],"unread":2}"#,
        )
        .unwrap();
        assert_eq!((page.items[0].data.seats, page.items[0].data.name.as_deref()), (Some(2), Some("Ana")));
        // Someone whose account is gone has no name.
        assert_eq!((page.items[1].data.seats, page.items[1].data.name.as_deref()), (Some(3), None));
        assert_eq!(page.items[1].target(), Target::Server { server_id: "s1".into() });
    }

    #[test]
    fn parses_the_server_shape() {
        let page: InboxPage = serde_json::from_str(
            r#"{"items":[{"id":"1","kind":"mention","read":false,"createdAt":"2026-11-19T10:00:00.123456Z",
               "data":{"serverId":"s","channelId":"c","channelName":"geral","messageId":"m","authorName":"Ana",
                       "authorAvatar":null,"preview":"oi","everyone":true,"parentChannelId":null}},
              {"id":"2","kind":"calendar","read":true,"createdAt":"2026-11-19T10:00:00Z",
               "data":{"notice":"invited","eventId":"e","title":"Raid","startsAt":"2026-11-20T21:00:00Z","by":"Ana","byId":"u"}}],
              "unread":4}"#,
        )
        .unwrap();
        assert_eq!(page.unread, 4);
        assert_eq!(page.items[0].data.channel_name.as_deref(), Some("geral"));
        assert!(page.items[0].data.everyone);
        assert_eq!(page.items[1].data.notice.as_deref(), Some("invited"));
    }

    #[test]
    fn where_items_lead() {
        let mut m = item("1", "mention", false);
        m.data = InboxData { server_id: Some("s".into()), channel_id: Some("t".into()), parent_channel_id: Some("c".into()), message_id: Some("m".into()), ..Default::default() };
        assert_eq!(m.target(), Target::Thread { server_id: "s".into(), thread_id: "t".into(), message_id: Some("m".into()) });
        m.data.parent_channel_id = None;
        assert_eq!(m.target(), Target::Channel { server_id: "s".into(), channel_id: "t".into(), message_id: Some("m".into()) });

        let mut r = item("2", "reminder", false);
        r.data = InboxData { scope: Some("dm".into()), channel_id: Some("conv".into()), message_id: Some("m".into()), ..Default::default() };
        assert_eq!(r.target(), Target::Dm { conversation_id: "conv".into(), message_id: Some("m".into()) });

        let mut c = item("3", "calendar", false);
        c.data.event_id = Some("e".into());
        assert_eq!(c.target(), Target::Calendar { event_id: "e".into() });
        assert_eq!(item("4", "friend_request", false).target(), Target::FriendRequests);
        assert_eq!(item("5", "nudge", false).target(), Target::Home);
        assert!(item("5", "nudge", false).face().is_some());
        assert!(c.face().is_none());
    }

    #[test]
    fn counts_follow_new_read_and_removed() {
        let mut inbox = Inbox::default();
        inbox.set_page(InboxTab::All, InboxPage { items: vec![item("a", "nudge", false), item("b", "nudge", false)], unread: 5 }, false);
        assert!(inbox.loaded && !inbox.has_more);

        inbox.add(item("c", "mention", false));
        inbox.add(item("c", "mention", false));
        assert_eq!((inbox.items.len(), inbox.unread), (3, 6));

        // Mine, then the server's echo plus one read elsewhere that isn't loaded here.
        inbox.apply_read(Some(&["a".to_string()]));
        inbox.apply_read(Some(&["a".to_string(), "elsewhere".to_string()]));
        assert_eq!(inbox.unread, 4);

        inbox.apply_removed(&["b".to_string(), "a".to_string()]);
        assert_eq!((inbox.items.len(), inbox.unread), (1, 3));

        inbox.apply_read(None);
        assert_eq!(inbox.unread, 0);
        assert!(inbox.items.iter().all(|i| i.read));
    }

    #[test]
    fn a_tab_keeps_its_own_kinds() {
        let mut inbox = Inbox { tab: InboxTab::Mentions, ..Default::default() };
        inbox.add(item("a", "nudge", false));
        inbox.add(item("b", "reply", false));
        assert_eq!(inbox.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert_eq!(inbox.unread, 2);

        // A page for a tab no longer shown is dropped.
        inbox.set_page(InboxTab::All, InboxPage { items: vec![item("z", "nudge", false)], unread: 9 }, false);
        assert_eq!(inbox.unread, 2);

        let page = InboxPage { items: (0..PAGE_SIZE).map(|n| item(&n.to_string(), "mention", true)).collect(), unread: 2 };
        inbox.set_page(InboxTab::Mentions, page, false);
        assert!(inbox.has_more);
    }
}
