//! The app's translations: the web client's catalogs
//! (`frontend/src/i18n/catalog/<area>.json`, `key → {language → text}`,
//! `{name}` placeholders), baked in by `build.rs`. A missing text falls
//! back to English, then Portuguese (the original language), then the key
//! itself, so a half-translated screen still reads.
//!
//! The language is the user's choice (Settings → Language, kept in
//! `config.appearance.language`); `None` follows the system's.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// `(code, own name, English name)`, in the picker's order.
pub const LANGUAGES: [(&str, &str, &str); 9] = [
    ("pt-BR", "Português (Brasil)", "Portuguese"),
    ("en", "English", "English"),
    ("es", "Español", "Spanish"),
    ("de", "Deutsch", "German"),
    ("zh-CN", "中文（简体）", "Chinese (Simplified)"),
    ("ru", "Русский", "Russian"),
    ("ja", "日本語", "Japanese"),
    ("ko", "한국어", "Korean"),
    ("hi", "हिन्दी", "Hindi"),
];

type Catalog = HashMap<&'static str, &'static str>;

mod files {
    include!(concat!(env!("OUT_DIR"), "/i18n_catalogs.rs"));
}

/// One area's file: key → language → text.
type AreaFile = HashMap<String, HashMap<String, String>>;

fn parse(area: &str, json: &str) -> AreaFile {
    serde_json::from_str(json).unwrap_or_else(|e| panic!("i18n catalog {area}: {e}"))
}

/// Language → key → text, from every area's file.
fn catalogs() -> &'static HashMap<&'static str, Catalog> {
    static CATALOGS: OnceLock<HashMap<&'static str, Catalog>> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        let mut all: HashMap<&'static str, Catalog> = LANGUAGES.iter().map(|(code, _, _)| (*code, Catalog::new())).collect();
        for (area, json) in files::CATALOGS {
            for (key, texts) in parse(area, json) {
                // Leaked once: the catalogs live as long as the app.
                let key: &'static str = Box::leak(key.into_boxed_str());
                for (code, text) in texts {
                    let Some((code, catalog)) = all.iter_mut().find(|(c, _)| **c == code) else { continue };
                    let text = if *code == "hi" { devanagari_display(&text) } else { text };
                    catalog.insert(key, Box::leak(text.into_boxed_str()));
                }
            }
        }
        all
    })
}

static CURRENT: RwLock<&'static str> = RwLock::new("en");

/// The language the UI is in now.
pub fn current() -> &'static str {
    *CURRENT.read().expect("i18n lock")
}

/// Switches the UI's language (unknown codes fall back to English).
pub fn set_language(code: &str) {
    let code = matching(code).unwrap_or("en");
    *CURRENT.write().expect("i18n lock") = code;
}

/// The text for `key` in the current language.
pub fn t(key: &'static str) -> &'static str {
    let all = catalogs();
    [current(), "en", "pt-BR"].into_iter().find_map(|code| all.get(code).and_then(|c| c.get(key)).copied()).unwrap_or(key)
}

/// The text for a key built at run time, if the catalogs have it.
pub fn lookup(key: &str) -> Option<&'static str> {
    let all = catalogs();
    [current(), "en", "pt-BR"].into_iter().find_map(|code| all.get(code).and_then(|c| c.get(key)).copied())
}

