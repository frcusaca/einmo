//! (`EIMP-02` prototype.) Verifying OpenSSH signatures (`SSHSIG`), the
//! format `ssh-keygen -Y sign` writes — including those made by a FIDO
//! security key (`sk-ssh-ed25519@openssh.com`), whose signed data carries
//! the authenticator's **user-presence** and **user-verification** flags.
//!
//! Nothing here is einmo's invention. The formats are OpenSSH's
//! `PROTOCOL.sshsig` and `PROTOCOL.u2f`:
//!
//! ```text
//! signature file   "SSHSIG" uint32(1) string(publickey) string(namespace)
//!                  string(reserved) string(hash_algorithm) string(signature)
//! what is signed   "SSHSIG" string(namespace) string(reserved)
//!                  string(hash_algorithm) string(H(message))
//!
//! ssh-ed25519 key        string("ssh-ed25519") string(public)
//! ssh-ed25519 signature  string("ssh-ed25519") string(sig)
//!                        — Ed25519 over what is signed
//!
//! security key           string("sk-ssh-ed25519@openssh.com") string(public)
//!                        string(application)
//! its signature          string("sk-ssh-ed25519@openssh.com") string(sig)
//!                        byte(flags) uint32(counter)
//!                        — Ed25519 over SHA256(application) ‖ flags ‖
//!                          counter ‖ SHA256(what is signed)
//! ```
//!
//! einmo only **verifies**. Signing is done by OpenSSH with the reviewer's
//! device. [`SoftwareAuthenticator`] produces the same bytes from a key in
//! memory, for tests and demonstrations: it is not a device and proves
//! nobody's presence.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use sha2::{Digest as _, Sha256, Sha512};

use crate::error::{EinmoError, Result};

const PLAIN: &str = "ssh-ed25519";
const SECURITY_KEY: &str = "sk-ssh-ed25519@openssh.com";
const MAGIC: &[u8; 6] = b"SSHSIG";
const HASH: &str = "sha512";
const BEGIN: &str = "-----BEGIN SSH SIGNATURE-----";
const END: &str = "-----END SSH SIGNATURE-----";

/// The authenticator's user-presence flag: someone touched the device.
pub const FLAG_USER_PRESENT: u8 = 0x01;
/// The authenticator's user-verification flag: a PIN or biometric.
pub const FLAG_USER_VERIFIED: u8 = 0x04;

fn refuse<T>(why: impl Into<String>) -> Result<T> {
    Err(EinmoError::Verification(why.into()))
}

/// Reads SSH wire values from a byte slice.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        if self.rest.len() < count {
            return refuse("SSH data ends early");
        }
        let (head, tail) = self.rest.split_at(count);
        self.rest = tail;
        Ok(head)
    }

    fn u32(&mut self) -> Result<u32> {
        let raw: [u8; 4] = self.take(4)?.try_into().expect("four bytes were taken");
        Ok(u32::from_be_bytes(raw))
    }

    fn string(&mut self) -> Result<&'a [u8]> {
        let length = self.u32()? as usize;
        self.take(length)
    }

    fn finish(self) -> Result<()> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            refuse("SSH data has bytes after its end")
        }
    }
}

fn put_string(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
}

/// An OpenSSH Ed25519 public key: an ordinary one, or a security key's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatorKey {
    public: [u8; 32],
    /// `Some` for a security key: the application string its signatures
    /// are bound to (usually `ssh:`).
    application: Option<Vec<u8>>,
}

impl AuthenticatorKey {
    /// Read the one-line form `ssh-keygen` writes to a `.pub` file:
    /// `<type> <base64> [comment]`.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Verification`] for any other key type, or a
    /// line whose parts disagree.
    pub fn from_openssh_line(line: &str) -> Result<Self> {
        let mut parts = line.split_whitespace();
        let (Some(named), Some(encoded)) = (parts.next(), parts.next()) else {
            return refuse("not an OpenSSH public key line");
        };
        let blob = B64
            .decode(encoded)
            .or_else(|_| refuse("the public key is not base64"))?;
        let key = Self::from_blob(&blob)?;
        if key.type_name() != named {
            return refuse("the public key line names one type and holds another");
        }
        Ok(key)
    }

