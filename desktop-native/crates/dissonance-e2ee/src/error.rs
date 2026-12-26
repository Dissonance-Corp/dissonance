//! What can go wrong, in the terms an app acts on.

/// An error of this crate. The text is for logs and never holds message content or keys.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum Error {
    /// The device has no group with this id (never joined, or `forget_group` ran).
    #[error("no group {0} on this device")]
    UnknownGroup(String),

    /// The device was removed from the group: it can neither read nor write there.
    #[error("this device is no longer in the group")]
    NotAMember,

    /// A credential that is not `user/device`. Every honest app produces valid ones, so
    /// this is refused the same way by all of them.
    #[error("not a valid identity: {0}")]
    BadIdentity(String),

    /// A device this app was asked to add is not in the server's device list, or the
    /// list has another signing key for it.
    #[error("{0} is not in the device list, or its key there is different")]
    NotInDirectory(String),

    /// Someone asked to leave and nobody committed it yet. This device has to commit the
    /// request before it can send a message.
    #[error("a request to leave must be committed before sending")]
    ProposalsPending,

    /// A device this app was asked to remove is not in the group.
    #[error("{0} is not in the group")]
    NoSuchMember(String),

    /// The bytes are not what they should be (not MLS, the wrong kind of message, another
    /// ciphersuite).
    #[error("malformed: {0}")]
    Malformed(String),

    /// The message was made in another epoch than the one this device is in. Devices read
    /// the server's sequence in order, so this means something was skipped or sent late.
    #[error("the message is from epoch {message}, the group is in epoch {group}")]
    WrongEpoch { message: u64, group: u64 },

    /// The message is for this epoch but cannot be read: already decrypted once, not
    /// meant for this device, or tampered with.
    #[error("the message cannot be read: {0}")]
    Unreadable(String),

    /// The decrypted content, or the content to send, breaks the envelope's rules.
    #[error("envelope: {0}")]
    Envelope(String),

    /// The saved state handed to `Device::restore` is missing something.
    #[error("saved state: {0}")]
    State(String),

    /// The MLS library refused the operation.
    #[error("mls: {0}")]
    Mls(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn mls(context: &str, e: impl std::fmt::Debug) -> Error {
    Error::Mls(format!("{context}: {e:?}"))
}

pub(crate) fn malformed(context: &str, e: impl std::fmt::Debug) -> Error {
    Error::Malformed(format!("{context}: {e:?}"))
}
