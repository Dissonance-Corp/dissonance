//! One installed app of one person: its signing key, its key packages and the groups of
//! its encrypted conversations (docs/e2ee.md §4).
//!
//! Everything a [`Device`] sends or receives is bytes, as the server relays them. It does
//! no network and no disk: the app carries the bytes, and saves what
//! [`Device::take_changes`] hands it.

use std::collections::HashMap;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;

use crate::envelope::Envelope;
use crate::error::{malformed, mls, Error, Result};
use crate::identity::{self, Directory, Identity, Member, Review};
use crate::store::{Changes, Saved};

/// The ciphersuite every MLS implementation must support (docs/e2ee.md §4.1). It is
/// recorded in each group, so a later version can pick another for new groups.
pub const CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// Messages are padded to a multiple of this many bytes, so the size of the ciphertext
/// says less about the text. About 83 bytes of the padded content are not text (the
/// sender's signature and framing) and the envelope adds about 30, so every message up to
/// about 140 characters has the same size on the wire.
pub const PADDING: usize = 256;

// The crate's own entries in the saved state, next to OpenMLS's.
const DEVICE_KEY: &[u8] = b"dissonance/device";
const GROUP_PREFIX: &[u8] = b"dissonance/group/";

/// A commit this device made, to send to the server. It is pending until the server
/// answers: [`Device::confirm_commit`] if it was accepted, [`Device::discard_commit`] if
/// another commit won the epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// For the devices already in the group.
    pub commit: Vec<u8>,
    /// For the devices the commit adds, if any: the same bytes for each of them.
    pub welcome: Option<Vec<u8>>,
    /// The epoch the commit was made in, which the server checks (docs/e2ee.md §4.3).
    pub epoch: u64,
    /// The public group information of the epoch the commit starts. It goes to the server
    /// with the commit, so the device does not have to apply its own commit first: it
    /// confirms it when the server relays it back, in order with everything else.
    pub group_info: Vec<u8>,
}

/// A new device's way into a group it was never invited to (`Device::join_external`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalJoin {
    pub group: String,
    /// For the devices already in the group.
    pub commit: Vec<u8>,
    /// The epoch the commit was made in.
    pub epoch: u64,
    /// The group information of the new epoch, for the server to keep.
    pub group_info: Vec<u8>,
}

/// What an incoming message turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// A chat message. The app keeps the content: it cannot be decrypted a second time.
    Message { from: Identity, envelope: Envelope },
    /// A commit, already applied: the group is in `epoch` now. `added` and `removed` are
    /// what the app shows ("Ana added a device").
    Commit { from: Identity, epoch: u64, added: Vec<Identity>, removed: Vec<Identity>, removed_self: bool },
    /// Someone asks to leave. Kept until a member commits it (`Device::commit_proposals`).
    Proposal { from: Identity },
    /// Something this device itself sent, relayed back by the server. Nothing to do: a
    /// device cannot decrypt its own messages, and applies its own commit by confirming it.
    Own,
}

/// What kind of MLS message some bytes are, without decrypting anything ([`inspect`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Message,
    Proposal,
    Commit,
    Welcome,
    GroupInfo,
    KeyPackage,
}

/// The outside of an MLS message: what a client declares to the server when it sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspected {
    pub kind: Kind,
    /// The group and epoch it belongs to. A welcome and a key package have neither.
    pub group: Option<String>,
    pub epoch: Option<u64>,
}

