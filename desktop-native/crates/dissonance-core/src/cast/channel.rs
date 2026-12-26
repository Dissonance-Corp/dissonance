//! The TLS socket to a Chromecast (port 8009) and the framed messages on it.
//!
//! Chromecasts present a self-signed certificate: there is no chain to check
//! and no name to match, so any certificate is taken (as every Cast sender
//! outside Chrome does). The handshake signatures are still checked against
//! that certificate's key. Only addresses found by mDNS are dialled
//! (`discovery`), never one typed in or handed in from elsewhere.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use super::proto::{frame_len, CastMessage, ProtoError};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// Opens the TLS channel to the device at `addr`.
pub async fn connect(addr: SocketAddr) -> std::io::Result<tokio_rustls::client::TlsStream<TcpStream>> {
    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "cast connect timed out"))??;
    tcp.set_nodelay(true)?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client_config()?));
    tokio::time::timeout(CONNECT_TIMEOUT, connector.connect(ServerName::from(addr.ip()), tcp))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "cast handshake timed out"))?
}

fn client_config() -> std::io::Result<ClientConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(std::io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(SelfSigned(provider)))
        .with_no_client_auth())
}

/// Takes the device's self-signed certificate, but still makes the handshake
/// prove it holds that certificate's key.
#[derive(Debug)]
struct SelfSigned(Arc<CryptoProvider>);

impl ServerCertVerifier for SelfSigned {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Proto(#[from] ProtoError),
}

/// Reads one message (`Ok(None)` at a clean end of the stream).
pub async fn read_message<R: AsyncRead + Unpin>(reader: &mut R) -> Result<Option<CastMessage>, ReadError> {
    let mut header = [0u8; 4];
    match reader.read_exact(&mut header).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let mut body = vec![0u8; frame_len(header)?];
    reader.read_exact(&mut body).await?;
    Ok(Some(CastMessage::decode(&body)?))
}

/// Writes one message.
pub async fn write_message<W: AsyncWrite + Unpin>(writer: &mut W, msg: &CastMessage) -> std::io::Result<()> {
    let frame = msg.to_frame().map_err(std::io::Error::other)?;
    writer.write_all(&frame).await?;
    writer.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn messages_cross_a_stream_whole_and_in_order() {
        let (mut a, mut b) = tokio::io::duplex(256);
        let first = CastMessage::new("sender-0", "receiver-0", "ns", r#"{"type":"PING"}"#.into());
        let second = CastMessage::new("sender-0", "receiver-0", "ns", "y".repeat(1000));
        let (f, s) = (first.clone(), second.clone());
        let writer = tokio::spawn(async move {
            write_message(&mut a, &f).await.unwrap();
            write_message(&mut a, &s).await.unwrap();
        });
        assert_eq!(read_message(&mut b).await.unwrap(), Some(first));
        assert_eq!(read_message(&mut b).await.unwrap(), Some(second));
        writer.await.unwrap();
        assert!(read_message(&mut b).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn an_oversized_frame_is_refused_before_it_is_read() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&1_000_000u32.to_be_bytes()).await.unwrap();
        assert!(matches!(read_message(&mut b).await, Err(ReadError::Proto(ProtoError::TooLarge(1_000_000)))));
    }

    #[test]
    fn the_tls_config_builds() {
        client_config().unwrap();
    }
}
