//! The situations of `docs/e2ee.md`, between devices in one process. Each test plays the
//! server too: it hands the bytes one device produced to the others, in an order.

use std::collections::HashMap;

use dissonance_e2ee::{
    inspect, Device, Directory, Envelope, Error, Identity, Incoming, Kind, Member, Problem, PADDING,
};

const CONV: &str = "3f0c9a1e-7b2d-4e5f-8a90-1b2c3d4e5f60:0";

fn id(user: &str, device: &str) -> Identity {
    Identity::new(user, device).unwrap()
}

fn device(user: &str, name: &str) -> Device {
    Device::create(id(user, name)).unwrap()
}

/// The server's device list, holding exactly these devices.
fn listing(devices: &[&Device]) -> Directory {
    Directory::new(devices.iter().map(|d| Member { identity: d.identity().clone(), signature_key: d.signature_key() }))
}

/// `creator` starts the conversation with `others` in it; everyone ends in epoch 1.
fn start(creator: &mut Device, others: &mut [&mut Device]) {
    let directory = listing(&others.iter().map(|d| &**d).collect::<Vec<_>>());
    creator.create_group(CONV).unwrap();
    let packages: Vec<Vec<u8>> = others.iter_mut().map(|d| d.key_packages(1).unwrap().remove(0)).collect();
    let added = creator.add(CONV, &packages, &directory).unwrap();
    assert_eq!(added.epoch, 0);
    creator.confirm_commit(CONV).unwrap();
    let welcome = added.welcome.unwrap();
    for other in others.iter_mut() {
        assert_eq!(other.join(&welcome).unwrap(), CONV);
    }
}

fn say(device: &mut Device, text: &str) -> Vec<u8> {
    device.encrypt(CONV, &Envelope::text(text)).unwrap()
}

/// The sender and text of a message `device` receives.
fn hear(device: &mut Device, bytes: &[u8]) -> (String, String) {
    match device.process(CONV, bytes).unwrap() {
        Incoming::Message { from, envelope: Envelope::Text { text, .. } } => (from.to_string(), text),
        other => panic!("expected a text message, got {other:?}"),
    }
}

fn names(device: &Device) -> Vec<String> {
    device.members(CONV).unwrap().iter().map(|m| m.identity.to_string()).collect()
}

// -- conversations ------------------------------------------------------------------------

#[test]
fn a_dm_between_two_people_with_two_devices_each() {
    let (mut ana_pc, mut ana_phone) = (device("ana", "pc"), device("ana", "phone"));
    let (mut bruno_pc, mut bruno_phone) = (device("bruno", "pc"), device("bruno", "phone"));
    start(&mut ana_pc, &mut [&mut ana_phone, &mut bruno_pc, &mut bruno_phone]);

    for d in [&ana_pc, &ana_phone, &bruno_pc, &bruno_phone] {
        assert_eq!(names(d), ["ana/pc", "ana/phone", "bruno/pc", "bruno/phone"]);
        assert_eq!(d.epoch(CONV).unwrap(), 1);
        assert_eq!(d.groups(), [CONV]);
    }

    // Ana writes on the PC: her phone and both of Bruno's devices read it.
    let sent = say(&mut ana_pc, "até as 9 ☕");
    for d in [&mut ana_phone, &mut bruno_pc, &mut bruno_phone] {
        assert_eq!(hear(d, &sent), ("ana/pc".into(), "até as 9 ☕".into()));
    }
    // The server relays it back to the sender too. A device cannot decrypt its own
    // message (it keeps the text it sent), and is told so instead of failing.
    assert_eq!(ana_pc.process(CONV, &sent).unwrap(), Incoming::Own);

    let reply = say(&mut bruno_phone, "ok");
    for d in [&mut ana_pc, &mut ana_phone, &mut bruno_pc] {
        assert_eq!(hear(d, &reply), ("bruno/phone".into(), "ok".into()));
    }
}

