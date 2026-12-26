//! Who a device is, and what the server says about it.
//!
//! In MLS a device states its own identity (a basic credential). Nothing in the protocol
//! ties that statement to an account, so the apps compare it with the server's device
//! list: [`Directory`] is that list, [`Review`] is the comparison (docs/e2ee.md §6, §11).

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use crate::error::{Error, Result};

/// One device of one person: the account id and the device id the server gave it, and, for
/// someone whose home is another instance than the conversation's hub, that instance's domain
/// (docs/federation.md 9.3). Without a domain an identity means "of the hub's instance", which
/// is every identity of a conversation that never left one instance.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Identity {
    pub user: String,
    pub device: String,
    pub domain: Option<String>,
}

const MAX_PART: usize = 64;
const MAX_DOMAIN: usize = 253;

fn valid_part(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= MAX_PART
        && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// An instance's domain as the federation names it: lowercase host labels, and a port when
/// it is not the default (`localhost:4001` in development).
fn valid_domain(domain: &str) -> bool {
    let (host, port) = match domain.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (domain, None),
    };
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    !domain.is_empty()
        && domain.len() <= MAX_DOMAIN
        && port_ok
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

impl Identity {
    /// `user` and `device` are ids (UUIDs in practice): 1 to 64 of `A-Z a-z 0-9 - _ .`.
    pub fn new(user: &str, device: &str) -> Result<Self> {
        if valid_part(user) && valid_part(device) {
            Ok(Self { user: user.to_string(), device: device.to_string(), domain: None })
        } else {
            Err(Error::BadIdentity(format!("{}/{}", clip(user), clip(device))))
        }
    }

    /// Someone whose home is `domain`, in a conversation hosted by another instance.
    pub fn remote(user: &str, domain: &str, device: &str) -> Result<Self> {
        if valid_part(user) && valid_part(device) && valid_domain(domain) {
            Ok(Self { user: user.to_string(), device: device.to_string(), domain: Some(domain.to_string()) })
        } else {
            Err(Error::BadIdentity(format!("{}@{}/{}", clip(user), clip(domain), clip(device))))
        }
    }

    /// From the bytes of a credential: `user/device`, or `user@domain/device`.
    pub fn from_credential(bytes: &[u8]) -> Result<Self> {
        let bad = || Error::BadIdentity(clip(&String::from_utf8_lossy(bytes)));
        let text = std::str::from_utf8(bytes).map_err(|_| bad())?;
        let (person, device) = text.split_once('/').ok_or_else(bad)?;
        match person.split_once('@') {
            None => Self::new(person, device),
            Some((user, domain)) => Self::remote(user, domain, device),
        }
        .map_err(|_| bad())
    }

    /// The bytes that go in the credential.
    pub fn to_credential(&self) -> Vec<u8> {
        self.to_string().into_bytes()
    }

    /// Who the device belongs to, as the conversation names its people: the account id, or
    /// `user@domain` for someone of another instance than the hub.
    pub fn person(&self) -> String {
        match &self.domain {
            None => self.user.clone(),
            Some(domain) => format!("{}@{}", self.user, domain),
        }
    }
}

impl fmt::Display for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.person(), self.device)
    }
}

/// What someone else sent, cut short for an error text.
fn clip(text: &str) -> String {
    text.chars().take(80).collect()
}

/// A device in a group: who it says it is, and the key it signs with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub identity: Identity,
    pub signature_key: Vec<u8>,
}

/// The server's list of active devices and their public signing keys, for the people the
/// app asked about. A device whose session was revoked is simply not in it.
#[derive(Debug, Clone, Default)]
pub struct Directory {
    keys: HashMap<Identity, Vec<u8>>,
}

impl Directory {
    pub fn new(devices: impl IntoIterator<Item = Member>) -> Self {
        Self { keys: devices.into_iter().map(|m| (m.identity, m.signature_key)).collect() }
    }

    /// The signing key the server has for this device, if it lists it.
    pub fn key_of(&self, identity: &Identity) -> Option<&[u8]> {
        self.keys.get(identity).map(Vec::as_slice)
    }

    /// Whether the server lists this device with exactly this key.
    pub fn vouches_for(&self, member: &Member) -> bool {
        self.key_of(&member.identity) == Some(member.signature_key.as_slice())
    }

    pub(crate) fn devices(&self) -> impl Iterator<Item = &Identity> {
        self.keys.keys()
    }
}

/// Why a device in a group is not one the server vouches for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Its person is not in the conversation.
    NotInConversation,
    /// The server does not list this device (revoked, signed out, or never registered).
    NotListed,
    /// The server lists this device with another signing key. Nothing honest does this.
    KeyMismatch,
}

/// A group compared with the server's device list (`Device::review`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Review {
    /// Devices in the group that should not be there, and why. A revoked device shows up
    /// as `NotListed` until someone commits its removal; the other two deserve a warning.
    pub unexpected: Vec<(Member, Problem)>,
    /// Devices of the conversation's people that the server lists and the group lacks:
    /// a new device that has not joined yet.
    pub missing: Vec<Identity>,
}

impl Review {
    /// Nothing to remove, nothing to add, nothing to warn about.
    pub fn is_clean(&self) -> bool {
        self.unexpected.is_empty() && self.missing.is_empty()
    }
}

