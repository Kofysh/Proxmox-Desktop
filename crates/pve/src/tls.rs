use std::sync::{Arc, Mutex};
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as TlsError, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use sha2::{Digest, Sha256};

#[derive(Debug)]
enum Mode {
    Probe(Arc<Mutex<Option<Vec<u8>>>>),
    Pin(String),
}

#[derive(Debug)]
struct Verifier {
    mode: Mode,
    algorithms: WebPkiSupportedAlgorithms,
}

fn fingerprint(cert: &[u8]) -> String {
    Sha256::digest(cert).iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":")
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self, leaf: &CertificateDer<'_>, _: &[CertificateDer<'_>],
        _: &ServerName<'_>, _: &[u8], _: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let presented = fingerprint(leaf.as_ref());
        match &self.mode {
            Mode::Probe(slot) => {
                if let Ok(mut slot) = slot.lock() { *slot = Some(leaf.as_ref().to_vec()); }
                // Stop during the handshake. No HTTP request or credential can be sent.
                Err(TlsError::General("Certificate inspection".into()))
            }
            Mode::Pin(expected) if expected == &presented => Ok(ServerCertVerified::assertion()),
            Mode::Pin(_) => Err(TlsError::General("Server certificate fingerprint changed".into())),
        }
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signature: &DigitallySignedStruct)
        -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(message, cert, signature, &self.algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signature: &DigitallySignedStruct)
        -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(message, cert, signature, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

fn config(mode: Mode) -> Result<ClientConfig, super::Error> {
    let provider = rustls::crypto::ring::default_provider();
    let algorithms = provider.signature_verification_algorithms;
    Ok(ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions().map_err(|_| super::Error::InvalidCertificate)?
        .dangerous().with_custom_certificate_verifier(Arc::new(Verifier { mode, algorithms }))
        .with_no_client_auth())
}

pub(crate) fn pinned(expected: &str) -> Result<ClientConfig, super::Error> {
    if expected.len() != 95 || !expected.split(':').all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_hexdigit()))
        || expected != expected.to_ascii_uppercase() {
        return Err(super::Error::InvalidCertificate);
    }
    config(Mode::Pin(expected.to_owned()))
}

fn inspect_certificate_der(base: &str) -> Option<Vec<u8>> {
    let base = super::api_base(base).ok()?;
    let slot = Arc::new(Mutex::new(None));
    let tls = config(Mode::Probe(slot.clone())).ok()?;
    let http = super::http_builder().use_preconfigured_tls(tls).build().ok()?;
    let _ = http.get(super::endpoint(&base, &["version"])).send();
    let observed = slot.lock().ok()?.take();
    observed
}

pub fn inspect_certificate(base: &str) -> Option<String> {
    inspect_certificate_der(base).map(|der| fingerprint(&der))
}

/// Returns the exact certificate approved by the operator, without sending credentials.
pub fn approved_certificate(base: &str, expected: &str) -> Result<Vec<u8>, super::Error> {
    let der = inspect_certificate_der(base).ok_or(super::Error::InvalidCertificate)?;
    if fingerprint(&der) != expected { return Err(super::Error::InvalidCertificate); }
    Ok(der)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_accepts_only_the_exact_leaf_and_probe_never_accepts() {
        let cert = CertificateDer::from(b"example certificate".as_slice());
        let different = CertificateDer::from(b"different certificate".as_slice());
        let name = ServerName::try_from("pve.example").unwrap();
        let now = UnixTime::now();
        let algorithms = rustls::crypto::ring::default_provider().signature_verification_algorithms;
        let verifier = Verifier { mode: Mode::Pin(fingerprint(cert.as_ref())), algorithms };
        assert!(verifier.verify_server_cert(&cert, &[], &name, &[], now).is_ok());
        assert!(verifier.verify_server_cert(&different, &[], &name, &[], now).is_err());
        let slot = Arc::new(Mutex::new(None));
        let probe = Verifier { mode: Mode::Probe(slot.clone()), algorithms };
        assert!(probe.verify_server_cert(&cert, &[], &name, &[], now).is_err());
        assert_eq!(*slot.lock().unwrap(), Some(cert.as_ref().to_vec()));
        assert!(pinned("invalid").is_err());
    }
    #[test]
    fn self_signed_handshake_rejects_untrusted_and_rotated_certificates() {
        use rustls::{ServerConfig, ServerConnection, StreamOwned, pki_types::{PrivateKeyDer, pem::PemObject}};
        use std::{io::{Read, Write}, net::TcpListener, time::Duration};
        let (Ok(cert_path), Ok(key_path)) = (std::env::var("PVE_TLS_FIXTURE_CERT"), std::env::var("PVE_TLS_FIXTURE_KEY")) else {
            // Generated by the Linux CI job, never taken from a deployed server.
            return;
        };
        let cert = CertificateDer::from_pem_file(cert_path).unwrap();
        let key = PrivateKeyDer::from_pem_file(key_path).unwrap();
        let expected = fingerprint(cert.as_ref());
        let provider = rustls::crypto::ring::default_provider();
        let config = Arc::new(ServerConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions().unwrap().with_no_client_auth()
            .with_single_cert(vec![cert], key).unwrap());

        let serve = || {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let origin = format!("https://{}", listener.local_addr().unwrap());
            let config = config.clone();
            let worker = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
                stream.set_write_timeout(Some(Duration::from_secs(8))).unwrap();
                let mut stream = StreamOwned::new(ServerConnection::new(config).unwrap(), stream);
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                while request.len() < 4096 && !request.ends_with(b"\r\n\r\n") {
                    match stream.read(&mut byte) {
                        Ok(1) => request.push(byte[0]),
                        _ => break,
                    }
                }
                if !request.is_empty() {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
                    let _ = stream.flush();
                }
                request
            });
            (origin, worker)
        };
        let request = |origin: &str, pin: Option<&str>| {
            let mut builder = super::super::http_builder().no_proxy();
            if let Some(pin) = pin { builder = builder.use_preconfigured_tls(pinned(pin).unwrap()); }
            builder.build().unwrap().get(origin).header("Authorization", "PVEAPIToken=test-only").send()
        };
        let (origin, worker) = serve();
        assert!(request(&origin, None).is_err());
        assert!(worker.join().unwrap().is_empty());

        let (origin, worker) = serve();
        assert_eq!(inspect_certificate(&origin).as_deref(), Some(expected.as_str()));
        assert!(worker.join().unwrap().is_empty());

        let (origin, worker) = serve();
        let different = "00:".repeat(31) + "00";
        assert!(request(&origin, Some(&different)).is_err());
        assert!(worker.join().unwrap().is_empty());

        let (origin, worker) = serve();
        assert!(request(&origin, Some(&expected)).unwrap().status().is_success());
        assert!(String::from_utf8_lossy(&worker.join().unwrap()).contains("PVEAPIToken=test-only"));
    }

}