#[test]
fn edits_and_files_travel_like_any_message() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);

    let edit = Envelope::Edit { target: "0b5c8f2e-6a1d-4c3b-9e7f-112233445566".into(), text: "até as 10".into() };
    let sent = ana.encrypt(CONV, &edit).unwrap();
    assert_eq!(bruno.process(CONV, &sent).unwrap(), Incoming::Message { from: id("ana", "pc"), envelope: edit });

    // What breaks the envelope's rules is not sent at all.
    assert!(matches!(ana.encrypt(CONV, &Envelope::text("  ")), Err(Error::Envelope(_))));
}

#[test]
fn a_message_decrypts_once() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);
    let message = say(&mut ana, "once");
    assert_eq!(hear(&mut bruno, &message).1, "once");
    // The key was deleted after use: the app keeps the text itself (its local store).
    assert!(matches!(bruno.process(CONV, &message), Err(Error::Unreadable(_))));
}

#[test]
fn padding_hides_the_length_of_short_messages() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);
    let mut size = |text: &str| say(&mut ana, text).len();

    // "ok" and a 140-character paragraph look the same on the wire.
    let short = size("ok");
    assert_eq!(short, size(&"a".repeat(60)));
    assert_eq!(short, size(&"a".repeat(140)));
    // Longer text grows in steps of the padding size, not byte by byte.
    let long = size(&"a".repeat(1000));
    assert!(long > short);
    assert_eq!((long - short) % PADDING, 0);
}

// -- devices and people coming and going --------------------------------------------------

#[test]
fn a_new_device_joins_by_external_commit() {
    let (mut ana_pc, mut bruno_pc) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana_pc, &mut [&mut bruno_pc]);
    let before = say(&mut ana_pc, "before the laptop");
    bruno_pc.process(CONV, &before).unwrap();

    // Ana signs in on a laptop. The server lists the new device, and a review on any
    // device shows it is expected but not in the group yet.
    let mut ana_laptop = device("ana", "laptop");
    let directory = listing(&[&ana_pc, &bruno_pc, &ana_laptop]);
    let review = bruno_pc.review(CONV, &directory, &["ana", "bruno"]).unwrap();
    assert_eq!(review.missing, [id("ana", "laptop")]);
    assert!(review.unexpected.is_empty());

    // It joins on its own, with the group information the server keeps: nobody else has
    // to be online.
    let group_info = ana_pc.group_info(CONV).unwrap();
    let joined = ana_laptop.join_external(&group_info).unwrap();
    assert_eq!((joined.group.as_str(), joined.epoch), (CONV, 1));

    // The others learn of it from the commit, and can show "Ana added a device".
    for d in [&mut ana_pc, &mut bruno_pc] {
        assert_eq!(
            d.process(CONV, &joined.commit).unwrap(),
            Incoming::Commit {
                from: id("ana", "laptop"),
                epoch: 2,
                added: vec![id("ana", "laptop")],
                removed: vec![],
                removed_self: false
            }
        );
        assert_eq!(names(d), ["ana/laptop", "ana/pc", "bruno/pc"]);
        assert!(d.review(CONV, &directory, &["ana", "bruno"]).unwrap().is_clean());
    }

    let hello = say(&mut ana_laptop, "from the laptop");
    assert_eq!(hear(&mut bruno_pc, &hello), ("ana/laptop".into(), "from the laptop".into()));
    let back = say(&mut bruno_pc, "welcome");
    assert_eq!(hear(&mut ana_laptop, &back).1, "welcome");

    // No history: what was sent before it joined stays unreadable for the new device.
    assert_eq!(ana_laptop.process(CONV, &before), Err(Error::WrongEpoch { message: 1, group: 2 }));

    // The group information the joiner hands back is the new epoch's: the next new
    // device can use it.
    let mut ana_tablet = device("ana", "tablet");
    assert_eq!(ana_tablet.join_external(&joined.group_info).unwrap().epoch, 2);
}