/// [`t`] with `{name}` placeholders filled.
pub fn tf(key: &'static str, args: &[(&str, &str)]) -> String {
    let mut s = t(key).to_string();
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

/// [`tf`] for a key known only at run time (the core's messages): `None`
/// when no catalog has it.
pub fn text(key: &str, args: &[(&str, &str)]) -> Option<String> {
    let mut s = lookup(key)?.to_string();
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    Some(s)
}

/// The server's error messages (sent in English, also as codes) and their
/// catalog keys — the same table as the web's `lib/apiErrors.ts`.
const SERVER_ERRORS: &[(&str, &str)] = &[
    ("insufficient permissions", "apiError.noPermission"),
    ("not allowed", "apiError.notAllowed"),
    ("not found", "apiError.notFound"),
    ("not a member", "apiError.notMember"),
    ("you are not a member of this server", "apiError.notMember"),
    ("not a member of this conversation", "apiError.notInConversation"),
    ("user not found", "apiError.userNotFound"),
    ("server not found", "apiError.serverNotFound"),
    ("channel not found", "apiError.channelNotFound"),
    ("default_channel", "apiError.defaultChannel"),
    ("role_hierarchy", "apiError.roleHierarchy"),
    ("default_role", "apiError.defaultRole"),
    ("everyone_moderation", "apiError.everyoneModeration"),
    ("role not found", "apiError.roleNotFound"),
    ("invalid_order", "apiError.invalidOrder"),
    ("invalid_welcome_channel", "apiError.invalidWelcomeChannel"),
    ("conversation not found", "apiError.conversationNotFound"),
    ("channel is not a voice channel", "apiError.notVoiceChannel"),
    ("channel does not accept messages", "apiError.noMessages"),
    ("you do not have permission to join voice in this channel", "apiError.noVoicePermission"),
    ("invite not found", "apiError.inviteNotFound"),
    ("invite expired or exhausted", "apiError.inviteExpired"),
    ("code is required", "apiError.inviteCodeRequired"),
    ("already a member", "apiError.alreadyMember"),
    ("banned", "apiError.banned"),
    // Per-user limits and slow mode (429); socket and send refusals carry the
    // wait and get their own notice (`CoreEvent::Limited`).
    ("rate_limited", "apiError.rateLimited"),
    ("slowmode", "apiError.slowmode"),
    ("timed_out", "apiError.timedOut"),
    ("invalid_duration", "apiError.invalidDuration"),
    ("ban not found", "apiError.banNotFound"),
    ("sound_limit", "apiError.soundLimit"),
    ("invalid_sound", "apiError.invalidSound"),
    ("sound not found", "apiError.soundNotFound"),
    ("member_hierarchy", "apiError.memberHierarchy"),
    ("cannot_moderate_self", "apiError.cannotModerateSelf"),
    ("member not found", "apiError.memberNotFound"),
    ("member_not_in_voice", "apiError.memberNotInVoice"),
    ("member_cannot_connect", "apiError.memberCannotConnect"),
    ("voice_unavailable", "apiError.voiceUnavailable"),
    ("could not remove member", "apiError.removeMemberFailed"),
    ("could not join server", "apiError.joinServerFailed"),
    ("could not delete server", "apiError.deleteServerFailed"),
    ("only the owner can delete the server", "apiError.ownerOnlyDelete"),
    ("only the owner can transfer the server", "apiError.ownerOnlyTransfer"),
    ("new owner is not a member", "apiError.newOwnerNotMember"),
    ("new owner is suspended", "apiError.newOwnerSuspended"),
    ("new owner is a guest", "apiError.newOwnerGuest"),
    // Conversations across instances (docs/federation.md section 9).
    ("remote", "apiError.federationRemote"),
    ("unreachable", "apiError.federationUnreachable"),
    ("dm_conflict", "apiError.dmConflict"),
    ("group_not_encrypted", "apiError.groupNotEncrypted"),
    ("already the owner", "apiError.alreadyOwner"),
    // Paying for a server's seats (docs/hosting-plans.md).
    ("payment_provider_unavailable", "apiError.paymentProviderUnavailable"),
    ("invalid_seats", "apiError.invalidSeats"),
    ("billing_unavailable", "apiError.billingUnavailable"),
    ("legacy_server", "apiError.legacyServer"),
    ("owner_starts", "apiError.ownerStarts"),
    ("subscription_not_active", "apiError.subscriptionNotActive"),
    ("could not transfer the server", "apiError.transferFailed"),
    ("owner cannot leave; transfer ownership first", "apiError.ownerCannotLeave"),
    ("validation failed", "apiError.validationFailed"),
    ("target user or email is required", "apiError.targetRequired"),
    ("you cannot friend yourself", "apiError.friendSelf"),
    ("you are already friends with this user", "apiError.alreadyFriends"),
    ("already friends", "apiError.alreadyFriends"),
    ("friend request already sent", "apiError.requestAlreadySent"),
    ("unable to send friend request", "apiError.requestFailed"),
    ("friend request not found", "apiError.friendRequestNotFound"),
    ("request not found", "apiError.requestNotFound"),
    ("friendship not found", "apiError.friendshipNotFound"),
    ("cannot accept this request", "apiError.cannotAccept"),
    ("cannot decline this request", "apiError.cannotDecline"),
    ("cannot create conversation with yourself", "apiError.dmSelf"),
    ("only friends can be nudged", "apiError.nudgeFriendsOnly"),
    ("unsupported file type", "apiError.unsupportedFile"),
    ("missing file parameter", "apiError.noFile"),
    ("file exceeds maximum upload size", "apiError.fileTooBig"),
    ("failed to upload file", "apiError.uploadFailed"),
    ("upload failed", "apiError.uploadFailed"),
    ("email is required", "apiError.emailRequired"),
    ("invalid email address", "apiError.invalidEmail"),
    ("failed to promote user", "apiError.promoteFailed"),
    ("platform_hierarchy", "apiError.platformHierarchy"),
    ("platform_self", "apiError.platformSelf"),
    ("platform_two_factor", "apiError.platformTwoFactor"),
    ("invalid role", "apiError.invalidRole"),
    ("account suspended", "apiError.accountSuspended"),
    ("could not suspend the account", "apiError.suspendFailed"),
    ("oauth provider not configured", "apiError.oauthNotConfigured"),
    ("invalid activity", "apiError.invalidActivity"),
    ("not_friends", "apiError.notFriends"),
    ("network error", "apiError.network"),
    ("too many attempts for this account — try again in a few minutes", "apiError.tooManyAttempts"),
    ("too many attempts — wait a minute and try again", "apiError.tooManyAttempts"),
    ("wrong username or password", "apiError.wrongCredentials"),
    ("this link is invalid or has expired", "apiError.linkInvalid"),
    ("that code is not right", "apiError.codeInvalid"),
    ("wrong password", "apiError.wrongPassword"),
    ("start the setup again", "apiError.twoFactorRestart"),
    ("two-factor is already on", "apiError.twoFactorOn"),
    ("two-factor is off", "apiError.twoFactorOff"),
    ("that code has expired — sign in again to get a new one", "apiError.codeExpired"),
    ("could not send the sign-in code — try again in a moment", "apiError.codeMailFailed"),
    ("has invalid format", "apiError.invalidEmail"),
    ("does not match confirmation", "landing.form.passwordMismatch"),
    ("username and password are required", "apiError.credentialsRequired"),
    ("this server isn't accepting new accounts", "apiError.registrationClosed"),
    ("an invite code is required to join this server", "apiError.inviteRequired"),
    ("that invite code doesn't exist", "apiError.accountInviteInvalid"),
    ("that invite code has expired or was already used", "apiError.accountInviteUsed"),
    ("the first account needs the setup code from the server log", "apiError.setupCodeRequired"),
    ("that setup code isn't right", "apiError.setupCodeInvalid"),
    ("check the highlighted fields", "apiError.checkFields"),
    ("has already been taken", "apiError.fieldTaken"),
    ("use 3–32 letters, digits, _ or .", "start.usernameRule"),
    ("should be at least 10 character(s)", "start.passwordRule"),
];

/// A server error message in the UI's language, or `None` when unknown.
pub fn server_error(message: &str) -> Option<String> {
    let message = message.trim().to_lowercase();
    SERVER_ERRORS.iter().find(|(m, _)| *m == message).and_then(|(_, key)| lookup(key)).map(str::to_string)
}

/// Lets the core (which has no catalog) show its messages in this language.
pub fn install_core_translator() {
    dissonance_core::text::install(dissonance_core::text::Translator { text, server_error });
}

/// The CLDR plural form of `n` in `code` (integers): what the web's
/// i18next picks with `Intl.PluralRules`.
fn plural_form(code: &str, n: i64) -> &'static str {
    let n = n.unsigned_abs();
    match code {
        "zh-CN" | "ja" | "ko" => "other",
        "ru" => match (n % 10, n % 100) {
            (1, r) if r != 11 => "one",
            (2..=4, r) if !(12..=14).contains(&r) => "few",
            _ => "many",
        },
        // Portuguese (Brazil) and Hindi count 0 as singular too.
        "pt-BR" | "hi" if n <= 1 => "one",
        _ if n == 1 => "one",
        _ => "other",
    }
}

