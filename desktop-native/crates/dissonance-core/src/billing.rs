//! Paying for a server's seats (docs/hosting-plans.md), as the server tells it
//! (`GET /api/servers/:id/billing`): what is on sale, who pays, and how many seats a
//! purchase needs. The payment itself happens on the payment provider's page, in the
//! browser; this app sends the payer there and asks the server to confirm it afterwards.
//!
//! Only an instance that charges for hosting has any of this. The web's twin is
//! `frontend/src/lib/billing.ts`.

use serde::Deserialize;

/// One seat's price for a cycle.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    /// `"monthly"` or `"yearly"`.
    pub cycle: String,
    pub currency: String,
    /// One seat, per cycle, in the currency's smallest unit.
    pub amount_cents: u64,
}

/// Seats somebody pays for on a server.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    #[serde(default)]
    pub payer_name: Option<String>,
    /// I am the one who pays it.
    #[serde(default)]
    pub mine: bool,
    #[serde(default)]
    pub seats: u64,
    #[serde(default)]
    pub cycle: String,
    #[serde(default)]
    pub currency: String,
    /// The seats times the price of one, as charged each cycle.
    #[serde(default)]
    pub amount_cents: u64,
    /// `"pending"` (a checkout not paid yet), `"active"`, `"cancelled"` or `"ended"`.
    #[serde(default)]
    pub status: String,
    /// Whether its seats count for the server now.
    #[serde(default)]
    pub counts: bool,
    /// Paid by someone other than the server's owner (docs/hosting-plans.md, section 5).
    #[serde(default)]
    pub supporter: bool,
    #[serde(default)]
    pub paid_until: Option<String>,
}

/// What a subscription's date means (`billing.paidUntil` / `billing.seatsUntil`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    /// It renews then.
    Renews,
    /// Cancelled: its seats last until then.
    SeatsLast,
}

impl Subscription {
    /// An unpaid checkout: nobody's seats yet.
    pub fn pending(&self) -> bool {
        self.status == "pending"
    }

    /// Only whoever pays can stop it, and only while it renews.
    pub fn can_cancel(&self) -> bool {
        self.mine && self.status == "active"
    }

    /// The date to show beside it, and what it means; `None` when there is none to show.
    pub fn until(&self) -> Option<(Until, &str)> {
        let date = self.paid_until.as_deref()?;
        match self.status.as_str() {
            "active" => Some((Until::Renews, date)),
            // A cancelled one still has seats until the end of what was paid.
            "cancelled" if self.counts => Some((Until::SeatsLast, date)),
            _ => None,
        }
    }
}

/// What is on sale for a server and who pays for its seats.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Billing {
    /// The instance can take a payment now.
    #[serde(default)]
    pub selling: bool,
    /// Payments here are a rehearsal (the provider's test mode): no real money.
    #[serde(default)]
    pub test_mode: bool,
    /// Where the instance publishes the terms of its hosting plans, if it does.
    #[serde(default)]
    pub terms_url: Option<String>,
    /// I may buy seats for this server.
    #[serde(default)]
    pub can_buy: bool,
    /// I can't yet for one reason only: the server is not paid, and only its owner makes it so.
    #[serde(default)]
    pub owner_starts: bool,
    #[serde(default)]
    pub prices: Vec<Price>,
    /// The seats this server has paid for now.
    #[serde(default)]
    pub seats: u64,
    /// The seats a paid server lacks for its members: while any, it is limited as a free one.
    #[serde(default)]
    pub seats_short: u64,
    /// The fewest a new purchase may have: a seat for every member not covered yet.
    #[serde(default)]
    pub min_seats: u64,
    #[serde(default)]
    pub max_seats: u64,
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
}

impl Billing {
    /// Who pays for seats, without the checkouts that were not paid.
    pub fn paying(&self) -> impl Iterator<Item = &Subscription> {
        self.subscriptions.iter().filter(|s| !s.pending())
    }

    pub fn price(&self, cycle: &str) -> Option<&Price> {
        self.prices.iter().find(|p| p.cycle == cycle)
    }