#[test]
fn a_removed_device_cannot_read_what_comes_after() {
    let (mut ana_pc, mut bruno_pc, mut bruno_phone) = (device("ana", "pc"), device("bruno", "pc"), device("bruno", "phone"));
    start(&mut ana_pc, &mut [&mut bruno_pc, &mut bruno_phone]);

    // Bruno revoked the phone's session. The server no longer lists it, and the review
    // on the next app online says so.
    let directory = listing(&[&ana_pc, &bruno_pc]);
    let review = ana_pc.review(CONV, &directory, &["ana", "bruno"]).unwrap();
    assert_eq!(review.unexpected.len(), 1);
    assert_eq!((review.unexpected[0].0.identity.clone(), review.unexpected[0].1), (id("bruno", "phone"), Problem::NotListed));

    let removal = ana_pc.remove(CONV, &[id("bruno", "phone")]).unwrap();
    assert_eq!(removal.epoch, 1);
    assert!(removal.welcome.is_none());
    ana_pc.confirm_commit(CONV).unwrap();
    let commit = |removed_self| Incoming::Commit {
        from: id("ana", "pc"),
        epoch: 2,
        added: vec![],
        removed: vec![id("bruno", "phone")],
        removed_self,
    };
    assert_eq!(bruno_pc.process(CONV, &removal.commit).unwrap(), commit(false));
    assert_eq!(bruno_phone.process(CONV, &removal.commit).unwrap(), commit(true));
    assert!(!bruno_phone.is_member(CONV).unwrap());
    assert_eq!(names(&ana_pc), ["ana/pc", "bruno/pc"]);
    assert!(ana_pc.review(CONV, &directory, &["ana", "bruno"]).unwrap().is_clean());

    let after = say(&mut ana_pc, "the phone is gone");
    assert_eq!(hear(&mut bruno_pc, &after).1, "the phone is gone");
    // The removed device can neither read nor write, and is told why.
    assert_eq!(bruno_phone.process(CONV, &after), Err(Error::NotAMember));
    assert_eq!(bruno_phone.encrypt(CONV, &Envelope::text("still here?")), Err(Error::NotAMember));

    // It drops what it had of the group.
    bruno_phone.forget_group(CONV).unwrap();
    assert!(bruno_phone.groups().is_empty());
    assert_eq!(bruno_phone.epoch(CONV), Err(Error::UnknownGroup(CONV.into())));

    // Removing a device that is not there is refused, and leaves nothing pending.
    assert_eq!(ana_pc.remove(CONV, &[id("bruno", "phone")]), Err(Error::NoSuchMember("bruno/phone".into())));
    say(&mut ana_pc, "still works");
}

#[test]
fn leaving_is_a_proposal_that_another_member_commits() {
    let (mut ana_pc, mut bruno_pc, mut bruno_phone) = (device("ana", "pc"), device("bruno", "pc"), device("bruno", "phone"));
    start(&mut ana_pc, &mut [&mut bruno_pc, &mut bruno_phone]);

    // Signing out on the phone: it can only ask.
    let proposal = bruno_phone.leave(CONV).unwrap();
    assert_eq!(inspect(&proposal).unwrap().kind, Kind::Proposal);
    for d in [&mut ana_pc, &mut bruno_pc] {
        assert!(!d.has_proposals(CONV).unwrap());
        assert_eq!(d.process(CONV, &proposal).unwrap(), Incoming::Proposal { from: id("bruno", "phone") });
        assert!(d.has_proposals(CONV).unwrap());
    }
    // Until someone commits it, the phone is still a member, and nobody who saw the
    // request can write past it.
    assert_eq!(ana_pc.members(CONV).unwrap().len(), 3);
    assert_eq!(bruno_pc.encrypt(CONV, &Envelope::text("too soon")), Err(Error::ProposalsPending));

    let commit = ana_pc.commit_proposals(CONV).unwrap().commit;
    ana_pc.confirm_commit(CONV).unwrap();
    assert_eq!(
        bruno_pc.process(CONV, &commit).unwrap(),
        Incoming::Commit { from: id("ana", "pc"), epoch: 2, added: vec![], removed: vec![id("bruno", "phone")], removed_self: false }
    );
    for d in [&ana_pc, &bruno_pc] {
        assert_eq!(names(d), ["ana/pc", "bruno/pc"]);
        assert!(!d.has_proposals(CONV).unwrap());
    }
}