/// A counted text: `key_one`, `key_few`… by the language's plural rules
/// (`key_zero` first for 0, when there is one), with `{count}` = `n` and
/// the other placeholders filled.
pub fn tn(key: &str, n: i64, args: &[(&str, &str)]) -> String {
    let all = catalogs();
    let text = [current(), "en", "pt-BR"].into_iter().find_map(|code| {
        let catalog = all.get(code)?;
        let forms = [(n == 0).then_some("zero"), Some(plural_form(code, n)), Some("other")];
        forms.into_iter().flatten().find_map(|form| catalog.get(format!("{key}_{form}").as_str()).copied())
    });
    let mut s = text.unwrap_or(key).replace("{count}", &n.to_string());
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

/// The chrono locale of the current language (month and day names).
fn chrono_locale() -> chrono::Locale {
    match current() {
        "pt-BR" => chrono::Locale::pt_BR,
        "es" => chrono::Locale::es_ES,
        "de" => chrono::Locale::de_DE,
        "zh-CN" => chrono::Locale::zh_CN,
        "ru" => chrono::Locale::ru_RU,
        "ja" => chrono::Locale::ja_JP,
        "ko" => chrono::Locale::ko_KR,
        "hi" => chrono::Locale::hi_IN,
        _ => chrono::Locale::en_US,
    }
}

/// How [`date`] writes a day.
#[derive(Clone, Copy)]
pub enum DateStyle {
    /// "6 de nov. de 2026" / "Nov 6, 2026".
    Medium,
    /// "6 de novembro de 2026" / "November 6, 2026".
    Long,
    /// "nov. de 2026" / "Nov 2026".
    MonthYear,
    /// "novembro de 2026" / "November 2026".
    MonthYearLong,
    /// "sábado, 31 de outubro" / "Saturday, October 31" (no year).
    DayMonth,
    /// "31/10/2026" / "10/31/2026".
    Numeric,
    /// "31/10" / "10/31".
    DayMonthNumeric,
    /// "sábado" / "Saturday".
    Weekday,
    /// "sáb." / "Sat".
    WeekdayShort,
}

/// A date in the current language's words and order.
pub fn date<Tz: chrono::TimeZone>(when: &chrono::DateTime<Tz>, style: DateStyle) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let pattern = t(match style {
        DateStyle::Medium => "date.medium",
        DateStyle::Long => "date.long",
        DateStyle::MonthYear => "date.monthYear",
        DateStyle::MonthYearLong => "date.monthYearLong",
        DateStyle::DayMonth => "date.dayMonth",
        DateStyle::Numeric => "date.numeric",
        DateStyle::DayMonthNumeric => "date.dayMonthNumeric",
        DateStyle::Weekday => "%A",
        DateStyle::WeekdayShort => "%a",
    });
    when.format_localized(pattern, chrono_locale()).to_string()
}