    pub fn subscription(&self, id: &str) -> Option<&Subscription> {
        self.subscriptions.iter().find(|s| s.id == id)
    }

    /// The instance's terms, when it publishes them at a web address (nothing else is
    /// ever opened as a link).
    pub fn terms_link(&self) -> Option<&str> {
        let url = self.terms_url.as_deref()?.trim();
        let lower = url.to_ascii_lowercase();
        (lower.starts_with("https://") || lower.starts_with("http://")).then_some(url)
    }

    /// The seats I pay for on this server that count now, and until when they are paid at
    /// least (the soonest date of my subscriptions). `None` when I pay for none.
    pub fn my_seats(&self) -> Option<(u64, Option<&str>)> {
        let mine: Vec<&Subscription> = self.subscriptions.iter().filter(|s| s.mine && s.counts).collect();
        if mine.is_empty() {
            return None;
        }
        // The server writes every date the same way (UTC, ISO 8601): they sort as text.
        let until = mine.iter().filter_map(|s| s.paid_until.as_deref()).min();
        Some((mine.iter().map(|s| s.seats).sum(), until))
    }
}

/// A purchase that was started: the provider's page to pay on, and the checkout.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Checkout {
    pub url: String,
    pub subscription: Subscription,
}

/// What a seats field holds, when it is a whole number the server accepts.
pub fn seats_typed(text: &str, min: u64, max: u64) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok().filter(|n| (min..=max).contains(n))
}