#[test]
fn a_person_is_added_with_all_their_devices() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);
    let (mut carla_pc, mut carla_phone) = (device("carla", "pc"), device("carla", "phone"));
    let directory = listing(&[&ana, &bruno, &carla_pc, &carla_phone]);

    let packages = vec![carla_pc.key_packages(1).unwrap().remove(0), carla_phone.key_packages(1).unwrap().remove(0)];
    let added = ana.add(CONV, &packages, &directory).unwrap();
    ana.confirm_commit(CONV).unwrap();
    assert_eq!(
        bruno.process(CONV, &added.commit).unwrap(),
        Incoming::Commit {
            from: id("ana", "pc"),
            epoch: 2,
            added: vec![id("carla", "pc"), id("carla", "phone")],
            removed: vec![],
            removed_self: false
        }
    );
    // One welcome serves every device it adds.
    let welcome = added.welcome.unwrap();
    assert_eq!(inspect(&welcome).unwrap().kind, Kind::Welcome);
    carla_pc.join(&welcome).unwrap();
    carla_phone.join(&welcome).unwrap();
    let hi = say(&mut carla_phone, "oi");
    for d in [&mut ana, &mut bruno, &mut carla_pc] {
        assert_eq!(hear(d, &hi), ("carla/phone".into(), "oi".into()));
    }
    // Joining a group already here is refused, and the group still works.
    assert!(matches!(carla_pc.join(&welcome), Err(Error::Unreadable(_) | Error::Mls(_))));
    say(&mut carla_pc, "still here");
}

#[test]
fn a_commit_carries_the_group_information_of_the_epoch_it_starts() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);

    // Ana commits and sends the commit with its group information, without applying it.
    let refresh = ana.refresh(CONV).unwrap();
    assert_eq!(inspect(&refresh.group_info).unwrap(), dissonance_e2ee::Inspected {
        kind: Kind::GroupInfo,
        group: Some(CONV.into()),
        epoch: Some(2),
    });
    assert_eq!(ana.epoch(CONV).unwrap(), 1, "the commit is not applied until the server relays it back");

    // The server relays it: Bruno applies it, and Ana confirms hers when she sees it.
    bruno.process(CONV, &refresh.commit).unwrap();
    assert_eq!(ana.process(CONV, &refresh.commit).unwrap(), Incoming::Own);
    ana.confirm_commit(CONV).unwrap();

    // A new device joins with the information that came with the commit.
    let mut laptop = device("ana", "laptop");
    let joined = laptop.join_external(&refresh.group_info).unwrap();
    assert_eq!(joined.epoch, 2);
    for d in [&mut ana, &mut bruno] {
        d.process(CONV, &joined.commit).unwrap();
    }
    let hi = say(&mut laptop, "hi");
    assert_eq!(hear(&mut bruno, &hi), ("ana/laptop".into(), "hi".into()));
}

