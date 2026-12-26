//! The cases every client must agree on: the envelope (`design/e2ee/envelope.json`) and
//! the layout of an encrypted file (`design/e2ee/attachment.json`) and safety numbers
//! (`design/e2ee/safety.json`), the backup's keys and records (`design/e2ee/backup.json`), and
//! the account key (`design/e2ee/account.json`), and who a device says it is
//! (`design/e2ee/identity.json`).

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use dissonance_e2ee::account::{self, AccountKey};
use dissonance_e2ee::backup::{open_record, unwrap_root, RecoveryKey, RootKey};
use dissonance_e2ee::{attachment, safety, Envelope, Error, Identity};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn cases(section: &str) -> Vec<Value> {
    let file: Value = serde_json::from_str(include_str!("../../../../design/e2ee/envelope.json")).expect("envelope.json");
    let cases = file[section].as_array().unwrap_or_else(|| panic!("no section {section}")).clone();
    assert!(!cases.is_empty(), "section {section} is empty");
    cases
}

fn field<'a>(case: &'a Value, key: &str) -> &'a str {
    case[key].as_str().unwrap_or_else(|| panic!("case without {key}: {case}"))
}

#[test]
fn valid_envelopes_are_read_and_written_back_in_the_canonical_form() {
    for case in cases("valid") {
        let name = field(&case, "name");
        let envelope = Envelope::from_bytes(field(&case, "json").as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!matches!(envelope, Envelope::Unsupported { .. }), "{name}");
        let written = String::from_utf8(envelope.to_bytes().unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap();
        assert_eq!(written, field(&case, "canonical"), "{name}");
        // And the canonical form reads back as the same thing.
        assert_eq!(Envelope::from_bytes(written.as_bytes()).unwrap(), envelope, "{name}");
    }
}

#[test]
fn what_a_newer_app_sent_is_kept_as_unsupported() {
    for case in cases("unsupported") {
        let name = field(&case, "name");
        let envelope = Envelope::from_bytes(field(&case, "json").as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let expected =
            Envelope::Unsupported { version: case["version"].as_u64().unwrap(), kind: field(&case, "type").to_string() };
        assert_eq!(envelope, expected, "{name}");
    }
}

#[test]
fn invalid_envelopes_are_refused() {
    for case in cases("invalid") {
        let name = field(&case, "name");
        let result = Envelope::from_bytes(field(&case, "json").as_bytes());
        assert!(matches!(result, Err(Error::Envelope(_))), "{name}: {result:?}");
    }
}

// -- files --------------------------------------------------------------------------------

fn file_cases(section: &str) -> Vec<Value> {
    let file: Value = serde_json::from_str(include_str!("../../../../design/e2ee/attachment.json")).expect("attachment.json");
    let cases = file[section].as_array().unwrap_or_else(|| panic!("no section {section}")).clone();
    assert!(!cases.is_empty(), "section {section} is empty");
    cases
}

fn bytes(case: &Value, key: &str) -> Vec<u8> {
    B64.decode(field(case, key)).unwrap_or_else(|_| panic!("{key} is not base64: {case}"))
}

fn key_of(case: &Value) -> [u8; 32] {
    bytes(case, "key").try_into().expect("a 32-byte key")
}

#[test]
fn files_are_sealed_and_opened_as_the_layout_says() {
    for case in file_cases("opens") {
        let name = field(&case, "name");
        let key = key_of(&case);
        let random: [u8; 7] = bytes(&case, "random").try_into().expect("7 random bytes");
        // A large case gives its length (byte i is i mod 251) and the hash of the result.
        let (file, expected_len, expected_hash) = match case["fileLength"].as_u64() {
            Some(len) => ((0..len).map(|i| (i % 251) as u8).collect(), case["sealedLength"].as_u64().unwrap(), bytes(&case, "sealedSha256")),
            None => {
                let sealed = bytes(&case, "sealed");
                (bytes(&case, "file"), sealed.len() as u64, Sha256::digest(&sealed).to_vec())
            }
        };
        let sealed = attachment::seal_with(&file, &key, &random).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(sealed.len() as u64, expected_len, "{name}");
        assert_eq!(attachment::sealed_len(file.len() as u64), expected_len, "{name}");
        let hash: [u8; 32] = Sha256::digest(&sealed).into();
        assert_eq!(hash.to_vec(), expected_hash, "{name}");
        if case["sealed"].is_string() {
            assert_eq!(sealed, bytes(&case, "sealed"), "{name}");
        }
        assert_eq!(attachment::open(&sealed, &key, &hash).unwrap_or_else(|e| panic!("{name}: {e}")), file, "{name}");
    }
}

#[test]
fn files_that_are_not_what_was_uploaded_are_refused() {
    for case in file_cases("refused") {
        let name = field(&case, "name");
        let hash: [u8; 32] = bytes(&case, "sha256").try_into().expect("a 32-byte hash");
        let result = attachment::open(&bytes(&case, "sealed"), &key_of(&case), &hash);
        assert!(matches!(result, Err(Error::Unreadable(_))), "{name}: {result:?}");
    }
}

// -- safety numbers -----------------------------------------------------------------------

#[test]
fn safety_numbers_are_what_the_cases_say() {
    let file: Value = serde_json::from_str(include_str!("../../../../design/e2ee/safety.json")).expect("safety.json");
    let cases = file["cases"].as_array().expect("cases");
    assert!(!cases.is_empty());
    for case in cases {
        let name = field(case, "name");
        let person = |side: &str| {
            let keys: Vec<Vec<u8>> = case[side]["keys"].as_array().unwrap().iter().map(|k| B64.decode(k.as_str().unwrap()).unwrap()).collect();
            let user = case[side]["user"].as_str().unwrap().to_string();
            let print = safety::fingerprint(&user, &keys);
            (user, print)
        };
        let ((a, fa), (b, fb)) = (person("a"), person("b"));
        assert_eq!(fa.digits(), field(case, "aDigits"), "{name}");
        assert_eq!(fb.digits(), field(case, "bDigits"), "{name}");
        let number = safety::safety_number((&a, &fa), (&b, &fb));
        assert_eq!(number.digits, field(case, "digits"), "{name}");
        assert_eq!(B64.encode(&number.scannable), field(case, "scannable"), "{name}");
    }
}

// -- the backup -----------------------------------------------------------------------------

#[test]
fn the_backup_is_what_the_cases_say() {
    let file: Value = serde_json::from_str(include_str!("../../../../design/e2ee/backup.json")).expect("backup.json");
    let b = |v: &Value| B64.decode(v.as_str().unwrap()).unwrap();
    let key32 = |v: &Value| -> [u8; 32] { b(v).try_into().unwrap() };

    for case in file["recoveryKeys"].as_array().unwrap() {
        let key = RecoveryKey::from_bytes(key32(&case["bytes"]));
        assert_eq!(key.to_text(), field(case, "text"));
        assert_eq!(RecoveryKey::parse(field(case, "text")).unwrap(), key);
    }

    let w = &file["wrapped"];
    let recovery = RecoveryKey::parse(field(w, "recoveryKey")).unwrap();
    let nonce: [u8; 24] = b(&w["nonce"]).try_into().unwrap();
    let root = RootKey::from_bytes(key32(&w["root"]));
    assert_eq!(dissonance_e2ee::backup::wrap_root_with(&root, &recovery, field(w, "user"), &nonce), b(&w["wrapped"]));
    assert_eq!(unwrap_root(&b(&w["wrapped"]), &recovery, field(w, "user")).unwrap(), root);

    let root = RootKey::from_bytes(key32(&file["root"]));
    let nonce: [u8; 24] = b(&file["nonce"]).try_into().unwrap();
    for case in file["records"].as_array().unwrap() {
        let id = field(case, "id");
        assert_eq!(dissonance_e2ee::backup::seal_record_with(&root, id, &b(&case["content"]), &nonce), b(&case["sealed"]), "{id}");
        assert_eq!(open_record(&root, id, &b(&case["sealed"])).unwrap(), b(&case["content"]), "{id}");
    }

    for case in file["refused"].as_array().unwrap() {
        let name = field(case, "name");
        let refused = match field(case, "kind") {
            "wrapped" => unwrap_root(&b(&case["data"]), &recovery, field(case, "user")).is_err(),
            _ => open_record(&root, field(case, "id"), &b(&case["data"])).is_err(),
        };
        assert!(refused, "{name}");
    }
}

// -- the account key -------------------------------------------------------------------------

#[test]
fn the_account_key_is_what_the_cases_say() {
    let file: Value = serde_json::from_str(include_str!("../../../../design/e2ee/account.json")).expect("account.json");
    let b = |v: &Value| B64.decode(v.as_str().unwrap()).unwrap();
    let root = RootKey::from_bytes(b(&file["root"]).try_into().unwrap());
    let key = AccountKey::from_root(&root);
    assert_eq!(key.public().to_vec(), b(&file["public"]));

    for case in file["devices"].as_array().unwrap() {
        let (user, device, signing) = (field(case, "user"), field(case, "device"), b(&case["signingKey"]));
        assert_eq!(account::statement(user, device, &signing), b(&case["statement"]), "{device}");
        assert_eq!(key.sign_device(user, device, &signing).to_vec(), b(&case["signature"]), "{device}");
        assert!(account::verify_device(&key.public(), user, device, &signing, &b(&case["signature"])), "{device}");
    }
    for case in file["refused"].as_array().unwrap() {
        let checks = account::verify_device(&b(&case["public"]), field(case, "user"), field(case, "device"), &b(&case["signingKey"]), &b(&case["signature"]));
        assert!(!checks, "{}", field(case, "name"));
    }
    let f = &file["fingerprint"];
    assert_eq!(account::fingerprint(field(f, "user"), &b(&f["public"])).digits(), field(f, "digits"));
}

#[test]
fn identities_are_what_the_cases_say() {
    let file: Value = serde_json::from_str(include_str!("../../../../design/e2ee/identity.json")).expect("identity.json");
    for case in file["valid"].as_array().expect("valid") {
        let credential = field(case, "credential");
        let id = Identity::from_credential(credential.as_bytes()).unwrap_or_else(|e| panic!("{credential}: {e}"));
        assert_eq!(id.user, field(case, "user"), "{credential}");
        assert_eq!(id.device, field(case, "device"), "{credential}");
        assert_eq!(id.domain.as_deref(), case["domain"].as_str(), "{credential}");
        assert_eq!(id.person(), field(case, "person"), "{credential}");
        assert_eq!(id.to_credential(), credential.as_bytes(), "{credential}");
    }
    for bad in file["invalid"].as_array().expect("invalid") {
        let bad = bad.as_str().expect("a string");
        assert!(Identity::from_credential(bad.as_bytes()).is_err(), "{bad:?}");
    }
}