/// "R$ 14,70" / "R$14.70" / "14,70 R$": an amount in cents, close to how the language
/// (`lang`: the app's language code) writes money, as the web's `Intl.NumberFormat` does.
pub fn format_money(cents: u64, currency: &str, lang: &str) -> String {
    // (thousands, decimal, the symbol's place)
    #[derive(PartialEq)]
    enum Place {
        Before,
        BeforeSpaced,
        After,
    }
    let (thousands, decimal, place) = match lang {
        "pt-BR" => ('.', ',', Place::BeforeSpaced),
        "es" | "de" => ('.', ',', Place::After),
        "ru" => ('\u{a0}', ',', Place::After),
        _ => (',', '.', Place::Before),
    };
    let symbol = match currency.to_ascii_uppercase().as_str() {
        "BRL" => "R$".to_string(),
        "USD" if lang == "en" => "$".to_string(),
        "USD" => "US$".to_string(),
        "EUR" => "€".to_string(),
        other => other.to_string(),
    };

    let whole = (cents / 100).to_string();
    let mut number = String::with_capacity(whole.len() + whole.len() / 3 + 3);
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            number.push(thousands);
        }
        number.push(c);
    }
    number.push(decimal);
    number.push_str(&format!("{:02}", cents % 100));

    // A code instead of a symbol ("CHF") always stands apart from the number.
    let code = symbol.chars().all(|c| c.is_ascii_alphabetic());
    match place {
        Place::After => format!("{number}\u{a0}{symbol}"),
        Place::BeforeSpaced => format!("{symbol}\u{a0}{number}"),
        Place::Before if code => format!("{symbol}\u{a0}{number}"),
        Place::Before => format!("{symbol}{number}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn billing() -> Billing {
        serde_json::from_value(json!({
            "selling": true,
            "canBuy": true,
            "prices": [
                {"cycle": "monthly", "currency": "BRL", "amountCents": 490},
                {"cycle": "yearly", "currency": "BRL", "amountCents": 3990}
            ],
            "seats": 25,
            "minSeats": 3,
            "maxSeats": 5000,
            "subscriptions": [
                {"id": "s1", "payerId": "u1", "payerName": "Ana", "mine": true, "seats": 25, "cycle": "monthly",
                 "currency": "BRL", "amountCents": 12250, "status": "active", "counts": true,
                 "paidUntil": "2026-12-21T12:00:00Z", "cancelledAt": null},
                {"id": "s2", "payerId": null, "payerName": null, "mine": false, "seats": 5, "cycle": "yearly",
                 "currency": "BRL", "amountCents": 19950, "status": "cancelled", "counts": true,
                 "paidUntil": "2027-01-10T12:00:00Z", "cancelledAt": "2026-11-20T12:00:00Z"},
                {"id": "s3", "payerId": "u1", "payerName": "Ana", "mine": true, "seats": 4, "cycle": "monthly",
                 "currency": "BRL", "amountCents": 1960, "status": "pending", "counts": false,
                 "paidUntil": null, "cancelledAt": null},
                {"id": "s4", "payerId": "u2", "payerName": "Bruno", "mine": false, "seats": 2, "cycle": "monthly",
                 "currency": "BRL", "amountCents": 980, "status": "ended", "counts": false,
                 "paidUntil": "2026-10-01T12:00:00Z", "cancelledAt": "2026-09-20T12:00:00Z"}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn reads_what_the_server_sends() {
        let b = billing();
        assert!(b.selling && b.can_buy);
        assert_eq!((b.seats, b.min_seats, b.max_seats), (25, 3, 5000));
        assert_eq!(b.price("yearly").map(|p| p.amount_cents), Some(3990));
        assert_eq!(b.price("weekly"), None);
        assert_eq!(b.subscription("s2").and_then(|s| s.payer_name.clone()), None);
        // An answer with nothing in it is still an answer.
        let bare: Billing = serde_json::from_value(json!({})).unwrap();
        assert_eq!(bare, Billing::default());
    }

    #[test]
    fn an_unpaid_checkout_is_nobodys_seats() {
        let b = billing();
        assert_eq!(b.paying().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s1", "s2", "s4"]);
        assert!(b.subscription("s3").unwrap().pending());
    }

    #[test]
    fn only_the_payer_cancels_and_only_while_it_renews() {
        let b = billing();
        let can = |id: &str| b.subscription(id).unwrap().can_cancel();
        assert!(can("s1"));
        // Somebody else's, mine but not paid, and one that ended.
        assert!(!can("s2") && !can("s3") && !can("s4"));
        let mut cancelled = b.subscription("s1").unwrap().clone();
        cancelled.status = "cancelled".into();
        assert!(!cancelled.can_cancel());
    }

    #[test]
    fn the_date_says_a_renewal_or_how_long_the_seats_last() {
        let b = billing();
        let until = |id: &str| b.subscription(id).unwrap().until();
        assert_eq!(until("s1"), Some((Until::Renews, "2026-12-21T12:00:00Z")));
        assert_eq!(until("s2"), Some((Until::SeatsLast, "2027-01-10T12:00:00Z")));
        assert_eq!(until("s3"), None);
        // Ended: its date is the past.
        assert_eq!(until("s4"), None);
    }

    #[test]
    fn a_subscription_says_whether_a_supporter_pays_it() {
        let b: Billing = serde_json::from_value(json!({
            "subscriptions": [
                {"id": "a", "mine": false, "seats": 5, "status": "active", "counts": true, "supporter": false},
                {"id": "b", "mine": true, "seats": 2, "status": "active", "counts": true, "supporter": true}
            ]
        }))
        .unwrap();
        assert!(!b.subscription("a").unwrap().supporter);
        assert!(b.subscription("b").unwrap().supporter);
        // An older server says nothing: nobody is marked.
        assert!(billing().subscriptions.iter().all(|s| !s.supporter));
    }

    #[test]
    fn the_seats_i_pay_for_are_the_ones_that_count_with_the_soonest_date() {
        // Mine: s1 (active, 25, Dec 21) and s3 (not paid). s2 and s4 are other people's.
        assert_eq!(billing().my_seats(), Some((25, Some("2026-12-21T12:00:00Z"))));

        let mut b = billing();
        b.subscriptions[1].mine = true; // cancelled, with paid time left: 5 seats until Jan 10
        assert_eq!(b.my_seats(), Some((30, Some("2026-12-21T12:00:00Z"))));
        b.subscriptions[0].mine = false;
        assert_eq!(b.my_seats(), Some((5, Some("2027-01-10T12:00:00Z"))));

        // One that ended, or was never paid, is no seat of mine.
        b.subscriptions[1].mine = false;
        b.subscriptions[3].mine = true;
        assert_eq!(b.my_seats(), None);
        assert_eq!(Billing::default().my_seats(), None);
    }

    #[test]
    fn the_terms_are_a_link_only_at_a_web_address() {
        let with = |url: serde_json::Value| -> Billing { serde_json::from_value(json!({"termsUrl": url, "testMode": true})).unwrap() };
        assert_eq!(with(json!("https://exemplo.com/termos")).terms_link(), Some("https://exemplo.com/termos"));
        assert_eq!(with(json!(" http://localhost:5173/termos ")).terms_link(), Some("http://localhost:5173/termos"));
        for not in [json!("javascript:alert(1)"), json!("exemplo.com/termos"), json!(""), json!(null)] {
            assert_eq!(with(not).terms_link(), None);
        }
        // A rehearsal is said by the server; an older one says nothing of either.
        assert!(with(json!(null)).test_mode);
        assert!(!billing().test_mode);
        assert_eq!(billing().terms_link(), None);
    }

    #[test]
    fn a_started_purchase_has_the_page_to_pay_on() {
        let c: Checkout = serde_json::from_value(json!({
            "url": "https://pay.example/bill_1",
            "subscription": {"id": "s9", "mine": true, "seats": 4, "cycle": "monthly", "currency": "BRL",
                             "amountCents": 1960, "status": "pending", "counts": false}
        }))
        .unwrap();
        assert_eq!(c.url, "https://pay.example/bill_1");
        assert!(c.subscription.pending());
    }

    #[test]
    fn the_seats_field_takes_whole_numbers_the_server_accepts() {
        assert_eq!(seats_typed("25", 3, 5000), Some(25));
        assert_eq!(seats_typed(" 3 ", 3, 5000), Some(3));
        assert_eq!(seats_typed("5000", 3, 5000), Some(5000));
        for bad in ["", " ", "2", "5001", "2.5", "2,5", "-4", "+4", "abc", "1e3", "99999999999999999999999"] {
            assert_eq!(seats_typed(bad, 3, 5000), None, "{bad:?}");
        }
    }

    #[test]
    fn money_as_the_language_writes_it() {
        assert_eq!(format_money(1470, "BRL", "pt-BR"), "R$\u{a0}14,70");
        assert_eq!(format_money(1470, "BRL", "en"), "R$14.70");
        assert_eq!(format_money(1470, "BRL", "de"), "14,70\u{a0}R$");
        assert_eq!(format_money(1470, "BRL", "ja"), "R$14.70");
        assert_eq!(format_money(490, "BRL", "pt-BR"), "R$\u{a0}4,90");
        assert_eq!(format_money(5, "BRL", "pt-BR"), "R$\u{a0}0,05");
        assert_eq!(format_money(0, "USD", "en"), "$0.00");
        assert_eq!(format_money(290, "USD", "pt-BR"), "US$\u{a0}2,90");
        // Thousands apart.
        assert_eq!(format_money(1_995_000, "BRL", "pt-BR"), "R$\u{a0}19.950,00");
        assert_eq!(format_money(123_456_789, "USD", "en"), "$1,234,567.89");
        assert_eq!(format_money(123_456_789, "BRL", "ru"), "1\u{a0}234\u{a0}567,89\u{a0}R$");
        // A currency with no symbol here shows its code.
        assert_eq!(format_money(1470, "chf", "en"), "CHF\u{a0}14.70");
    }

    #[test]
    fn says_when_the_owner_starts_and_when_seats_are_short() {
        let told: Billing =
            serde_json::from_value(json!({"selling": true, "canBuy": false, "ownerStarts": true, "seats": 1, "seatsShort": 3})).unwrap();
        assert!(told.owner_starts);
        assert_eq!(told.seats_short, 3);
        // A server from before says neither: nothing is missing, and the old note stays.
        let before = billing();
        assert!(!before.owner_starts);
        assert_eq!(before.seats_short, 0);
    }
}