#[test]
fn a_device_that_lost_its_place_rejoins_from_outside_and_replaces_its_old_self() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);

    // Bruno's app lost what it had of the group (not its signing key).
    bruno.forget_group(CONV).unwrap();
    let joined = bruno.join_external(&ana.group_info(CONV).unwrap()).unwrap();

    // The others see the same device come back: the old entry leaves in the same commit,
    // so it is never there twice.
    assert_eq!(
        ana.process(CONV, &joined.commit).unwrap(),
        Incoming::Commit {
            from: id("bruno", "pc"),
            epoch: 2,
            added: vec![id("bruno", "pc")],
            removed: vec![id("bruno", "pc")],
            removed_self: false
        }
    );
    assert_eq!(names(&ana), ["ana/pc", "bruno/pc"]);
    let m = say(&mut ana, "welcome back");
    assert_eq!(hear(&mut bruno, &m).1, "welcome back");
}

// -- the server's order ---------------------------------------------------------------------

#[test]
fn two_commits_in_one_epoch_the_first_wins() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);

    // Both refresh their keys at the same moment, in epoch 1.
    assert!(!ana.has_pending_commit(CONV).unwrap());
    let from_ana = ana.refresh(CONV).unwrap();
    let from_bruno = bruno.refresh(CONV).unwrap();
    assert!(ana.has_pending_commit(CONV).unwrap() && bruno.has_pending_commit(CONV).unwrap());
    assert_eq!((from_ana.epoch, from_bruno.epoch), (1, 1));
    assert_eq!(inspect(&from_ana.commit).unwrap().epoch, Some(1));

    // The server takes Ana's (it arrived first) and answers Bruno "conflict".
    ana.confirm_commit(CONV).unwrap();
    bruno.discard_commit(CONV).unwrap();
    bruno.process(CONV, &from_ana.commit).unwrap();
    assert_eq!((ana.epoch(CONV).unwrap(), bruno.epoch(CONV).unwrap()), (2, 2));

    assert!(!bruno.has_pending_commit(CONV).unwrap());

    // Bruno's commit was made for epoch 1: nobody can apply it now, so he makes a new one.
    assert_eq!(ana.process(CONV, &from_bruno.commit), Err(Error::WrongEpoch { message: 1, group: 2 }));
    let again = bruno.refresh(CONV).unwrap();
    assert_eq!(again.epoch, 2);
    bruno.confirm_commit(CONV).unwrap();
    ana.process(CONV, &again.commit).unwrap();
    assert_eq!((ana.epoch(CONV).unwrap(), bruno.epoch(CONV).unwrap()), (3, 3));

    let m = say(&mut ana, "still in sync");
    assert_eq!(hear(&mut bruno, &m).1, "still in sync");
    // Confirming with nothing pending is an error, not a silent no-op.
    assert!(ana.confirm_commit(CONV).is_err());
}

#[test]
fn devices_read_the_servers_sequence_in_order() {
    let (mut ana, mut bruno_pc, mut bruno_phone) = (device("ana", "pc"), device("bruno", "pc"), device("bruno", "phone"));
    start(&mut ana, &mut [&mut bruno_pc, &mut bruno_phone]);

    // In the server's sequence: Ana's message (epoch 1), then Bruno's commit (to epoch 2).
    let message = say(&mut ana, "written in epoch 1");
    let commit = bruno_pc.refresh(CONV).unwrap().commit;
    bruno_pc.confirm_commit(CONV).unwrap();
    assert_eq!(inspect(&message).unwrap().epoch, Some(1));
    assert_eq!(inspect(&message).unwrap().group.as_deref(), Some(CONV));

    // The phone reads in order: both work.
    assert_eq!(hear(&mut bruno_phone, &message).1, "written in epoch 1");
    bruno_phone.process(CONV, &commit).unwrap();

    // Ana applies the commit and then sends a message she had encrypted before it: the
    // server refuses it (wrong epoch), because nobody could read it any more.
    let late = say(&mut ana, "encrypted before the commit");
    ana.process(CONV, &commit).unwrap();
    assert_eq!(bruno_phone.process(CONV, &late), Err(Error::WrongEpoch { message: 1, group: 2 }));
    // She encrypts it again in the new epoch.
    let again = say(&mut ana, "encrypted before the commit");
    assert_eq!(hear(&mut bruno_phone, &again).1, "encrypted before the commit");
}

