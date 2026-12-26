//! The situations `docs/e2ee.md` describes, run between devices in one process. Each test
//! plays the server too: it hands the bytes one device produced to the others.

use dissonance_e2ee_prototype::{Device, Incoming};

const CONV: &str = "conv-1";

fn device(identity: &str) -> Device {
    Device::new(identity).unwrap()
}

/// `creator` starts the conversation with `others` in it; everyone ends in epoch 1.
fn start(creator: &mut Device, others: &mut [&mut Device]) {
    creator.create_group(CONV).unwrap();
    let packages: Vec<Vec<u8>> = others.iter().map(|d| d.key_package().unwrap()).collect();
    let added = creator.add(CONV, &packages).unwrap();
    creator.merge_pending(CONV).unwrap();
    let welcome = added.welcome.unwrap();
    for other in others.iter_mut() {
        assert_eq!(other.join_welcome(&welcome).unwrap(), CONV);
    }
}

fn text(incoming: Incoming) -> (String, String) {
    match incoming {
        Incoming::Message { from, plaintext } => (from, String::from_utf8(plaintext).unwrap()),
        other => panic!("expected a message, got {other:?}"),
    }
}

#[test]
fn a_dm_between_two_people_with_two_devices_each() {
    let (mut ana_pc, mut ana_phone) = (device("ana/pc"), device("ana/phone"));
    let (mut bruno_pc, mut bruno_phone) = (device("bruno/pc"), device("bruno/phone"));
    start(&mut ana_pc, &mut [&mut ana_phone, &mut bruno_pc, &mut bruno_phone]);

    let everyone = ["ana/pc", "ana/phone", "bruno/pc", "bruno/phone"];
    for d in [&ana_pc, &ana_phone, &bruno_pc, &bruno_phone] {
        assert_eq!(d.members(CONV).unwrap(), everyone);
        assert_eq!(d.epoch(CONV).unwrap(), 1);
    }

    // Ana writes on the PC: her phone and both of Bruno's devices read it.
    let sent = ana_pc.encrypt(CONV, "até as 9".as_bytes()).unwrap();
    for d in [&mut ana_phone, &mut bruno_pc, &mut bruno_phone] {
        assert_eq!(text(d.process(CONV, &sent).unwrap()), ("ana/pc".into(), "até as 9".into()));
    }
    // The server relays it back to the sender too. The sender cannot decrypt its own
    // message (so it keeps the plaintext it sent), and is told so instead of failing.
    assert_eq!(ana_pc.process(CONV, &sent).unwrap(), Incoming::Own);

    let reply = bruno_phone.encrypt(CONV, b"ok").unwrap();
    for d in [&mut ana_pc, &mut ana_phone, &mut bruno_pc] {
        assert_eq!(text(d.process(CONV, &reply).unwrap()), ("bruno/phone".into(), "ok".into()));
    }
}

#[test]
fn a_new_device_joins_by_external_commit() {
    let (mut ana_pc, mut bruno_pc) = (device("ana/pc"), device("bruno/pc"));
    start(&mut ana_pc, &mut [&mut bruno_pc]);
    let before = ana_pc.encrypt(CONV, b"before the laptop").unwrap();
    bruno_pc.process(CONV, &before).unwrap();

    // The server keeps the group information of the current epoch; the new device asks
    // for it and joins on its own, with nobody else online.
    let group_info = ana_pc.group_info(CONV).unwrap();
    let mut ana_laptop = device("ana/laptop");
    let (group, commit) = ana_laptop.join_external(&group_info).unwrap();
    assert_eq!(group, CONV);

    // The others learn of it from the commit, and can show "Ana added a device".
    for d in [&mut ana_pc, &mut bruno_pc] {
        assert_eq!(
            d.process(CONV, &commit).unwrap(),
            Incoming::Commit { from: "ana/laptop".into(), epoch: 2, removed_self: false }
        );
        assert_eq!(d.members(CONV).unwrap(), ["ana/laptop", "ana/pc", "bruno/pc"]);
    }

    let hello = ana_laptop.encrypt(CONV, b"from the laptop").unwrap();
    assert_eq!(text(bruno_pc.process(CONV, &hello).unwrap()).1, "from the laptop");
    let back = bruno_pc.encrypt(CONV, b"welcome").unwrap();
    assert_eq!(text(ana_laptop.process(CONV, &back).unwrap()).1, "welcome");

    // No history: what was sent before it joined stays unreadable for the new device.
    assert!(ana_laptop.process(CONV, &before).is_err());
}