/// Compact time since `t` ("now", "5m", "3d", "2 mo", "1 yr"), like the
/// web's `timeAgo`.
pub fn time_ago<Tz: chrono::TimeZone>(when: &chrono::DateTime<Tz>) -> String {
    let secs = (chrono::Utc::now() - when.with_timezone(&chrono::Utc)).num_seconds().max(0);
    let n = |unit: i64| (secs / unit).to_string();
    match secs {
        0..=59 => t("time.now").to_string(),
        60..=3_599 => tf("time.minutes", &[("n", &n(60))]),
        3_600..=86_399 => tf("time.hours", &[("n", &n(3_600))]),
        86_400..=2_591_999 => tf("time.days", &[("n", &n(86_400))]),
        2_592_000..=31_535_999 => tn("time.months", secs / 2_592_000, &[]),
        _ => tn("time.years", secs / 31_536_000, &[]),
    }
}

/// The supported language closest to a locale tag ("pt-PT" → pt-BR,
/// "zh-Hant-TW" → zh-CN, "en_US.UTF-8" → en), or `None`.
pub fn matching(tag: &str) -> Option<&'static str> {
    let tag = tag.split('.').next().unwrap_or(tag).replace('_', "-").to_lowercase();
    if let Some((code, _, _)) = LANGUAGES.iter().find(|(c, _, _)| c.to_lowercase() == tag) {
        return Some(code);
    }
    let base = tag.split('-').next().unwrap_or("");
    LANGUAGES.iter().find(|(c, _, _)| c.to_lowercase().split('-').next() == Some(base)).map(|(c, _, _)| *c)
}

