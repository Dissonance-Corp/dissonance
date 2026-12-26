//! Prototype for `docs/e2ee.md`, step 2: one MLS group per conversation, on OpenMLS, in a
//! crate that builds for the native app and for WebAssembly.
//!
//! Not used by the apps. It answers the points the design left "to confirm": whether the
//! same code runs on both targets and talks to itself, how a member's new device joins
//! (external commit), what the server has to order, and how the state is kept.
//!
//! A [`Device`] is one installed app. Everything it sends or receives is bytes, as the
//! server would relay them. `handle` (in `rpc`) is the same API as JSON, which is what the
//! WebAssembly build exports and what the native `interop` example reads from stdin.

use std::collections::HashMap;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use serde::{Deserialize, Serialize};

pub mod rpc;

/// The ciphersuite every MLS implementation must support (docs/e2ee.md §4.1).
pub const CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// Messages are padded to a multiple of this many bytes, so the length of the ciphertext
/// says less about the text. The padded content includes about 83 bytes that are not text
/// (the sender's signature and framing), so with 256 every text up to 173 bytes gives the
/// same 308-byte ciphertext; with 128 the first step ended at 45 bytes, too short for a
/// chat message inside a JSON envelope.
pub const PADDING: usize = 256;

pub type Res<T> = Result<T, String>;

fn err(context: &str, e: impl std::fmt::Debug) -> String {
    format!("{context}: {e:?}")
}

/// What a commit this device made produced, to send to the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Committed {
    /// For the members already in the group.
    pub commit: Vec<u8>,
    /// For the devices the commit adds, if any.
    pub welcome: Option<Vec<u8>>,
}

/// What an incoming message turned out to be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Incoming {
    /// A chat message: who sent it (`user/device`) and the decrypted bytes.
    Message { from: String, plaintext: Vec<u8> },
    /// A commit, already applied: the group is at `epoch` now.
    Commit { from: String, epoch: u64, removed_self: bool },
    /// A proposal (someone asks to leave), kept until a member commits it.
    Proposal { from: String },
    /// Something this device itself sent, relayed back by the server. Nothing to do.
    Own,
}

/// One installed app of one person: its signing key, its key packages and its groups.
pub struct Device {
    identity: String,
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
    credential: CredentialWithKey,
    groups: HashMap<String, MlsGroup>,
}

/// Everything a device must keep between runs, as one blob. The apps encrypt it before
/// writing it anywhere (keychain key on native, WebCrypto key on the web).
#[derive(Serialize, Deserialize)]
struct SavedState {
    identity: String,
    signature_public: String,
    groups: Vec<String>,
    /// OpenMLS's key-value store, base64 on both sides.
    values: Vec<(String, String)>,
}

impl Device {
    /// A new device of `identity` (`user/device`), with a fresh signing key.
    pub fn new(identity: &str) -> Res<Self> {
        let provider = OpenMlsRustCrypto::default();
        let signer = SignatureKeyPair::new(CIPHERSUITE.signature_algorithm())
            .map_err(|e| err("signing key", e))?;
        signer.store(provider.storage()).map_err(|e| err("store signing key", e))?;
        let credential = credential_of(identity, &signer);
        Ok(Self { identity: identity.to_string(), provider, signer, credential, groups: HashMap::new() })
    }

    pub fn identity(&self) -> &str {
        &self.identity
    }

    /// The public signing key: what the server lists for this device.
    pub fn signature_public(&self) -> Vec<u8> {
        self.signer.to_public_vec()
    }

    // -- state ------------------------------------------------------------------------

    /// The whole state of the device (keys, key packages, groups), to store encrypted.
    pub fn export_state(&self) -> Res<Vec<u8>> {
        let values = self.provider.storage().values.read().map_err(|e| err("storage lock", e))?;
        let mut pairs: Vec<(String, String)> =
            values.iter().map(|(k, v)| (B64.encode(k), B64.encode(v))).collect();
        pairs.sort();
        let mut groups: Vec<String> = self.groups.keys().cloned().collect();
        groups.sort();
        let state = SavedState {
            identity: self.identity.clone(),
            signature_public: B64.encode(self.signer.to_public_vec()),
            groups,
            values: pairs,
        };
        serde_json::to_vec(&state).map_err(|e| err("serialize state", e))
    }

