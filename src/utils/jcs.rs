use serde::Serialize;
use serde_json::Error as SerdeJsonError;
use sha2::{Digest, Sha256};
use std::fmt;

#[derive(Debug)]
pub enum CanonicalError {
    Serialization(SerdeJsonError),
}

impl fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CanonicalError::Serialization(err) => write!(f, "failed to canonicalize JSON: {err}"),
        }
    }
}

impl std::error::Error for CanonicalError {}

impl From<SerdeJsonError> for CanonicalError {
    fn from(value: SerdeJsonError) -> Self {
        CanonicalError::Serialization(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecSignature {
    full: String,
    short: String,
}

impl SpecSignature {
    pub fn full(&self) -> &str {
        &self.full
    }

    pub fn short(&self) -> &str {
        &self.short
    }
}

pub fn canonicalize<T>(value: &T) -> Result<String, CanonicalError>
where
    T: Serialize + ?Sized,
{
    serde_jcs::to_string(value).map_err(CanonicalError::from)
}

pub fn sha256_jcs<T>(value: &T) -> Result<SpecSignature, CanonicalError>
where
    T: Serialize + ?Sized,
{
    let canonical = canonicalize(value)?;
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    let digest = hasher.finalize();
    let hex = hex_encode(&digest);
    let full = format!("sha256:{hex}");
    let short = hex[..8].to_string();
    Ok(SpecSignature { full, short })
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut buf = vec![0u8; bytes.len() * 2];
    for (i, &byte) in bytes.iter().enumerate() {
        buf[i * 2] = HEX[(byte >> 4) as usize];
        buf[i * 2 + 1] = HEX[(byte & 0x0f) as usize];
    }
    String::from_utf8(buf).expect("hex characters are valid UTF-8")
}

#[cfg(test)]
mod tests {
    use super::{canonicalize, sha256_jcs};
    use serde_json::json;

    #[test]
    fn canonicalization_orders_keys() {
        let value = json!({
            "b": 2,
            "a": {
                "d": [3, 2, 1],
                "c": true
            }
        });

        let canonical = canonicalize(&value).expect("canonicalization succeeds");
        assert_eq!(canonical, r#"{"a":{"c":true,"d":[3,2,1]},"b":2}"#);
    }

    #[test]
    fn identical_inputs_produce_same_signature() {
        let value = json!({ "intent_label": "map bgpd module structure", "spec": { "depth": 2 } });
        let sig1 = sha256_jcs(&value).expect("hash succeeds");
        let sig2 = sha256_jcs(&value).expect("hash succeeds");
        assert_eq!(sig1, sig2);
        assert!(sig1.full().starts_with("sha256:"));
        assert_eq!(sig1.short().len(), 8);
    }

    #[test]
    fn different_inputs_produce_different_signature() {
        let left = json!({ "intent_label": "map bgpd module structure" });
        let right = json!({ "intent_label": "trace decision path" });
        let sig_left = sha256_jcs(&left).expect("hash succeeds");
        let sig_right = sha256_jcs(&right).expect("hash succeeds");
        assert_ne!(sig_left, sig_right);
    }
}