/// Reads the outside of an MLS message.
pub fn inspect(bytes: &[u8]) -> Result<Inspected> {
    let message = MlsMessageIn::tls_deserialize_exact(bytes).map_err(|e| malformed("not an MLS message", e))?;
    let outside = |kind, group: &GroupId, epoch: GroupEpoch| -> Result<Inspected> {
        Ok(Inspected { kind, group: Some(group_name(group)?), epoch: Some(epoch.as_u64()) })
    };
    match message.extract() {
        MlsMessageBodyIn::Welcome(_) => Ok(Inspected { kind: Kind::Welcome, group: None, epoch: None }),
        MlsMessageBodyIn::KeyPackage(_) => Ok(Inspected { kind: Kind::KeyPackage, group: None, epoch: None }),
        MlsMessageBodyIn::GroupInfo(info) => outside(Kind::GroupInfo, info.group_id(), info.epoch()),
        MlsMessageBodyIn::PublicMessage(m) => {
            let m = ProtocolMessage::from(m);
            outside(kind_of(m.content_type()), m.group_id(), m.epoch())
        }
        MlsMessageBodyIn::PrivateMessage(m) => {
            let m = ProtocolMessage::from(m);
            outside(kind_of(m.content_type()), m.group_id(), m.epoch())
        }
        #[allow(unreachable_patterns)]
        _ => Err(Error::Malformed("an MLS message kind this app does not use".into())),
    }
}

fn kind_of(content: ContentType) -> Kind {
    match content {
        ContentType::Application => Kind::Message,
        ContentType::Proposal => Kind::Proposal,
        ContentType::Commit => Kind::Commit,
    }
}

/// One installed app of one person.
pub struct Device {
    identity: Identity,
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
    credential: CredentialWithKey,
    groups: HashMap<String, MlsGroup>,
    saved: Saved,
}

impl Device {
    // -- the device itself --------------------------------------------------------------