#[test]
fn a_removed_device_cannot_read_what_comes_after() {
    let (mut ana_pc, mut bruno_pc, mut bruno_phone) =
        (device("ana/pc"), device("bruno/pc"), device("bruno/phone"));
    start(&mut ana_pc, &mut [&mut bruno_pc, &mut bruno_phone]);

    // Bruno revoked the phone's session: the next app online commits the removal.
    let removal = ana_pc.remove(CONV, &["bruno/phone".to_string()]).unwrap();
    ana_pc.merge_pending(CONV).unwrap();
    assert_eq!(
        bruno_pc.process(CONV, &removal.commit).unwrap(),
        Incoming::Commit { from: "ana/pc".into(), epoch: 2, removed_self: false }
    );
    assert_eq!(
        bruno_phone.process(CONV, &removal.commit).unwrap(),
        Incoming::Commit { from: "ana/pc".into(), epoch: 2, removed_self: true }
    );
    assert!(!bruno_phone.is_active(CONV).unwrap());
    assert_eq!(ana_pc.members(CONV).unwrap(), ["ana/pc", "bruno/pc"]);

    let after = ana_pc.encrypt(CONV, b"the phone is gone").unwrap();
    assert_eq!(text(bruno_pc.process(CONV, &after).unwrap()).1, "the phone is gone");
    assert!(bruno_phone.process(CONV, &after).is_err());
    // And it cannot write to the group any more.
    assert!(bruno_phone.encrypt(CONV, b"still here?").is_err());
}

#[test]
fn leaving_is_a_proposal_that_another_member_commits() {
    let (mut ana_pc, mut bruno_pc, mut bruno_phone) =
        (device("ana/pc"), device("bruno/pc"), device("bruno/phone"));
    start(&mut ana_pc, &mut [&mut bruno_pc, &mut bruno_phone]);

    // Signing out on the phone: it can only ask.
    let proposal = bruno_phone.leave(CONV).unwrap();
    for d in [&mut ana_pc, &mut bruno_pc] {
        assert_eq!(d.process(CONV, &proposal).unwrap(), Incoming::Proposal { from: "bruno/phone".into() });
    }
    // Until someone commits it, the phone is still a member.
    assert_eq!(ana_pc.members(CONV).unwrap().len(), 3);

    let commit = ana_pc.commit_pending_proposals(CONV).unwrap().commit;
    ana_pc.merge_pending(CONV).unwrap();
    bruno_pc.process(CONV, &commit).unwrap();
    assert_eq!(ana_pc.members(CONV).unwrap(), ["ana/pc", "bruno/pc"]);
    assert_eq!(bruno_pc.members(CONV).unwrap(), ["ana/pc", "bruno/pc"]);
}

#[test]
fn two_commits_in_one_epoch_the_first_wins() {
    let (mut ana_pc, mut bruno_pc) = (device("ana/pc"), device("bruno/pc"));
    start(&mut ana_pc, &mut [&mut bruno_pc]);

    // Both refresh their keys at the same moment, in epoch 1.
    let from_ana = ana_pc.update(CONV).unwrap().commit;
    let from_bruno = bruno_pc.update(CONV).unwrap().commit;

    // The server takes Ana's (it arrived first) and answers Bruno "conflict".
    ana_pc.merge_pending(CONV).unwrap();
    bruno_pc.clear_pending(CONV).unwrap();
    bruno_pc.process(CONV, &from_ana).unwrap();
    assert_eq!((ana_pc.epoch(CONV).unwrap(), bruno_pc.epoch(CONV).unwrap()), (2, 2));

    // Bruno's commit was made for epoch 1: nobody can apply it now, so he makes a new one.
    assert!(ana_pc.process(CONV, &from_bruno).is_err());
    let again = bruno_pc.update(CONV).unwrap().commit;
    bruno_pc.merge_pending(CONV).unwrap();
    ana_pc.process(CONV, &again).unwrap();
    assert_eq!((ana_pc.epoch(CONV).unwrap(), bruno_pc.epoch(CONV).unwrap()), (3, 3));

    let m = ana_pc.encrypt(CONV, b"still in sync").unwrap();
    assert_eq!(text(bruno_pc.process(CONV, &m).unwrap()).1, "still in sync");
}

