//! Answers each line of the input as `library/tls/tests/compare/ours` does, with rustls.

use std::io::{self, Read, Write};
use std::time::Duration;

use rustls::client::{verify_server_cert_signed_by_trust_anchor, verify_server_name};
#[expect(deprecated, reason = "it has no post-quantum algorithms, and no certificate here asks for one")]
use rustls::crypto::ring::default_provider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{CertificateError, Error, RootCertStore};

fn main() -> io::Result<()> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let mut output = String::new();
    for line in input.lines() {
        output.push_str(&answer(line));
        output.push('\n');
    }
    io::stdout().write_all(output.as_bytes())
}

fn answer(line: &str) -> String {
    let words: Vec<_> = line.split(' ').collect();
    let [authorities, end_entity, intermediates, name, seconds, nanoseconds] = words[..] else {
        panic!("a line has {} words", words.len());
    };
    let Ok(name) = ServerName::try_from(name) else {
        return "NoName".to_owned();
    };
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(certificates(authorities));
    let now = UnixTime::since_unix_epoch(Duration::new(seconds.parse().unwrap(), nanoseconds.parse().unwrap()));
    match verify(
        &roots,
        &certificates(end_entity)[0],
        &certificates(intermediates),
        &name,
        now,
    ) {
        Ok(()) => "Ok".to_owned(),
        Err(Error::InvalidCertificate(CertificateError::Other(error))) => {
            name_of(&format!("{:?}", error.0))
        }
        Err(Error::InvalidCertificate(error)) => name_of(&format!("{error:?}")),
        Err(error) => panic!("{error}"),
    }
}

/// What `WebPkiServerVerifier` does, which takes no store with nobody in it.
fn verify(
    roots: &RootCertStore,
    end_entity: &CertificateDer<'_>,
    intermediates: &[CertificateDer<'_>],
    name: &ServerName<'_>,
    now: UnixTime,
) -> Result<(), Error> {
    let cert = ParsedCertificate::try_from(end_entity)?;
    #[expect(deprecated, reason = "as above")]
    let algorithms = default_provider().signature_verification_algorithms.all;
    verify_server_cert_signed_by_trust_anchor(&cert, roots, intermediates, now, algorithms)?;
    verify_server_name(&cert, name)
}

/// The variant's name, without what it holds and without the word for its holding more than an older one.
fn name_of(debug: &str) -> String {
    let name = debug
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default();
    name.strip_suffix("Context").unwrap_or(name).to_owned()
}

fn certificates(word: &str) -> Vec<CertificateDer<'static>> {
    if word == "-" {
        return Vec::new();
    }
    word.split(',')
        .map(|one| {
            let digits: Vec<_> = one
                .chars()
                .map(|digit| digit.to_digit(16).unwrap() as u8)
                .collect();
            let bytes: Vec<_> = digits
                .chunks(2)
                .map(|pair| pair[0] << 4 | pair[1])
                .collect();
            CertificateDer::from(bytes)
        })
        .collect()
}
