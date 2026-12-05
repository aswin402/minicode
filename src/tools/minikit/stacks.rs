use serde::{Deserialize, Deserializer, Serialize, Serializer};

mod opt_base64_bytes {
    use super::*;

    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    fn encode(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = if chunk.len() > 1 {
                u32::from(chunk[1])
            } else {
                0
            };
            let b2 = if chunk.len() > 2 {
                u32::from(chunk[2])
            } else {
                0
            };
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
            out.push(ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
            if chunk.len() > 1 {
                out.push(ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(ALPHABET[(triple & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    fn decode(input: &str) -> std::result::Result<Vec<u8>, String> {
        let mut vals: Vec<u8> = Vec::with_capacity(input.len());
        let mut pad = 0usize;
        for b in input.bytes() {
            if b.is_ascii_whitespace() {
                continue;
            }
            if b == b'=' {
                pad += 1;
                vals.push(0);
                continue;
            }
            let v = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return Err(format!("invalid base64 byte: {}", b)),
            };
            vals.push(v);
        }
        if !vals.len().is_multiple_of(4) {
            return Err("invalid base64 length".to_string());
        }
        let mut out = Vec::with_capacity((vals.len() / 4) * 3);
        for chunk in vals.as_chunks::<4>().0 {
            let triple = (u32::from(chunk[0]) << 18)
                | (u32::from(chunk[1]) << 12)
                | (u32::from(chunk[2]) << 6)
                | u32::from(chunk[3]);
            out.push(((triple >> 16) & 0xff) as u8);
            out.push(((triple >> 8) & 0xff) as u8);
            out.push((triple & 0xff) as u8);
        }
        for _ in 0..pad.min(2) {
            out.pop();
        }
        Ok(out)
    }

    pub fn serialize<S>(
        opt: &Option<Vec<u8>>,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match opt {
            Some(bytes) => serializer.serialize_some(&encode(bytes)),
            None => serializer.serialize_none(),
        }
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Base64OrBytes {
        Base64(String),
        LegacyBytes(Vec<u8>),
    }

    pub fn deserialize<'de, D>(deserializer: D) -> std::result::Result<Option<Vec<u8>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let opt = Option::<Base64OrBytes>::deserialize(deserializer)?;
        match opt {
            None => Ok(None),
            Some(Base64OrBytes::LegacyBytes(bytes)) => Ok(Some(bytes)),
            Some(Base64OrBytes::Base64(s)) => {
                decode(&s).map(Some).map_err(serde::de::Error::custom)
            }
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StackFile {
    pub path: String,
    pub content: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "opt_base64_bytes"
    )]
    pub binary_content: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StackHook {
    pub command: String,
    pub description: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Stack {
    pub name: String,
    pub runtime: String,
    pub description: String,
    pub packages: Vec<String>,
    pub dev_packages: Vec<String>,
    #[serde(default)]
    pub transitive_packages: Vec<String>,
    pub files: Vec<StackFile>,
    #[serde(default)]
    pub hooks: Vec<StackHook>,
}

#[path = "templates/layers.rs"]
pub mod layers;

#[path = "templates/builtin/mod.rs"]
pub mod builtin;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stack_file_binary_base64_roundtrip_and_legacy_compat() {
        let sf = StackFile {
            path: "favicon.ico".to_string(),
            content: String::new(),
            binary_content: Some(vec![0, 1, 2, 255, 128, 42]),
        };
        let encoded = serde_json::to_string(&sf).unwrap();
        assert!(encoded.contains("\"AAEC/4Aq\""));
        let decoded: StackFile = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.binary_content, Some(vec![0, 1, 2, 255, 128, 42]));

        // Backward-compat: legacy decimal JSON byte array still deserializes cleanly!
        let legacy = r#"{"path":"favicon.ico","content":"","binary_content":[0,1,2,255]}"#;
        let parsed_legacy: StackFile = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed_legacy.binary_content, Some(vec![0, 1, 2, 255]));
    }
}