#[test]
fn a_message_for_another_group_is_refused() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);
    ana.create_group("other:0").unwrap();
    let elsewhere = ana.encrypt("other:0", &Envelope::text("wrong place")).unwrap();
    assert!(matches!(bruno.process(CONV, &elsewhere), Err(Error::Malformed(_))));
    assert!(matches!(bruno.process(CONV, b"not mls at all"), Err(Error::Malformed(_))));
    assert_eq!(bruno.process("nope", &elsewhere), Err(Error::UnknownGroup("nope".into())));
}

// -- key packages -------------------------------------------------------------------------

#[test]
fn a_key_package_is_used_once_and_the_last_resort_one_any_number_of_times() {
    let (mut ana, mut carla) = (device("ana", "pc"), device("carla", "pc"));
    let mut bruno = device("bruno", "pc");
    let directory = listing(&[&ana, &bruno, &carla]);
    let one_time = bruno.key_packages(1).unwrap().remove(0);
    let last_resort = bruno.last_resort_key_package().unwrap();

    // Two people take the same one-time package (a server that handed it out twice).
    ana.create_group("a:0").unwrap();
    let from_ana = ana.add("a:0", &[one_time.clone()], &directory).unwrap().welcome.unwrap();
    carla.create_group("c:0").unwrap();
    let from_carla = carla.add("c:0", &[one_time], &directory).unwrap().welcome.unwrap();
    assert_eq!(bruno.join(&from_ana).unwrap(), "a:0");
    // Its private part was deleted by the first welcome.
    assert!(matches!(bruno.join(&from_carla), Err(Error::Unreadable(_))));

    // The last-resort package keeps working.
    ana.create_group("a:1").unwrap();
    let first = ana.add("a:1", &[last_resort.clone()], &directory).unwrap().welcome.unwrap();
    carla.discard_commit("c:0").unwrap();
    let second = carla.add("c:0", &[last_resort], &directory).unwrap().welcome.unwrap();
    assert_eq!(bruno.join(&first).unwrap(), "a:1");
    assert_eq!(bruno.join(&second).unwrap(), "c:0");
    assert_eq!(bruno.groups(), ["a:0", "a:1", "c:0"]);
}

// -- who is who -----------------------------------------------------------------------------

#[test]
fn a_device_the_server_does_not_list_is_not_added() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);
    let mut carla = device("carla", "pc");
    let package = carla.key_packages(1).unwrap().remove(0);

    // The server does not list Carla's device at all.
    let without_carla = listing(&[&ana, &bruno]);
    assert_eq!(ana.add(CONV, &[package.clone()], &without_carla), Err(Error::NotInDirectory("carla/pc".into())));

    // The server lists a "carla/pc" with another key: someone published a key package in
    // her name, or the list was tampered with. Either way, not added.
    let impostor = device("carla", "pc");
    let with_another_key = listing(&[&ana, &bruno, &impostor]);
    assert_eq!(ana.add(CONV, &[package.clone()], &with_another_key), Err(Error::NotInDirectory("carla/pc".into())));

    // Garbage is refused as garbage.
    assert!(matches!(ana.add(CONV, &[b"not a key package".to_vec()], &without_carla), Err(Error::Malformed(_))));

    // Nothing was left pending by the refusals: the group works, and the real add goes through.
    say(&mut ana, "still fine");
    let added = ana.add(CONV, &[package], &listing(&[&ana, &bruno, &carla])).unwrap();
    ana.confirm_commit(CONV).unwrap();
    carla.join(&added.welcome.unwrap()).unwrap();
}