    /// A new device, with a fresh signing key. The app registers
    /// [`Device::signature_key`] with the server and saves [`Device::take_changes`].
    pub fn create(identity: Identity) -> Result<Self> {
        let provider = OpenMlsRustCrypto::default();
        let signer =
            SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).map_err(|e| mls("signing key", e))?;
        signer.store(provider.storage()).map_err(|e| mls("store signing key", e))?;
        let record = serde_json::json!({
            "v": 1,
            "user": identity.user,
            "device": identity.device,
            "signatureKey": B64.encode(signer.to_public_vec()),
        });
        write_entry(&provider, DEVICE_KEY.to_vec(), record.to_string().into_bytes())?;
        let credential = credential_of(&identity, &signer);
        Ok(Self { identity, provider, signer, credential, groups: HashMap::new(), saved: Saved::default() })
    }

    /// The device as the app last saved it: every entry it wrote and did not delete.
    pub fn restore(entries: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>) -> Result<Self> {
        let provider = OpenMlsRustCrypto::default();
        let state = |what: &str| Error::State(what.to_string());
        let (record, group_ids) = {
            let mut values = provider.storage().values.write().map_err(|_| state("storage lock"))?;
            values.extend(entries);
            let record = values.get(DEVICE_KEY).cloned().ok_or_else(|| state("no device record"))?;
            let ids: Vec<String> = values
                .keys()
                .filter_map(|k| k.strip_prefix(GROUP_PREFIX))
                .map(|id| String::from_utf8(id.to_vec()).map_err(|_| state("a group id is not text")))
                .collect::<Result<_>>()?;
            (record, ids)
        };
        let record: serde_json::Value =
            serde_json::from_slice(&record).map_err(|_| state("the device record is not JSON"))?;
        let field = |key: &str| record.get(key).and_then(|v| v.as_str()).ok_or_else(|| state("device record"));
        let identity = Identity::new(field("user")?, field("device")?)?;
        let public = B64.decode(field("signatureKey")?).map_err(|_| state("device record"))?;
        let signer = SignatureKeyPair::read(provider.storage(), &public, CIPHERSUITE.signature_algorithm())
            .ok_or_else(|| state("the signing key is missing"))?;
        let credential = credential_of(&identity, &signer);

        let mut groups = HashMap::new();
        for id in group_ids {
            let group = MlsGroup::load(provider.storage(), &GroupId::from_slice(id.as_bytes()))
                .map_err(|e| Error::State(format!("group {id}: {e:?}")))?
                .ok_or_else(|| Error::State(format!("group {id} is missing")))?;
            groups.insert(id, group);
        }
        let saved = {
            let values = provider.storage().values.read().map_err(|_| state("storage lock"))?;
            Saved::from_entries(&values)
        };
        Ok(Self { identity, provider, signer, credential, groups, saved })
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// The public signing key: what the server lists for this device.
    pub fn signature_key(&self) -> Vec<u8> {
        self.signer.to_public_vec()
    }

    /// What changed in the state since the last call. Save it before sending anything the
    /// operation produced (see the `store` module).
    pub fn take_changes(&mut self) -> Changes {
        match self.provider.storage().values.read() {
            Ok(values) => self.saved.changes(&values),
            // Only if a thread panicked while writing, which leaves nothing to trust.
            Err(_) => Changes::default(),
        }
    }

    // -- key packages -------------------------------------------------------------------

    /// `count` key packages to publish. Each lets someone add this device to one group
    /// while it is offline, and is used up by the welcome it leads to. They are valid for
    /// 84 days, so the app replaces the ones the server still holds before that.
    pub fn key_packages(&mut self, count: usize) -> Result<Vec<Vec<u8>>> {
        self.key_packages_as(None, count)
    }

    /// Key packages for conversations hosted by another instance (docs/federation.md 9.3):
    /// their credential names this device's instance, `user@domain/device`. With no domain,
    /// the plain ones of [`Self::key_packages`].
    pub fn key_packages_as(&mut self, domain: Option<&str>, count: usize) -> Result<Vec<Vec<u8>>> {
        let credential = self.credential_as(domain)?;
        (0..count).map(|_| self.key_package(false, credential.clone())).collect()
    }

    /// The key package the server hands out when the others ran out. It can be used any
    /// number of times, which is weaker (no fresh key per group), so it is a fallback.
    /// Valid for 84 days like the others: publish a new one well before.
    pub fn last_resort_key_package(&mut self) -> Result<Vec<u8>> {
        self.last_resort_key_package_as(None)
    }

    /// The last-resort key package of the set for conversations hosted elsewhere.
    pub fn last_resort_key_package_as(&mut self, domain: Option<&str>) -> Result<Vec<u8>> {
        let credential = self.credential_as(domain)?;
        self.key_package(true, credential)
    }

    /// This device's credential, or the one naming its instance `domain`.
    fn credential_as(&self, domain: Option<&str>) -> Result<CredentialWithKey> {
        match domain {
            None => Ok(self.credential.clone()),
            Some(domain) => {
                let identity = Identity::remote(&self.identity.user, domain, &self.identity.device)?;
                Ok(credential_of(&identity, &self.signer))
            }
        }
    }

    /// Who this device is in a group: its own leaf's identity (`user@domain/device` in a
    /// conversation hosted by another instance).
    pub fn own_identity(&self, group_id: &str) -> Result<Identity> {
        let group = self.group(group_id)?;
        let leaf = group.own_leaf_node().ok_or(Error::NotAMember)?;
        identity_of(leaf.credential())
    }

    fn key_package(&self, last_resort: bool, credential: CredentialWithKey) -> Result<Vec<u8>> {
        let mut builder = KeyPackage::builder();
        if last_resort {
            // The mark is an extension, which the key package must also declare it
            // understands, or others refuse it as unsupported.
            builder = builder
                .leaf_node_capabilities(Capabilities::new(None, None, Some(&[ExtensionType::LastResort]), None, None))
                .mark_as_last_resort();
        }
        let bundle = builder
            .build(CIPHERSUITE, &self.provider, &self.signer, credential)
            .map_err(|e| mls("key package", e))?;
        bundle.key_package().tls_serialize_detached().map_err(|e| mls("serialize key package", e))
    }

    // -- groups -------------------------------------------------------------------------

    /// The groups this device has state for, sorted.
    pub fn groups(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.groups.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// Starts the group `group_id` (the conversation's id, and a counter if its encryption
    /// was reset) with this device alone in it, in epoch 0.
    pub fn create_group(&mut self, group_id: &str) -> Result<()> {
        check_group_id(group_id)?;
        if self.groups.contains_key(group_id) {
            return Err(Error::Mls(format!("group {group_id} already exists on this device")));
        }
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
        .map_err(|e| mls("create group", e))?;
        self.adopt(group_id.to_string(), group)
    }

    /// Drops everything this device has of the group: after it was removed, or when the
    /// conversation's encryption is reset.
    pub fn forget_group(&mut self, group_id: &str) -> Result<()> {
        let mut group = self.groups.remove(group_id).ok_or_else(|| Error::UnknownGroup(group_id.into()))?;
        group.delete(self.provider.storage()).map_err(|e| mls("delete group", e))?;
        let mut values = self.provider.storage().values.write().map_err(|e| mls("storage lock", e))?;
        values.remove(&group_key(group_id));
        Ok(())
    }

    /// A commit that adds the devices of `key_packages`. Each must be a device the server
    /// lists, with the key it lists: the app never adds a device on a key package's word.
    pub fn add(&mut self, group_id: &str, key_packages: &[Vec<u8>], directory: &Directory) -> Result<Commit> {
        let mut packages = Vec::with_capacity(key_packages.len());
        for bytes in key_packages {
            let package = KeyPackageIn::tls_deserialize_exact(bytes.as_slice())
                .map_err(|e| malformed("key package", e))?
                .validate(self.provider.crypto(), ProtocolVersion::Mls10)
                .map_err(|e| malformed("key package", e))?;
            if package.ciphersuite() != CIPHERSUITE {
                return Err(Error::Malformed("key package of another ciphersuite".into()));
            }
            let member = member_of(package.leaf_node().credential(), package.leaf_node().signature_key().as_slice())?;
            if !directory.vouches_for(&member) {
                return Err(Error::NotInDirectory(member.identity.to_string()));
            }
            packages.push(package);
        }
        let (provider, signer) = (&self.provider, &self.signer);
        let group = active(&mut self.groups, group_id)?;
        let epoch = group.epoch().as_u64();
        let (commit, welcome, info) = group.add_members(provider, signer, &packages).map_err(|e| mls("add", e))?;
        Ok(Commit { commit: bytes_of(&commit)?, welcome: Some(bytes_of(&welcome)?), epoch, group_info: next_info(info)? })
    }

    /// A commit that removes these devices: a revoked session, or every device of a
    /// person who was removed from the conversation.
    pub fn remove(&mut self, group_id: &str, devices: &[Identity]) -> Result<Commit> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = active(&mut self.groups, group_id)?;
        let mut leaves = Vec::with_capacity(devices.len());
        for device in devices {
            let credential = device.to_credential();
            let leaf = group
                .members()
                .find(|m| m.credential.serialized_content() == credential.as_slice())
                .map(|m| m.index)
                .ok_or_else(|| Error::NoSuchMember(device.to_string()))?;
            leaves.push(leaf);
        }
        let epoch = group.epoch().as_u64();
        let (commit, welcome, info) = group.remove_members(provider, signer, &leaves).map_err(|e| mls("remove", e))?;
        Ok(Commit { commit: bytes_of(&commit)?, welcome: opt_bytes(welcome)?, epoch, group_info: next_info(info)? })
    }

    /// A commit that only replaces this device's keys in the group. Done now and then, so
    /// a key stolen earlier stops working (docs/e2ee.md §4.4).
    pub fn refresh(&mut self, group_id: &str) -> Result<Commit> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = active(&mut self.groups, group_id)?;
        let epoch = group.epoch().as_u64();
        let bundle = group
            .self_update(provider, signer, LeafNodeParameters::default())
            .map_err(|e| mls("refresh", e))?;
        let (commit, welcome, info) = bundle.into_contents();
        let welcome = welcome.map(|w| MlsMessageOut::from_welcome(w, ProtocolVersion::Mls10));
        Ok(Commit { commit: bytes_of(&commit)?, welcome: opt_bytes(welcome)?, epoch, group_info: next_info(info)? })
    }

    /// This device asks to leave (signing out). In MLS a member cannot remove itself: the
    /// result is a proposal, which the next member online commits.
    pub fn leave(&mut self, group_id: &str) -> Result<Vec<u8>> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = active(&mut self.groups, group_id)?;
        let proposal = group.leave_group(provider, signer).map_err(|e| mls("leave", e))?;
        bytes_of(&proposal)
    }

    /// Whether someone asked to leave and nobody committed it yet.
    pub fn has_proposals(&self, group_id: &str) -> Result<bool> {
        Ok(self.group(group_id)?.has_pending_proposals())
    }

    /// A commit of the proposals received so far.
    pub fn commit_proposals(&mut self, group_id: &str) -> Result<Commit> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = active(&mut self.groups, group_id)?;
        let epoch = group.epoch().as_u64();
        let (commit, welcome, info) =
            group.commit_to_pending_proposals(provider, signer).map_err(|e| mls("commit", e))?;
        Ok(Commit { commit: bytes_of(&commit)?, welcome: opt_bytes(welcome)?, epoch, group_info: next_info(info)? })
    }

    /// The server accepted this device's pending commit: the group moves to the next
    /// epoch. Returns the new public group information, which the server keeps so a new
    /// device can join (`join_external`).
    pub fn confirm_commit(&mut self, group_id: &str) -> Result<Vec<u8>> {
        let provider = &self.provider;
        let group = group_mut(&mut self.groups, group_id)?;
        if group.pending_commit().is_none() {
            return Err(Error::Mls("no commit is pending".into()));
        }
        group.merge_pending_commit(provider).map_err(|e| mls("confirm commit", e))?;
        self.group_info(group_id)
    }

    /// Whether this device made a commit the server has not answered yet.
    pub fn has_pending_commit(&self, group_id: &str) -> Result<bool> {
        Ok(self.group(group_id)?.pending_commit().is_some())
    }

    /// Another commit won this epoch: drop ours. The app then processes the winner's and,
    /// if what it wanted is still needed, commits again.
    pub fn discard_commit(&mut self, group_id: &str) -> Result<()> {
        let provider = &self.provider;
        let group = group_mut(&mut self.groups, group_id)?;
        group.clear_pending_commit(provider.storage()).map_err(|e| mls("discard commit", e))
    }

    /// The public group information of the current epoch, with the ratchet tree.
    pub fn group_info(&self, group_id: &str) -> Result<Vec<u8>> {
        let group = self.group(group_id)?;
        let info = group
            .export_group_info(self.provider.crypto(), &self.signer, true)
            .map_err(|e| mls("group info", e))?;
        bytes_of(&info)
    }

    /// Joins the group a welcome invites this device to, and returns its id. The app then
    /// runs [`Device::review`] on it: a welcome says who is in the group, not who should be.
    pub fn join(&mut self, welcome: &[u8]) -> Result<String> {
        let message = MlsMessageIn::tls_deserialize_exact(welcome).map_err(|e| malformed("welcome", e))?;
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            return Err(Error::Malformed("not a welcome".into()));
        };
        let staged = StagedWelcome::new_from_welcome(&self.provider, &join_config(), welcome, None)
            .map_err(|e| Error::Unreadable(format!("welcome: {e:?}")))?;
        // Checked before anything is written: joining must not touch a group already here.
        let id = group_name(staged.group_context().group_id())?;
        if self.groups.contains_key(&id) {
            return Err(Error::Mls(format!("group {id} already exists on this device")));
        }
        for member in staged.members() {
            member_of(&member.credential, &member.signature_key)?;
        }
        let group = staged.into_group(&self.provider).map_err(|e| mls("join", e))?;
        self.adopt(id.clone(), group)?;
        Ok(id)
    }

    /// Joins a group nobody invited this device to, with the public group information the
    /// server keeps: how a person's new device gets into their conversations with nobody
    /// else online. The others learn of it from the commit.
    pub fn join_external(&mut self, group_info: &[u8]) -> Result<ExternalJoin> {
        self.join_external_as(group_info, None)
    }

    /// Joins from outside as this device of instance `domain`: in a conversation hosted by
    /// another instance (docs/federation.md 9.3). With no domain, as [`Self::join_external`].
    pub fn join_external_as(&mut self, group_info: &[u8], domain: Option<&str>) -> Result<ExternalJoin> {
        let credential = self.credential_as(domain)?;
        let message = MlsMessageIn::tls_deserialize_exact(group_info).map_err(|e| malformed("group info", e))?;
        let MlsMessageBodyIn::GroupInfo(info) = message.extract() else {
            return Err(Error::Malformed("not a group info".into()));
        };
        let id = group_name(info.group_id())?;
        if self.groups.contains_key(&id) {
            return Err(Error::Mls(format!("group {id} already exists on this device")));
        }
        let epoch = info.epoch().as_u64();
        let (mut group, bundle) = MlsGroup::external_commit_builder()
            .with_config(join_config())
            .build_group(&self.provider, info, credential)
            .map_err(|e| Error::Unreadable(format!("group info: {e:?}")))?
            .load_psks(self.provider.storage())
            .map_err(|e| mls("external join", e))?
            .build(self.provider.rand(), self.provider.crypto(), &self.signer, |_| true)
            .map_err(|e| mls("external commit", e))?
            .finalize(&self.provider)
            .map_err(|e| mls("external commit", e))?;
        group.merge_pending_commit(&self.provider).map_err(|e| mls("external commit", e))?;
        let commit = bytes_of(&bundle.into_commit())?;
        self.adopt(id.clone(), group)?;
        let group_info = self.group_info(&id)?;
        Ok(ExternalJoin { group: id, commit, epoch, group_info })
    }

    /// Takes a group this device just created or joined (the callers made sure it has no
    /// group with this id). Every member must have a valid identity, or the group is
    /// dropped.
    fn adopt(&mut self, id: String, mut group: MlsGroup) -> Result<()> {
        if let Err(e) = members_of(&group) {
            let _ = group.delete(self.provider.storage());
            return Err(e);
        }
        write_entry(&self.provider, group_key(&id), Vec::new())?;
        self.groups.insert(id, group);
        Ok(())
    }

    // -- messages -----------------------------------------------------------------------

    /// Encrypts a message for the group, in its current epoch.
    ///
    /// Refused with [`Error::ProposalsPending`] while someone's request to leave is not
    /// committed: MLS does not let a member write past a proposal it has seen. The app
    /// commits it (`commit_proposals`) and encrypts again.
    pub fn encrypt(&mut self, group_id: &str, envelope: &Envelope) -> Result<Vec<u8>> {
        let plaintext = envelope.to_bytes()?;
        let (provider, signer) = (&self.provider, &self.signer);
        let group = active(&mut self.groups, group_id)?;
        if group.has_pending_proposals() {
            return Err(Error::ProposalsPending);
        }
        let message = group.create_message(provider, signer, &plaintext).map_err(|e| mls("encrypt", e))?;
        bytes_of(&message)
    }

    /// Handles what the server relayed for the group: a message, a commit or a proposal,
    /// in the server's order. An error leaves the group as it was, except that a message
    /// which decrypted but held an invalid envelope cannot be tried again.
    pub fn process(&mut self, group_id: &str, bytes: &[u8]) -> Result<Incoming> {
        let provider = &self.provider;
        let group = active(&mut self.groups, group_id)?;
        let message = MlsMessageIn::tls_deserialize_exact(bytes).map_err(|e| malformed("message", e))?;
        let protocol: ProtocolMessage =
            message.try_into_protocol_message().map_err(|e| malformed("not a group message", e))?;
        if protocol.group_id() != group.group_id() {
            return Err(Error::Malformed("the message is for another group".into()));
        }
        let (message_epoch, group_epoch) = (protocol.epoch().as_u64(), group.epoch().as_u64());
        if message_epoch != group_epoch {
            return Err(Error::WrongEpoch { message: message_epoch, group: group_epoch });
        }

        let processed =
            group.process_message(provider, protocol).map_err(|e| Error::Unreadable(format!("{e:?}")))?;
        if matches!(
            processed.content(),
            ProcessedMessageContent::OwnPrivateMessage | ProcessedMessageContent::OwnPendingCommit
        ) {
            return Ok(Incoming::Own);
        }
        let from = identity_of(processed.credential())?;
        let joined_from_outside = matches!(processed.sender(), Sender::NewMemberCommit);

        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(message) => {
                Ok(Incoming::Message { from, envelope: Envelope::from_bytes(&message.into_bytes())? })
            }
            ProcessedMessageContent::ProposalMessage(proposal) => {
                group.store_pending_proposal(provider.storage(), *proposal).map_err(|e| mls("proposal", e))?;
                Ok(Incoming::Proposal { from })
            }
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                // Read who comes and goes before applying: afterwards the leaves are gone.
                // A device with a malformed identity is refused here, by every honest app
                // alike, so the group does not split over it.
                let mut added = Vec::new();
                for add in staged.add_proposals() {
                    let leaf = add.add_proposal().key_package().leaf_node();
                    added.push(member_of(leaf.credential(), leaf.signature_key().as_slice())?.identity);
                }
                if joined_from_outside {
                    added.push(from.clone());
                }
                let mut removed = Vec::new();
                for remove in staged.remove_proposals() {
                    let leaf = remove.remove_proposal().removed();
                    let member = group.member_at(leaf).ok_or_else(|| Error::Malformed("removes an empty leaf".into()))?;
                    removed.push(member_of(&member.credential, &member.signature_key)?.identity);
                }
                let removed_self = staged.self_removed();
                group.merge_staged_commit(provider, *staged).map_err(|e| mls("apply commit", e))?;
                Ok(Incoming::Commit { from, epoch: group.epoch().as_u64(), added, removed, removed_self })
            }
            other => Err(Error::Malformed(format!("a kind of message this app does not use: {other:?}"))),
        }
    }

    // -- what the app shows and checks ---------------------------------------------------

    pub fn epoch(&self, group_id: &str) -> Result<u64> {
        Ok(self.group(group_id)?.epoch().as_u64())
    }

    /// A secret every member of the group derives alike in its current epoch, and nobody
    /// else (the MLS exporter, RFC 9420 §8.5). A new epoch gives another one.
    pub fn export_secret(&self, group_id: &str, label: &str, context: &[u8], length: usize) -> Result<Vec<u8>> {
        self.group(group_id)?.export_secret(self.provider.crypto(), label, context, length).map_err(|e| mls("export a secret", e))
    }

    /// Whether this device is still in the group (false once its removal was applied).
    pub fn is_member(&self, group_id: &str) -> Result<bool> {
        Ok(self.group(group_id)?.is_active())
    }

    /// The devices in the group, sorted by identity.
    pub fn members(&self, group_id: &str) -> Result<Vec<Member>> {
        members_of(self.group(group_id)?)
    }

    /// The group compared with the server's device list for the people of the
    /// conversation (`users`: their account ids). The MLS group decides who can read; the
    /// server says who should. Where the two differ, the app removes, adds or warns
    /// (docs/e2ee.md §4.4, §6).
    pub fn review(&self, group_id: &str, directory: &Directory, users: &[&str]) -> Result<Review> {
        Ok(identity::review(&self.members(group_id)?, directory, users))
    }

    fn group(&self, group_id: &str) -> Result<&MlsGroup> {
        self.groups.get(group_id).ok_or_else(|| Error::UnknownGroup(group_id.into()))
    }
}