    /// The device as it was when `export_state` ran.
    pub fn import_state(bytes: &[u8]) -> Res<Self> {
        let state: SavedState = serde_json::from_slice(bytes).map_err(|e| err("parse state", e))?;
        let provider = OpenMlsRustCrypto::default();
        {
            let mut values =
                provider.storage().values.write().map_err(|e| err("storage lock", e))?;
            for (k, v) in &state.values {
                let k = B64.decode(k).map_err(|e| err("state key", e))?;
                let v = B64.decode(v).map_err(|e| err("state value", e))?;
                values.insert(k, v);
            }
        }
        let public = B64.decode(&state.signature_public).map_err(|e| err("state key", e))?;
        let signer =
            SignatureKeyPair::read(provider.storage(), &public, CIPHERSUITE.signature_algorithm())
                .ok_or("the signing key is not in the saved state")?;
        let credential = credential_of(&state.identity, &signer);
        let mut groups = HashMap::new();
        for id in state.groups {
            let group = MlsGroup::load(provider.storage(), &GroupId::from_slice(id.as_bytes()))
                .map_err(|e| err("load group", e))?
                .ok_or_else(|| format!("group {id} is not in the saved state"))?;
            groups.insert(id, group);
        }
        Ok(Self { identity: state.identity, provider, signer, credential, groups })
    }

    // -- key packages -----------------------------------------------------------------

    /// A key package to publish: whoever takes it can add this device to a group once.
    pub fn key_package(&self) -> Res<Vec<u8>> {
        let bundle = KeyPackage::builder()
            .build(CIPHERSUITE, &self.provider, &self.signer, self.credential.clone())
            .map_err(|e| err("key package", e))?;
        bundle.key_package().tls_serialize_detached().map_err(|e| err("serialize key package", e))
    }

    // -- groups -----------------------------------------------------------------------

    /// Starts the group of conversation `group_id` with this device alone in it.
    pub fn create_group(&mut self, group_id: &str) -> Res<()> {
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(CIPHERSUITE)
            .padding_size(PADDING)
            .use_ratchet_tree_extension(true)
            .build();
        let group = MlsGroup::new_with_group_id(
            &self.provider,
            &self.signer,
            &config,
            GroupId::from_slice(group_id.as_bytes()),
            self.credential.clone(),
        )
        .map_err(|e| err("create group", e))?;
        self.groups.insert(group_id.to_string(), group);
        Ok(())
    }

    /// A commit that adds the devices of `key_packages`. Pending until `merge_pending`
    /// (the server accepted it) or `clear_pending` (another commit won the epoch).
    pub fn add(&mut self, group_id: &str, key_packages: &[Vec<u8>]) -> Res<Committed> {
        let mut packages = Vec::new();
        for bytes in key_packages {
            let package = KeyPackageIn::tls_deserialize_exact(bytes.as_slice())
                .map_err(|e| err("parse key package", e))?
                .validate(self.provider.crypto(), ProtocolVersion::Mls10)
                .map_err(|e| err("key package", e))?;
            packages.push(package);
        }
        let (provider, signer) = (&self.provider, &self.signer);
        let group = group_mut(&mut self.groups, group_id)?;
        let (commit, welcome, _info) =
            group.add_members(provider, signer, &packages).map_err(|e| err("add", e))?;
        Ok(Committed { commit: bytes_of(&commit)?, welcome: Some(bytes_of(&welcome)?) })
    }