#[test]
fn a_review_finds_who_should_not_be_in_the_group() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);
    let directory = listing(&[&ana, &bruno]);
    assert!(ana.review(CONV, &directory, &["ana", "bruno"]).unwrap().is_clean());

    // Someone who is not in the conversation got hold of the group information (only the
    // server has it) and joined from outside. MLS accepts it; the review does not.
    let mut mallory = device("mallory", "pc");
    let joined = mallory.join_external(&ana.group_info(CONV).unwrap()).unwrap();
    for d in [&mut ana, &mut bruno] {
        let Incoming::Commit { from, added, .. } = d.process(CONV, &joined.commit).unwrap() else { panic!() };
        assert_eq!((from, added), (id("mallory", "pc"), vec![id("mallory", "pc")]));
    }
    let review = bruno.review(CONV, &directory, &["ana", "bruno"]).unwrap();
    assert_eq!(review.unexpected.len(), 1);
    assert_eq!(review.unexpected[0].0.identity, id("mallory", "pc"));
    assert_eq!(review.unexpected[0].1, Problem::NotInConversation);

    // A device that claims to be Bruno's, with a key the server does not have for it.
    let mut fake = device("bruno", "phone");
    let real_phone = device("bruno", "phone");
    let joined = fake.join_external(&joined.group_info).unwrap();
    ana.process(CONV, &joined.commit).unwrap();
    let directory = listing(&[&ana, &bruno, &real_phone]);
    let review = ana.review(CONV, &directory, &["ana", "bruno"]).unwrap();
    let problems: Vec<(String, Problem)> =
        review.unexpected.iter().map(|(m, p)| (m.identity.to_string(), *p)).collect();
    assert_eq!(
        problems,
        [("bruno/phone".to_string(), Problem::KeyMismatch), ("mallory/pc".to_string(), Problem::NotInConversation)]
    );

    // The app removes them (and warns). After that the review is clean again.
    let removal = ana.remove(CONV, &[id("mallory", "pc"), id("bruno", "phone")]).unwrap();
    ana.confirm_commit(CONV).unwrap();
    assert!(ana.review(CONV, &listing(&[&ana, &bruno]), &["ana", "bruno"]).unwrap().is_clean());
    assert_eq!(mallory.process(CONV, &removal.commit), Err(Error::WrongEpoch { message: 3, group: 2 }));
}

// -- saving the state -----------------------------------------------------------------------

/// The app's storage: it applies what `take_changes` hands out, as the app would.
#[derive(Default)]
struct Disk(HashMap<Vec<u8>, Vec<u8>>);

impl Disk {
    /// Saves what changed, and returns how many entries were written and deleted.
    fn save(&mut self, device: &mut Device) -> (usize, usize) {
        let changes = device.take_changes();
        for (key, value) in changes.put() {
            self.0.insert(key.clone(), value.clone());
        }
        for key in changes.delete() {
            assert!(self.0.remove(key).is_some(), "deleting an entry that was never saved");
        }
        (changes.put().len(), changes.delete().len())
    }

    fn restore(&self) -> Device {
        Device::restore(self.0.clone()).unwrap()
    }
}