    fn from_blob(blob: &[u8]) -> Result<Self> {
        let mut reader = Reader { rest: blob };
        let kind = reader.string()?;
        let public: [u8; 32] = reader
            .string()?
            .try_into()
            .or_else(|_| refuse("the public key is not 32 bytes"))?;
        let application = if kind == SECURITY_KEY.as_bytes() {
            Some(reader.string()?.to_vec())
        } else if kind == PLAIN.as_bytes() {
            None
        } else {
            return refuse(format!(
                "the key is a {}: einmo reads {PLAIN} and {SECURITY_KEY}",
                String::from_utf8_lossy(kind)
            ));
        };
        reader.finish()?;
        Ok(AuthenticatorKey {
            public,
            application,
        })
    }

    fn blob(&self) -> Vec<u8> {
        let mut blob = Vec::new();
        put_string(&mut blob, self.type_name().as_bytes());
        put_string(&mut blob, &self.public);
        if let Some(application) = &self.application {
            put_string(&mut blob, application);
        }
        blob
    }

    fn type_name(&self) -> &'static str {
        if self.application.is_some() {
            SECURITY_KEY
        } else {
            PLAIN
        }
    }

    /// The one-line form, without a comment. One key has one such line.
    #[must_use]
    pub fn to_openssh_line(&self) -> String {
        format!("{} {}", self.type_name(), B64.encode(self.blob()))
    }

    /// Whether this is a security key's public key. What kind of thing
    /// actually holds the private half, the key cannot say.
    #[must_use]
    pub fn is_security_key(&self) -> bool {
        self.application.is_some()
    }
}

/// What a verified signature says about how it was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assertion {
    /// The authenticator's flags byte, as signed. `None` for an ordinary
    /// key, which has no such thing.
    pub flags: Option<u8>,
    /// The authenticator's signature counter, as signed.
    pub counter: Option<u32>,
}

impl Assertion {
    /// The signed user-presence flag.
    #[must_use]
    pub fn user_present(&self) -> bool {
        self.flags
            .is_some_and(|flags| flags & FLAG_USER_PRESENT != 0)
    }

    /// The signed user-verification flag.
    #[must_use]
    pub fn user_verified(&self) -> bool {
        self.flags
            .is_some_and(|flags| flags & FLAG_USER_VERIFIED != 0)
    }
}

/// The bytes an `SSHSIG` signature covers for `message`.
fn signed_data(namespace: &str, message: &[u8]) -> Vec<u8> {
    let mut data = Vec::from(MAGIC.as_slice());
    put_string(&mut data, namespace.as_bytes());
    put_string(&mut data, b"");
    put_string(&mut data, HASH.as_bytes());
    put_string(&mut data, &Sha512::digest(message));
    data
}

/// What a security key signs: the application's hash, its flags and
/// counter, and the hash of the data.
fn security_key_data(application: &[u8], flags: u8, counter: u32, data: &[u8]) -> Vec<u8> {
    let mut signed = Vec::with_capacity(32 + 1 + 4 + 32);
    signed.extend_from_slice(&Sha256::digest(application));
    signed.push(flags);
    signed.extend_from_slice(&counter.to_be_bytes());
    signed.extend_from_slice(&Sha256::digest(data));
    signed
}

fn unarmor(armored: &str) -> Result<Vec<u8>> {
    let mut lines = armored
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    if lines.next() != Some(BEGIN) {
        return refuse("not an SSH signature: it does not begin with the SSH SIGNATURE line");
    }
    let mut encoded = String::new();
    let mut ended = false;
    for line in lines {
        if ended {
            return refuse("text follows the end of the SSH signature");
        }
        if line == END {
            ended = true;
        } else {
            encoded.push_str(line);
        }
    }
    if !ended {
        return refuse("the SSH signature has no end line");
    }
    B64.decode(encoded)
        .or_else(|_| refuse("the SSH signature is not base64"))
}