/// egui draws text without OpenType shaping, so Devanagari's vowel sign ि
/// (stored after its consonant cluster, drawn before it) showed after the
/// letter: "सिस्टम" read as "सस्टिम". This moves each ि in front of its
/// cluster (consonant, nukta, consonants joined by virama), the shaper step
/// that matters most for legibility. Conjuncts still show their virama (्).
pub fn devanagari_display(s: &str) -> String {
    let consonant = |c: char| matches!(c, '\u{0915}'..='\u{0939}' | '\u{0958}'..='\u{095F}');
    const NUKTA: char = '\u{093C}';
    const VIRAMA: char = '\u{094D}';
    const I_SIGN: char = '\u{093F}';
    let mut out: Vec<char> = Vec::with_capacity(s.len());
    for c in s.chars() {
        if c != I_SIGN {
            out.push(c);
            continue;
        }
        // Walk back over the cluster the sign belongs to.
        let mut i = out.len();
        let mut start = i;
        let base = |out: &[char], i: usize| -> Option<usize> {
            let j = if i > 0 && out[i - 1] == NUKTA { i - 1 } else { i };
            (j > 0 && consonant(out[j - 1])).then(|| j - 1)
        };
        if let Some(j) = base(&out, i) {
            i = j;
            start = j;
            while i > 0 && out[i - 1] == VIRAMA {
                match base(&out, i - 1) {
                    Some(j) => {
                        i = j;
                        start = j;
                    }
                    None => break,
                }
            }
        }
        out.insert(start, I_SIGN);
    }
    out.into_iter().collect()
}

/// The language "system" means: the first supported of the OS's, else English.
pub fn system_language() -> &'static str {
    sys_locale::get_locales().find_map(|l| matching(&l)).unwrap_or("en")
}

/// The language to show for a saved choice (`None` = the system's).
pub fn resolve(choice: Option<&str>) -> &'static str {
    choice.and_then(matching).unwrap_or_else(system_language)
}

/// Own name of a language code.
pub fn name_of(code: &str) -> &'static str {
    LANGUAGES.iter().find(|(c, _, _)| *c == code).map_or("English", |(_, n, _)| n)
}