#[test]
fn the_state_is_saved_entry_by_entry_and_survives_a_restart() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    let mut disk = Disk::default();

    // A new device has something to save at once: its signing key and who it is.
    let (written, deleted) = disk.save(&mut bruno);
    assert!(written >= 2 && deleted == 0);
    assert_eq!(disk.save(&mut bruno), (0, 0), "nothing happened, nothing to save");

    // It publishes a key package and closes before anyone uses it.
    let package = bruno.key_packages(1).unwrap().remove(0);
    disk.save(&mut bruno);
    drop(bruno);
    let mut bruno = disk.restore();
    assert_eq!(bruno.identity(), &id("bruno", "pc"));
    assert_eq!(disk.save(&mut bruno), (0, 0), "a restored device has nothing new to save");

    // Ana adds it with that package; it joins after the restart.
    ana.create_group(CONV).unwrap();
    let added = ana.add(CONV, &[package], &listing(&[&ana, &bruno])).unwrap();
    ana.confirm_commit(CONV).unwrap();
    bruno.join(&added.welcome.unwrap()).unwrap();
    let total = disk.0.len();
    let (written, deleted) = disk.save(&mut bruno);
    assert!(written > 0);
    assert!(deleted > 0, "the key package's private part is deleted once used");

    // One message changes a few entries, not the whole state.
    let first = say(&mut ana, "before the restart");
    assert_eq!(hear(&mut bruno, &first).1, "before the restart");
    let (written, _) = disk.save(&mut bruno);
    assert!(written > 0 && written < disk.0.len() / 2, "{written} of {} entries (was {total})", disk.0.len());

    // The app closes and opens again, several times, mid-conversation.
    for round in 0..3 {
        drop(bruno);
        bruno = disk.restore();
        assert_eq!(names(&bruno), ["ana/pc", "bruno/pc"]);
        let text = format!("round {round}");
        let incoming = say(&mut ana, &text);
        assert_eq!(hear(&mut bruno, &incoming).1, text);
        let reply = say(&mut bruno, &text);
        disk.save(&mut bruno);
        assert_eq!(hear(&mut ana, &reply), ("bruno/pc".into(), text));
    }
}

#[test]
fn a_pending_commit_survives_a_restart() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    start(&mut ana, &mut [&mut bruno]);
    let mut disk = Disk::default();

    // Bruno commits, saves, sends, and the app closes before the server answers.
    let refresh = bruno.refresh(CONV).unwrap();
    disk.save(&mut bruno);
    drop(bruno);

    // Accepted: after the restart he confirms it and is in the new epoch with Ana.
    let mut bruno = disk.restore();
    assert_eq!(bruno.epoch(CONV).unwrap(), 1);
    bruno.confirm_commit(CONV).unwrap();
    ana.process(CONV, &refresh.commit).unwrap();
    let m = say(&mut ana, "epoch 2");
    assert_eq!(hear(&mut bruno, &m).1, "epoch 2");
    disk.save(&mut bruno);

    // Refused (Ana's commit won): after the restart he discards his and applies hers.
    let lost = bruno.refresh(CONV).unwrap();
    disk.save(&mut bruno);
    drop(bruno);
    let won = ana.refresh(CONV).unwrap();
    ana.confirm_commit(CONV).unwrap();
    let mut bruno = disk.restore();
    bruno.discard_commit(CONV).unwrap();
    bruno.process(CONV, &won.commit).unwrap();
    assert_eq!(ana.process(CONV, &lost.commit), Err(Error::WrongEpoch { message: 2, group: 3 }));
    let m = say(&mut bruno, "epoch 3");
    assert_eq!(hear(&mut ana, &m).1, "epoch 3");
}

#[test]
fn forgetting_a_group_deletes_its_entries() {
    let (mut ana, mut bruno) = (device("ana", "pc"), device("bruno", "pc"));
    let mut disk = Disk::default();
    disk.save(&mut bruno);
    let alone = disk.0.len();
    start(&mut ana, &mut [&mut bruno]);
    disk.save(&mut bruno);
    assert!(disk.0.len() > alone);

    bruno.forget_group(CONV).unwrap();
    disk.save(&mut bruno);
    assert_eq!(disk.0.len(), alone, "only the device's own entries are left");
    let bruno = disk.restore();
    assert!(bruno.groups().is_empty());
}

#[test]
fn a_saved_state_that_is_incomplete_is_refused() {
    assert!(matches!(Device::restore(Vec::new()), Err(Error::State(_))));
    let mut ana = device("ana", "pc");
    let mut disk = Disk::default();
    disk.save(&mut ana);
    // The device record alone, without the signing key next to it.
    let record: Vec<_> = disk.0.iter().filter(|(k, _)| k.starts_with(b"dissonance/")).map(|(k, v)| (k.clone(), v.clone())).collect();
    assert_eq!(record.len(), 1);
    assert!(matches!(Device::restore(record), Err(Error::State(_))));
}