/// Verify `armored` — the text of a `.sig` file from `ssh-keygen -Y sign` —
/// as `key`'s signature over `message` in `namespace`.
///
/// The flags and counter returned are read from the signed data: changing
/// them in the file breaks the signature.
///
/// # Errors
///
/// Returns [`EinmoError::Verification`] if the text is not an SSH
/// signature in the form einmo reads, was made by another key, in another
/// namespace, with another hash, or over another message.
pub fn verify(
    armored: &str,
    key: &AuthenticatorKey,
    namespace: &str,
    message: &[u8],
) -> Result<Assertion> {
    let blob = unarmor(armored)?;
    let mut reader = Reader { rest: &blob };
    if reader.take(MAGIC.len())? != MAGIC || reader.u32()? != 1 {
        return refuse("not a version 1 SSH signature");
    }
    let signer = AuthenticatorKey::from_blob(reader.string()?)?;
    if &signer != key {
        return refuse("the SSH signature was made by another key");
    }
    if reader.string()? != namespace.as_bytes() {
        return refuse(format!(
            "the SSH signature was not made in the namespace {namespace:?}"
        ));
    }
    if !reader.string()?.is_empty() {
        return refuse("the SSH signature uses a reserved field einmo does not know");
    }
    if reader.string()? != HASH.as_bytes() {
        return refuse(format!("the SSH signature does not use {HASH}"));
    }
    let signature_blob = reader.string()?;
    reader.finish()?;

    let mut reader = Reader {
        rest: signature_blob,
    };
    if reader.string()? != key.type_name().as_bytes() {
        return refuse("the SSH signature is of another type than its key");
    }
    let Ok(signature) = Signature::from_slice(reader.string()?) else {
        return refuse("the SSH signature is not an Ed25519 signature");
    };
    let data = signed_data(namespace, message);
    let (signed, assertion) = match &key.application {
        None => (
            data,
            Assertion {
                flags: None,
                counter: None,
            },
        ),
        Some(application) => {
            let flags = reader.take(1)?[0];
            let counter = reader.u32()?;
            (
                security_key_data(application, flags, counter, &data),
                Assertion {
                    flags: Some(flags),
                    counter: Some(counter),
                },
            )
        }
    };
    reader.finish()?;
    let Ok(verifying) = VerifyingKey::from_bytes(&key.public) else {
        return refuse("the public key is not an Ed25519 key");
    };
    if verifying.verify_strict(&signed, &signature).is_err() {
        return refuse("the SSH signature does not verify over this message");
    }
    Ok(assertion)
}

/// A key in memory that signs as a security key would, with whatever flags
/// it is told to claim. **For tests and demonstrations.** It is software:
/// it proves nobody's presence, and a device enrolled from it is to be
/// enrolled as software.
pub struct SoftwareAuthenticator {
    signing: SigningKey,
    application: Vec<u8>,
}

impl std::fmt::Debug for SoftwareAuthenticator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoftwareAuthenticator")
            .field("key", &"<redacted>")
            .finish()
    }
}

impl SoftwareAuthenticator {
    /// The authenticator whose private key is `seed`.
    #[must_use]
    pub fn from_seed(seed: [u8; 32]) -> Self {
        SoftwareAuthenticator {
            signing: SigningKey::from_bytes(&seed),
            application: b"ssh:".to_vec(),
        }
    }

    /// Its public key, as a security key's.
    #[must_use]
    pub fn key(&self) -> AuthenticatorKey {
        AuthenticatorKey {
            public: self.signing.verifying_key().to_bytes(),
            application: Some(self.application.clone()),
        }
    }