    /// A commit that removes every device whose identity is in `identities`.
    pub fn remove(&mut self, group_id: &str, identities: &[String]) -> Res<Committed> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = group_mut(&mut self.groups, group_id)?;
        let leaves: Vec<LeafNodeIndex> = group
            .members()
            .filter(|m| identities.iter().any(|i| i.as_bytes() == m.credential.serialized_content()))
            .map(|m| m.index)
            .collect();
        if leaves.len() != identities.len() {
            return Err(format!("not every one of {identities:?} is in the group"));
        }
        let (commit, welcome, _info) =
            group.remove_members(provider, signer, &leaves).map_err(|e| err("remove", e))?;
        Ok(Committed { commit: bytes_of(&commit)?, welcome: opt_bytes(welcome)? })
    }

    /// A commit that only refreshes this device's keys (docs/e2ee.md §4.4, last row).
    pub fn update(&mut self, group_id: &str) -> Res<Committed> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = group_mut(&mut self.groups, group_id)?;
        let bundle = group
            .self_update(provider, signer, LeafNodeParameters::default())
            .map_err(|e| err("update", e))?;
        let (commit, welcome, _info) = bundle.into_contents();
        let welcome = welcome.map(|w| MlsMessageOut::from_welcome(w, ProtocolVersion::Mls10));
        Ok(Committed { commit: bytes_of(&commit)?, welcome: opt_bytes(welcome)? })
    }

    /// This device asks to leave: a proposal, which another member commits.
    pub fn leave(&mut self, group_id: &str) -> Res<Vec<u8>> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = group_mut(&mut self.groups, group_id)?;
        let proposal = group.leave_group(provider, signer).map_err(|e| err("leave", e))?;
        bytes_of(&proposal)
    }

    /// A commit of the proposals received so far (someone asked to leave).
    pub fn commit_pending_proposals(&mut self, group_id: &str) -> Res<Committed> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = group_mut(&mut self.groups, group_id)?;
        let (commit, welcome, _info) =
            group.commit_to_pending_proposals(provider, signer).map_err(|e| err("commit", e))?;
        Ok(Committed { commit: bytes_of(&commit)?, welcome: opt_bytes(welcome)? })
    }

    /// The server accepted this device's pending commit: the group moves to the new epoch.
    /// Returns the public group information for the server to keep (new devices join with it).
    pub fn merge_pending(&mut self, group_id: &str) -> Res<Vec<u8>> {
        let provider = &self.provider;
        let group = group_mut(&mut self.groups, group_id)?;
        group.merge_pending_commit(provider).map_err(|e| err("merge", e))?;
        self.group_info(group_id)
    }

    /// Another commit won this epoch: drop ours, then process theirs and try again.
    pub fn clear_pending(&mut self, group_id: &str) -> Res<()> {
        let provider = &self.provider;
        let group = group_mut(&mut self.groups, group_id)?;
        group.clear_pending_commit(provider.storage()).map_err(|e| err("clear", e))
    }

    /// The public group information of the current epoch, with the ratchet tree.
    pub fn group_info(&self, group_id: &str) -> Res<Vec<u8>> {
        let group = self.group(group_id)?;
        let info = group
            .export_group_info(self.provider.crypto(), &self.signer, true)
            .map_err(|e| err("group info", e))?;
        bytes_of(&info)
    }

    /// Joins the group a welcome message invites this device to. Returns its id.
    pub fn join_welcome(&mut self, welcome: &[u8]) -> Res<String> {
        let message =
            MlsMessageIn::tls_deserialize_exact(welcome).map_err(|e| err("parse welcome", e))?;
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            return Err("not a welcome message".into());
        };
        let staged = StagedWelcome::new_from_welcome(&self.provider, &join_config(), welcome, None)
            .map_err(|e| err("welcome", e))?;
        let group = staged.into_group(&self.provider).map_err(|e| err("join", e))?;
        let id = group_name(&group);
        self.groups.insert(id.clone(), group);
        Ok(id)
    }

    /// Joins a group this device was never invited to, with the public group information
    /// (a member's new device). Returns the group id and the commit the others must process.
    pub fn join_external(&mut self, group_info: &[u8]) -> Res<(String, Vec<u8>)> {
        let message = MlsMessageIn::tls_deserialize_exact(group_info)
            .map_err(|e| err("parse group info", e))?;
        let MlsMessageBodyIn::GroupInfo(info) = message.extract() else {
            return Err("not a group info message".into());
        };
        let (mut group, bundle) = MlsGroup::external_commit_builder()
            .with_config(join_config())
            .build_group(&self.provider, info, self.credential.clone())
            .map_err(|e| err("external join", e))?
            .load_psks(self.provider.storage())
            .map_err(|e| err("external join psks", e))?
            .build(self.provider.rand(), self.provider.crypto(), &self.signer, |_| true)
            .map_err(|e| err("external commit", e))?
            .finalize(&self.provider)
            .map_err(|e| err("external commit finalize", e))?;
        group.merge_pending_commit(&self.provider).map_err(|e| err("merge", e))?;
        let commit = bytes_of(&bundle.into_commit())?;
        let id = group_name(&group);
        self.groups.insert(id.clone(), group);
        Ok((id, commit))
    }

    // -- messages ---------------------------------------------------------------------

    /// Encrypts `plaintext` for the group, in its current epoch.
    pub fn encrypt(&mut self, group_id: &str, plaintext: &[u8]) -> Res<Vec<u8>> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = group_mut(&mut self.groups, group_id)?;
        let message =
            group.create_message(provider, signer, plaintext).map_err(|e| err("encrypt", e))?;
        bytes_of(&message)
    }

    /// Handles a message, commit or proposal the server relayed for `group_id`.
    pub fn process(&mut self, group_id: &str, bytes: &[u8]) -> Res<Incoming> {
        let provider = &self.provider;
        let group = group_mut(&mut self.groups, group_id)?;
        let message =
            MlsMessageIn::tls_deserialize_exact(bytes).map_err(|e| err("parse message", e))?;
        let protocol: ProtocolMessage =
            message.try_into_protocol_message().map_err(|e| err("not a group message", e))?;
        let processed =
            group.process_message(provider, protocol).map_err(|e| err("process", e))?;
        let from = String::from_utf8_lossy(processed.credential().serialized_content()).into_owned();
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(message) => {
                Ok(Incoming::Message { from, plaintext: message.into_bytes() })
            }
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                let removed_self = staged.self_removed();
                group.merge_staged_commit(provider, *staged).map_err(|e| err("merge", e))?;
                Ok(Incoming::Commit { from, epoch: group.epoch().as_u64(), removed_self })
            }
            ProcessedMessageContent::ProposalMessage(proposal) => {
                group
                    .store_pending_proposal(provider.storage(), *proposal)
                    .map_err(|e| err("store proposal", e))?;
                Ok(Incoming::Proposal { from })
            }
            // Something this device sent, relayed back by the server: it cannot decrypt
            // its own messages, and its own commit is applied with `merge_pending`.
            ProcessedMessageContent::OwnPrivateMessage
            | ProcessedMessageContent::OwnPendingCommit => Ok(Incoming::Own),
            other => Err(format!("unexpected kind of message: {other:?}")),
        }
    }

    // -- what the app shows -----------------------------------------------------------

    pub fn epoch(&self, group_id: &str) -> Res<u64> {
        Ok(self.group(group_id)?.epoch().as_u64())
    }

    /// The identities (`user/device`) in the group, sorted.
    pub fn members(&self, group_id: &str) -> Res<Vec<String>> {
        let mut members: Vec<String> = self
            .group(group_id)?
            .members()
            .map(|m| String::from_utf8_lossy(m.credential.serialized_content()).into_owned())
            .collect();
        members.sort();
        Ok(members)
    }

    /// Whether this device is still in the group (false after its removal was committed).
    pub fn is_active(&self, group_id: &str) -> Res<bool> {
        Ok(self.group(group_id)?.is_active())
    }

    fn group(&self, group_id: &str) -> Res<&MlsGroup> {
        self.groups.get(group_id).ok_or_else(|| format!("no group {group_id}"))
    }
}

fn group_mut<'a>(groups: &'a mut HashMap<String, MlsGroup>, group_id: &str) -> Res<&'a mut MlsGroup> {
    groups.get_mut(group_id).ok_or_else(|| format!("no group {group_id}"))
}

fn credential_of(identity: &str, signer: &SignatureKeyPair) -> CredentialWithKey {
    CredentialWithKey {
        credential: BasicCredential::new(identity.as_bytes().to_vec()).into(),
        signature_key: signer.to_public_vec().into(),
    }
}

fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder().padding_size(PADDING).use_ratchet_tree_extension(true).build()
}

fn group_name(group: &MlsGroup) -> String {
    String::from_utf8_lossy(group.group_id().as_slice()).into_owned()
}

fn bytes_of(message: &MlsMessageOut) -> Res<Vec<u8>> {
    message.tls_serialize_detached().map_err(|e| err("serialize", e))
}

fn opt_bytes(message: Option<MlsMessageOut>) -> Res<Option<Vec<u8>>> {
    message.as_ref().map(bytes_of).transpose()
}