// -- helpers ----------------------------------------------------------------------------

fn group_mut<'a>(groups: &'a mut HashMap<String, MlsGroup>, group_id: &str) -> Result<&'a mut MlsGroup> {
    groups.get_mut(group_id).ok_or_else(|| Error::UnknownGroup(group_id.into()))
}

/// The group, if this device is still in it.
fn active<'a>(groups: &'a mut HashMap<String, MlsGroup>, group_id: &str) -> Result<&'a mut MlsGroup> {
    let group = group_mut(groups, group_id)?;
    if group.is_active() {
        Ok(group)
    } else {
        Err(Error::NotAMember)
    }
}

fn credential_of(identity: &Identity, signer: &SignatureKeyPair) -> CredentialWithKey {
    CredentialWithKey {
        credential: BasicCredential::new(identity.to_credential()).into(),
        signature_key: signer.to_public_vec().into(),
    }
}

/// Who a credential says its device is. Only basic credentials holding `user/device`
/// are accepted.
fn identity_of(credential: &Credential) -> Result<Identity> {
    if credential.credential_type() != CredentialType::Basic {
        return Err(Error::BadIdentity("not a basic credential".into()));
    }
    Identity::from_credential(credential.serialized_content())
}

fn member_of(credential: &Credential, signature_key: &[u8]) -> Result<Member> {
    Ok(Member { identity: identity_of(credential)?, signature_key: signature_key.to_vec() })
}