#[test]
fn the_order_the_server_gives_is_the_order_devices_must_read() {
    let (mut ana_pc, mut bruno_pc, mut bruno_phone) =
        (device("ana/pc"), device("bruno/pc"), device("bruno/phone"));
    start(&mut ana_pc, &mut [&mut bruno_pc, &mut bruno_phone]);

    // In the server's sequence: Ana's message (epoch 1), then Bruno's commit (to epoch 2).
    let message = ana_pc.encrypt(CONV, b"written in epoch 1").unwrap();
    let commit = bruno_pc.update(CONV).unwrap().commit;
    bruno_pc.merge_pending(CONV).unwrap();

    // The phone reads in order: both work.
    assert_eq!(text(bruno_phone.process(CONV, &message).unwrap()).1, "written in epoch 1");
    bruno_phone.process(CONV, &commit).unwrap();

    // A device that applied the commit first can no longer read the older message: the
    // keys of epoch 1 are gone. That is forward secrecy, and why nothing may be skipped.
    let mut carla = device("carla/pc");
    let (mut dani, mut edu) = (device("dani/pc"), device("edu/pc"));
    start(&mut carla, &mut [&mut dani, &mut edu]);
    let message = carla.encrypt(CONV, b"written in epoch 1").unwrap();
    let commit = dani.update(CONV).unwrap().commit;
    dani.merge_pending(CONV).unwrap();
    edu.process(CONV, &commit).unwrap();
    assert!(edu.process(CONV, &message).is_err());
}

#[test]
fn a_message_decrypts_once() {
    let (mut ana_pc, mut bruno_pc) = (device("ana/pc"), device("bruno/pc"));
    start(&mut ana_pc, &mut [&mut bruno_pc]);
    let message = ana_pc.encrypt(CONV, b"once").unwrap();
    assert_eq!(text(bruno_pc.process(CONV, &message).unwrap()).1, "once");
    // The key was deleted after use: the app must keep the text itself (local store).
    assert!(bruno_pc.process(CONV, &message).is_err());
}

#[test]
fn the_state_survives_a_restart() {
    let (mut ana_pc, mut bruno_pc) = (device("ana/pc"), device("bruno/pc"));
    start(&mut ana_pc, &mut [&mut bruno_pc]);
    let first = ana_pc.encrypt(CONV, b"before the restart").unwrap();
    bruno_pc.process(CONV, &first).unwrap();

    // A key package Carla published, and then her app closed before anyone used it.
    let carla = device("carla/pc");
    let carla_package = carla.key_package().unwrap();
    let carla_saved = carla.export_state().unwrap();
    drop(carla);

    // Bruno's app closes and opens again.
    let saved = bruno_pc.export_state().unwrap();
    drop(bruno_pc);
    let mut bruno_pc = Device::import_state(&saved).unwrap();
    assert_eq!(bruno_pc.identity(), "bruno/pc");
    assert_eq!(bruno_pc.members(CONV).unwrap(), ["ana/pc", "bruno/pc"]);

    let second = ana_pc.encrypt(CONV, b"after the restart").unwrap();
    assert_eq!(text(bruno_pc.process(CONV, &second).unwrap()).1, "after the restart");
    let reply = bruno_pc.encrypt(CONV, b"still me").unwrap();
    assert_eq!(text(ana_pc.process(CONV, &reply).unwrap()), ("bruno/pc".into(), "still me".into()));

    // Carla is added with the package from before her restart, and joins after it.
    let added = ana_pc.add(CONV, &[carla_package]).unwrap();
    ana_pc.merge_pending(CONV).unwrap();
    bruno_pc.process(CONV, &added.commit).unwrap();
    let mut carla = Device::import_state(&carla_saved).unwrap();
    assert_eq!(carla.join_welcome(&added.welcome.unwrap()).unwrap(), CONV);
    let hi = carla.encrypt(CONV, b"hi").unwrap();
    assert_eq!(text(bruno_pc.process(CONV, &hi).unwrap()), ("carla/pc".into(), "hi".into()));
}

#[test]
fn padding_hides_the_length_of_short_messages() {
    let (mut ana_pc, mut bruno_pc) = (device("ana/pc"), device("bruno/pc"));
    start(&mut ana_pc, &mut [&mut bruno_pc]);
    let size = |d: &mut Device, n: usize| d.encrypt(CONV, &vec![b'a'; n]).unwrap().len();

    // "ok" and a 150-character paragraph look the same on the wire.
    let short = size(&mut ana_pc, 2);
    assert_eq!(short, size(&mut ana_pc, 60));
    assert_eq!(short, size(&mut ana_pc, 150));
    // Longer text grows in steps of the padding size, not byte by byte.
    let long = size(&mut ana_pc, 1000);
    assert!(long > short);
    assert_eq!((long - short) % dissonance_e2ee_prototype::PADDING, 0);
}