pub(crate) fn review(members: &[Member], directory: &Directory, users: &[&str]) -> Review {
    let users: BTreeSet<&str> = users.iter().copied().collect();
    let mut unexpected = Vec::new();
    for member in members {
        let problem = if !users.contains(member.identity.person().as_str()) {
            Some(Problem::NotInConversation)
        } else {
            match directory.key_of(&member.identity) {
                None => Some(Problem::NotListed),
                Some(key) if key != member.signature_key.as_slice() => Some(Problem::KeyMismatch),
                Some(_) => None,
            }
        };
        if let Some(problem) = problem {
            unexpected.push((member.clone(), problem));
        }
    }
    let present: BTreeSet<&Identity> = members.iter().map(|m| &m.identity).collect();
    let mut missing: Vec<Identity> = directory
        .devices()
        .filter(|d| users.contains(d.person().as_str()) && !present.contains(d))
        .cloned()
        .collect();
    missing.sort();
    Review { unexpected, missing }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(user: &str, device: &str, key: u8) -> Member {
        Member { identity: Identity::new(user, device).unwrap(), signature_key: vec![key; 32] }
    }

    #[test]
    fn an_identity_is_two_ids() {
        let id = Identity::new("3f0c9a1e-user", "dev_1.a").unwrap();
        assert_eq!(id.to_string(), "3f0c9a1e-user/dev_1.a");
        assert_eq!(Identity::from_credential(&id.to_credential()).unwrap(), id);
        for bad in ["", "ana", "/pc", "ana/", "ana/pc/extra", "ana pc/x", "aná/pc", "a/b\n"] {
            assert!(Identity::from_credential(bad.as_bytes()).is_err(), "{bad:?}");
        }
        assert!(Identity::new(&"a".repeat(65), "pc").is_err());
        assert!(Identity::from_credential(&[0xff, b'/', b'a']).is_err());
    }

    #[test]
    fn someone_of_another_instance_carries_its_domain() {
        let id = Identity::remote("3f0c9a1e-user", "b.example", "dev_1").unwrap();
        assert_eq!(id.to_string(), "3f0c9a1e-user@b.example/dev_1");
        assert_eq!(id.person(), "3f0c9a1e-user@b.example");
        assert_eq!(Identity::from_credential(&id.to_credential()).unwrap(), id);
        let dev = Identity::from_credential(b"ana@localhost:4001/pc").unwrap();
        assert_eq!((dev.user.as_str(), dev.domain.as_deref(), dev.device.as_str()), ("ana", Some("localhost:4001"), "pc"));
        // The same account and device with and without a domain are two different people.
        assert_ne!(Identity::new("ana", "pc").unwrap(), Identity::remote("ana", "b.example", "pc").unwrap());
        for bad in ["ana@/pc", "@b.example/pc", "ana@B.example/pc", "ana@b..example/pc", "ana@-b.example/pc", "ana@b.example:/pc", "ana@b.example:123456/pc", "ana@b@c/pc", "ana@b example/pc", "ana@b.example/pc/x"] {
            assert!(Identity::from_credential(bad.as_bytes()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_review_tells_people_of_other_instances_apart() {
        let remote = |user: &str, device: &str, key: u8| Member { identity: Identity::remote(user, "b.example", device).unwrap(), signature_key: vec![key; 32] };
        let directory = Directory::new([member("ana", "pc", 1), remote("bruno", "pc", 2), remote("bruno", "phone", 3)]);
        // The hub's ana, and bruno of b.example; a device claiming to be the hub's own bruno is not him.
        let group = [member("ana", "pc", 1), remote("bruno", "pc", 2), member("bruno", "pc", 2)];
        let review = review(&group, &directory, &["ana", "bruno@b.example"]);
        assert_eq!(review.unexpected, [(member("bruno", "pc", 2), Problem::NotInConversation)]);
        assert_eq!(review.missing, [Identity::remote("bruno", "b.example", "phone").unwrap()]);
    }

    #[test]
    fn a_review_says_who_to_remove_who_to_add_and_who_to_warn_about() {
        let directory = Directory::new([
            member("ana", "pc", 1),
            member("ana", "laptop", 2),
            member("bruno", "pc", 3),
            member("bruno", "phone", 9),
            // Someone the app asked about for another conversation.
            member("carla", "pc", 4),
        ]);
        let group = [
            member("ana", "pc", 1),
            member("bruno", "pc", 3),
            member("bruno", "old", 5),   // revoked
            member("bruno", "phone", 6), // another key than the server's
            member("dani", "pc", 7),     // not in this conversation
        ];
        let review = review(&group, &directory, &["ana", "bruno"]);
        assert_eq!(
            review.unexpected,
            [
                (member("bruno", "old", 5), Problem::NotListed),
                (member("bruno", "phone", 6), Problem::KeyMismatch),
                (member("dani", "pc", 7), Problem::NotInConversation),
            ]
        );
        assert_eq!(review.missing, [Identity::new("ana", "laptop").unwrap()]);
        assert!(!review.is_clean());

        let clean = super::review(&group[..2], &Directory::new(group[..2].to_vec()), &["ana", "bruno"]);
        assert!(clean.is_clean());
    }
}