fn members_of(group: &MlsGroup) -> Result<Vec<Member>> {
    let mut members: Vec<Member> =
        group.members().map(|m| member_of(&m.credential, &m.signature_key)).collect::<Result<_>>()?;
    members.sort_by(|a, b| a.identity.cmp(&b.identity));
    Ok(members)
}

fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder().padding_size(PADDING).use_ratchet_tree_extension(true).build()
}

/// A group id is text the server made: 1 to 128 of `A-Z a-z 0-9 - _ . :`.
fn check_group_id(id: &str) -> Result<()> {
    let ok = !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'));
    if ok {
        Ok(())
    } else {
        Err(Error::Malformed("group id".into()))
    }
}

fn group_name(id: &GroupId) -> Result<String> {
    let name = std::str::from_utf8(id.as_slice()).map_err(|_| Error::Malformed("group id".into()))?;
    check_group_id(name)?;
    Ok(name.to_string())
}

fn group_key(group_id: &str) -> Vec<u8> {
    [GROUP_PREFIX, group_id.as_bytes()].concat()
}

fn write_entry(provider: &OpenMlsRustCrypto, key: Vec<u8>, value: Vec<u8>) -> Result<()> {
    provider.storage().values.write().map_err(|e| mls("storage lock", e))?.insert(key, value);
    Ok(())
}

fn bytes_of(message: &MlsMessageOut) -> Result<Vec<u8>> {
    message.tls_serialize_detached().map_err(|e| mls("serialize", e))
}

fn opt_bytes(message: Option<MlsMessageOut>) -> Result<Option<Vec<u8>>> {
    message.as_ref().map(bytes_of).transpose()
}

/// The group information a commit comes with: the epoch it starts, with what a new
/// device needs to join from outside. Groups are made with the ratchet tree extension,
/// which is what makes OpenMLS produce it.
fn next_info(info: Option<openmls::messages::group_info::GroupInfo>) -> Result<Vec<u8>> {
    let info = info.ok_or_else(|| Error::Mls("the commit came without group information".into()))?;
    bytes_of(&MlsMessageOut::from(info))
}