    /// Sign `message` in `namespace`, claiming `flags` and `counter`, in
    /// the armored form `ssh-keygen -Y sign` writes.
    #[must_use]
    pub fn sign(&self, namespace: &str, message: &[u8], flags: u8, counter: u32) -> String {
        let data = signed_data(namespace, message);
        let signed = security_key_data(&self.application, flags, counter, &data);
        let signature = self.signing.sign(&signed);

        let mut signature_blob = Vec::new();
        put_string(&mut signature_blob, SECURITY_KEY.as_bytes());
        put_string(&mut signature_blob, &signature.to_bytes());
        signature_blob.push(flags);
        signature_blob.extend_from_slice(&counter.to_be_bytes());

        let mut blob = Vec::from(MAGIC.as_slice());
        blob.extend_from_slice(&1u32.to_be_bytes());
        put_string(&mut blob, &self.key().blob());
        put_string(&mut blob, namespace.as_bytes());
        put_string(&mut blob, b"");
        put_string(&mut blob, HASH.as_bytes());
        put_string(&mut blob, &signature_blob);

        let encoded = B64.encode(blob);
        let mut armored = format!("{BEGIN}\n");
        for line in encoded.as_bytes().chunks(70) {
            armored.push_str(std::str::from_utf8(line).expect("base64 is ASCII"));
            armored.push('\n');
        }
        armored.push_str(END);
        armored.push('\n');
        armored
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const NAMESPACE: &str = "einmo-test";
    const TOUCHED: u8 = FLAG_USER_PRESENT;

    fn authenticator() -> SoftwareAuthenticator {
        SoftwareAuthenticator::from_seed([7; 32])
    }

    #[test]
    fn a_security_key_signature_verifies_and_reports_its_signed_flags() {
        let device = authenticator();
        let key = device.key();
        assert!(key.is_security_key());
        let line = key.to_openssh_line();
        assert!(
            line.starts_with("sk-ssh-ed25519@openssh.com AAAA"),
            "{line}"
        );
        assert_eq!(AuthenticatorKey::from_openssh_line(&line).unwrap(), key);
        assert_eq!(
            AuthenticatorKey::from_openssh_line(&format!("{line} a comment")).unwrap(),
            key
        );

        let touched = device.sign(NAMESPACE, b"the message", TOUCHED, 41);
        let assertion = verify(&touched, &key, NAMESPACE, b"the message").unwrap();
        assert!(assertion.user_present());
        assert!(!assertion.user_verified());
        assert_eq!(assertion.counter, Some(41));

        let unlocked = device.sign(
            NAMESPACE,
            b"the message",
            FLAG_USER_PRESENT | FLAG_USER_VERIFIED,
            42,
        );
        let assertion = verify(&unlocked, &key, NAMESPACE, b"the message").unwrap();
        assert!(assertion.user_present() && assertion.user_verified());

        let untouched = device.sign(NAMESPACE, b"the message", 0, 43);
        let assertion = verify(&untouched, &key, NAMESPACE, b"the message").unwrap();
        assert!(
            !assertion.user_present(),
            "a signature made without a touch says so"
        );
    }

    #[test]
    fn a_signature_is_for_one_key_one_namespace_and_one_message() {
        let device = authenticator();
        let key = device.key();
        let signature = device.sign(NAMESPACE, b"the message", TOUCHED, 1);
        let other = SoftwareAuthenticator::from_seed([8; 32]).key();
        assert!(verify(&signature, &other, NAMESPACE, b"the message").is_err());
        assert!(verify(&signature, &key, "another", b"the message").is_err());
        assert!(verify(&signature, &key, NAMESPACE, b"the massage").is_err());
        assert!(verify("not a signature", &key, NAMESPACE, b"the message").is_err());
        assert!(
            verify(
                &format!("{signature}more\n"),
                &key,
                NAMESPACE,
                b"the message"
            )
            .is_err()
        );
    }

    /// The flags are part of what the device signed: setting the
    /// user-presence bit in the stored signature does not raise the level,
    /// it breaks the signature. The same for the counter.
    #[test]
    fn the_flags_and_counter_cannot_be_changed_in_the_file() {
        let device = authenticator();
        let key = device.key();
        let untouched = device.sign(NAMESPACE, b"the message", 0, 9);
        let mut blob = unarmor(&untouched).unwrap();
        // The signature blob ends: flags (1 byte), counter (4 bytes).
        let flags_at = blob.len() - 5;
        assert_eq!(blob[flags_at], 0);
        let rearmor = |blob: &[u8]| format!("{BEGIN}\n{}\n{END}\n", B64.encode(blob));
        assert!(verify(&rearmor(&blob), &key, NAMESPACE, b"the message").is_ok());
        blob[flags_at] = FLAG_USER_PRESENT;
        assert!(verify(&rearmor(&blob), &key, NAMESPACE, b"the message").is_err());
        blob[flags_at] = 0;
        *blob.last_mut().unwrap() ^= 1;
        assert!(verify(&rearmor(&blob), &key, NAMESPACE, b"the message").is_err());
    }

    #[test]
    fn a_key_of_another_type_or_shape_is_refused() {
        for line in [
            "",
            "ssh-ed25519",
            "ssh-ed25519 !!!!",
            // An RSA key's type inside an ed25519 line.
            "ssh-ed25519 AAAAB3NzaC1yc2EAAAADAQABAAAAAQ==",
        ] {
            assert!(
                AuthenticatorKey::from_openssh_line(line).is_err(),
                "{line:?}"
            );
        }
        // The line's type and the blob's type must agree.
        let line = authenticator().key().to_openssh_line();
        let crossed = line.replacen("sk-ssh-ed25519@openssh.com", "ssh-ed25519", 1);
        assert!(AuthenticatorKey::from_openssh_line(&crossed).is_err());
    }

    fn ssh_keygen(
        args: &[&str],
        dir: &std::path::Path,
        stdin: &[u8],
    ) -> Option<std::process::Output> {
        use std::io::Write as _;
        let mut child = Command::new("ssh-keygen")
            .args(args)
            .current_dir(dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        child.stdin.take()?.write_all(stdin).ok()?;
        child.wait_with_output().ok()
    }

    /// OpenSSH itself accepts what the software authenticator signs: the
    /// bytes einmo verifies are the bytes `ssh-keygen -Y verify` verifies.
    /// (Runs only where `ssh-keygen` is installed.)
    #[test]
    fn openssh_verifies_what_the_software_authenticator_signs() {
        let dir = tempfile::tempdir().unwrap();
        if ssh_keygen(
            &["-Y", "check-novalidate", "-n", "x", "-s", "none"],
            dir.path(),
            b"",
        )
        .is_none()
        {
            eprintln!("ssh-keygen is not installed: interoperation not checked");
            return;
        }
        let device = authenticator();
        let signature = device.sign(NAMESPACE, b"the message\n", TOUCHED, 5);
        std::fs::write(dir.path().join("message.sig"), &signature).unwrap();
        std::fs::write(
            dir.path().join("allowed"),
            format!("reviewer {}\n", device.key().to_openssh_line()),
        )
        .unwrap();
        let verify_with = |message: &[u8]| {
            ssh_keygen(
                &[
                    "-Y",
                    "verify",
                    "-f",
                    "allowed",
                    "-I",
                    "reviewer",
                    "-n",
                    NAMESPACE,
                    "-s",
                    "message.sig",
                ],
                dir.path(),
                message,
            )
            .unwrap()
        };
        let good = verify_with(b"the message\n");
        assert!(
            good.status.success(),
            "{}{}",
            String::from_utf8_lossy(&good.stdout),
            String::from_utf8_lossy(&good.stderr)
        );
        assert!(!verify_with(b"another message\n").status.success());
    }

    /// And einmo accepts what OpenSSH signs: an ordinary Ed25519 key made
    /// and used by `ssh-keygen`. (Runs only where it is installed.)
    #[test]
    fn einmo_verifies_what_openssh_signs() {
        let dir = tempfile::tempdir().unwrap();
        let made = ssh_keygen(
            &["-q", "-t", "ed25519", "-N", "", "-C", "test", "-f", "key"],
            dir.path(),
            b"",
        );
        let Some(made) = made else {
            eprintln!("ssh-keygen is not installed: interoperation not checked");
            return;
        };
        assert!(
            made.status.success(),
            "{}",
            String::from_utf8_lossy(&made.stderr)
        );
        std::fs::write(dir.path().join("message"), b"the message\n").unwrap();
        let signed = ssh_keygen(
            &["-Y", "sign", "-f", "key", "-n", NAMESPACE, "message"],
            dir.path(),
            b"",
        )
        .unwrap();
        assert!(
            signed.status.success(),
            "{}",
            String::from_utf8_lossy(&signed.stderr)
        );
        let line = std::fs::read_to_string(dir.path().join("key.pub")).unwrap();
        let key = AuthenticatorKey::from_openssh_line(&line).unwrap();
        assert!(!key.is_security_key());
        let signature = std::fs::read_to_string(dir.path().join("message.sig")).unwrap();
        let assertion = verify(&signature, &key, NAMESPACE, b"the message\n").unwrap();
        assert_eq!(assertion.flags, None);
        assert!(
            !assertion.user_present(),
            "an ordinary key says nothing of presence"
        );
        assert!(verify(&signature, &key, NAMESPACE, b"another message\n").is_err());
        assert!(verify(&signature, &key, "another", b"the message\n").is_err());
    }
}
