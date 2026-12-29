use anyhow::{ensure, Context, Result};
use aws_lc_rs::{
    digest::{digest, SHA256},
    rand::{SecureRandom, SystemRandom},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use rustls::{
    client::ClientConfig,
    crypto::aws_lc_rs::default_provider,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName},
    server::{ServerConfig, WebPkiClientVerifier},
    version::TLS13,
    NamedGroup, RootCertStore,
};
use std::sync::Arc;
use tokio_rustls::{TlsAcceptor, TlsConnector};

pub fn token() -> Result<String> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("system randomness unavailable"))?;
    Ok(B64.encode(bytes))
}
pub fn hash(data: impl AsRef<[u8]>) -> String {
    B64.encode(digest(&SHA256, data.as_ref()).as_ref())
}
pub fn encode(data: impl AsRef<[u8]>) -> String {
    B64.encode(data)
}
pub fn decode(text: &str) -> Result<Vec<u8>> {
    ensure!(text.len() <= 8192, "credential too long");
    B64.decode(text.trim()).context("invalid credential")
}
pub const DOMAIN: &str = "horizon.invalid";
pub fn name() -> ServerName<'static> {
    ServerName::try_from(DOMAIN).expect("fixed DNS name")
}
pub struct Identity {
    pub cert: Vec<u8>,
    key: PrivatePkcs8KeyDer<'static>,
}
impl Identity {
    pub fn new() -> Result<Self> {
        Self::for_host(DOMAIN.to_owned())
    }
    pub(crate) fn for_host(host: String) -> Result<Self> {
        let generated = rcgen::generate_simple_self_signed(vec![host])?;
        Ok(Self {
            cert: generated.cert.der().to_vec(),
            key: generated.signing_key.serialize_der().into(),
        })
    }
    pub fn restore(cert: Vec<u8>, key: Vec<u8>) -> Self {
        Self {
            cert,
            key: key.into(),
        }
    }
    pub fn private_key(&self) -> &[u8] {
        self.key.secret_pkcs8_der()
    }
    pub fn fingerprint(&self) -> String {
        hash(&self.cert)
    }
}
fn provider(strict: bool) -> Result<Arc<rustls::crypto::CryptoProvider>> {
    let mut p = default_provider();
    if strict {
        p.kx_groups
            .retain(|k| k.name() == NamedGroup::X25519MLKEM768);
    }
    ensure!(
        !p.kx_groups.is_empty(),
        "required hybrid key exchange unavailable"
    );
    Ok(Arc::new(p))
}
fn trust(cert: &[u8]) -> Result<RootCertStore> {
    ensure!((128..=2048).contains(&cert.len()), "invalid identity size");
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(cert))?;
    Ok(roots)
}
pub fn acceptor(id: &Identity, client: Option<&[u8]>, strict: bool) -> Result<TlsAcceptor> {
    let p = provider(strict)?;
    let builder =
        ServerConfig::builder_with_provider(p.clone()).with_protocol_versions(&[&TLS13])?;
    let auth = if let Some(cert) = client {
        builder.with_client_cert_verifier(
            WebPkiClientVerifier::builder_with_provider(Arc::new(trust(cert)?), p).build()?,
        )
    } else {
        builder.with_no_client_auth()
    };
    let mut config =
        auth.with_single_cert(vec![id.cert.clone().into()], id.key.clone_key().into())?;
    config.send_tls13_tickets = 0;
    Ok(TlsAcceptor::from(Arc::new(config)))
}
pub fn connector(cert: &[u8], id: Option<&Identity>, strict: bool) -> Result<TlsConnector> {
    let builder = ClientConfig::builder_with_provider(provider(strict)?)
        .with_protocol_versions(&[&TLS13])?
        .with_root_certificates(trust(cert)?);
    let config = if let Some(id) = id {
        builder.with_client_auth_cert(vec![id.cert.clone().into()], id.key.clone_key().into())?
    } else {
        builder.with_no_client_auth()
    };
    Ok(TlsConnector::from(Arc::new(config)))
}
pub fn check_pin(state: &rustls::CommonState, cert: &[u8]) -> Result<()> {
    ensure!(
        state
            .peer_certificates()
            .and_then(|c| c.first())
            .is_some_and(|leaf| leaf.as_ref() == cert),
        "server certificate differs from the configured pin"
    );
    Ok(())
}
pub fn details(state: &rustls::CommonState) -> Result<(String, bool)> {
    let group = state
        .negotiated_key_exchange_group()
        .context("missing key exchange")?
        .name();
    let cipher = state
        .negotiated_cipher_suite()
        .context("missing cipher suite")?
        .suite();
    Ok((
        format!("TLS 1.3  ·  {group:?}  ·  {cipher:?}"),
        group == NamedGroup::X25519MLKEM768,
    ))
}