/// Tests that switch the (global) language, or read text in one, take turns.
#[cfg(test)]
pub(crate) static TEST_LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    use super::TEST_LANGUAGE as LANGUAGE;

    #[test]
    fn locale_tags_match_the_closest_language() {
        assert_eq!(matching("pt-BR"), Some("pt-BR"));
        assert_eq!(matching("pt_PT"), Some("pt-BR"));
        assert_eq!(matching("en_US.UTF-8"), Some("en"));
        assert_eq!(matching("zh-Hant-TW"), Some("zh-CN"));
        assert_eq!(matching("ko-KR"), Some("ko"));
        assert_eq!(matching("fr-FR"), None);
    }

    #[test]
    fn every_key_has_every_language_with_the_same_placeholders() {
        let placeholders = |s: &str| {
            let mut v: Vec<String> = s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string())).collect();
            v.sort();
            v
        };
        // Plural keys need the forms each language uses (see `plural_form`);
        // `_zero` is optional.
        let forms = |code: &str| match code {
            "zh-CN" | "ja" | "ko" => &["other"][..],
            "ru" => &["one", "few", "many", "other"][..],
            _ => &["one", "other"][..],
        };
        let suffix = |key: &str| ["zero", "one", "few", "many", "other"].into_iter().find(|f| key.ends_with(&format!("_{f}")));
        let mut seen = std::collections::HashSet::new();
        for (area, json) in files::CATALOGS {
            let file = parse(area, json);
            for (key, texts) in &file {
                assert!(seen.insert(key.clone()), "{key} is in two catalogs");
                let form = suffix(key);
                let base_text = match form {
                    Some(f) => &file[&format!("{}_other", key.strip_suffix(&format!("_{f}")).unwrap())]["pt-BR"],
                    None => &texts["pt-BR"],
                };
                let base = placeholders(base_text);
                for (code, _, _) in LANGUAGES {
                    let needed = form.is_none_or(|f| forms(code).contains(&f));
                    match texts.get(code).filter(|t| !t.is_empty()) {
                        Some(text) => assert_eq!(placeholders(text), base, "{area}: {key} in {code}"),
                        None => assert!(!needed, "{area}: {key} has no {code}"),
                    }
                }
                if let Some(f) = form {
                    let stem = key.strip_suffix(&format!("_{f}")).unwrap();
                    for (code, _, _) in LANGUAGES {
                        for need in forms(code) {
                            assert!(file.get(&format!("{stem}_{need}")).is_some_and(|t| t.contains_key(code)), "{area}: {stem}_{need} has no {code}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn plural_forms_follow_each_language() {
        let _turn = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        set_language("pt-BR");
        assert_eq!([0, 1, 2].map(|n| tn("serverSettings.membersCount", n, &[])), ["0 membros", "1 membro", "2 membros"]);
        set_language("ru");
        assert_eq!([1, 3, 5, 21].map(|n| tn("serverSettings.membersCount", n, &[])), ["1 участник", "3 участника", "5 участников", "21 участник"]);
        set_language("ja");
        assert_eq!(tn("serverSettings.membersCount", 3, &[]), "3 人");
        set_language("en");
    }

    #[test]
    fn devanagari_i_sign_goes_before_its_cluster() {
        assert_eq!(devanagari_display("सिस्टम"), "िसस्टम");
        assert_eq!(devanagari_display("हिन्दी"), "िहन्दी");
        assert_eq!(devanagari_display("स्टि"), "िस्ट");
        assert_eq!(devanagari_display("भाषा"), "भाषा");
    }

    #[test]
    fn lookup_falls_back_and_fills_placeholders() {
        let _turn = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        set_language("ja");
        assert_eq!(t("settings.tabs.language"), "言語");
        assert_eq!(t("no.such.key"), "no.such.key");
        set_language("en");
        assert_eq!(tf("language.systemHint", &[("device", "system"), ("name", "English")]), "Follows your system's language — now: English");
    }

    #[test]
    fn server_errors_and_core_messages_follow_the_language() {
        let _turn = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        install_core_translator();
        set_language("pt-BR");
        assert_eq!(server_error("Insufficient Permissions").as_deref(), Some("Você não tem permissão para isso"));
        assert_eq!(server_error("something new"), None);
        assert_eq!(
            dissonance_core::text::tr("core.loadRolesFailed", "couldn't load roles: {error}", &[("error", "x")]),
            "não foi possível carregar os cargos: x"
        );
        // A refusal from the server reads in the UI's language too.
        let refused = dissonance_core::api::ApiError::Status(serde_json::json!({ "error": "role_hierarchy" }), 403);
        assert!(refused.to_string().starts_with("Você só pode mexer em cargos"));
        assert_eq!(server_error("everyone_moderation").as_deref(), Some("O @everyone não pode ter permissões de moderação"));
        set_language("en");
        assert_eq!(server_error("not_friends").as_deref(), Some("You need to be friends to talk"));
        assert_eq!(server_error("banned").as_deref(), Some("You've been banned from this server"));
    }
}
