//! The label-to-value map, encrypted at rest, and putting values back.

use anyhow::{anyhow, bail, Context, Result};
use aes_gcm::{aead::{Aead, KeyInit}, Aes256Gcm, Nonce};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MAGIC: &[u8] = b"LRV1";

#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub name: String,
    /// Seconds since 1970.
    pub created: u64,
    pub values: BTreeMap<String, String>,
    /// Output file name to original file name.
    pub files: BTreeMap<String, String>,
}

pub struct Vault {
    dir: PathBuf,
    key: [u8; 32],
}

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| anyhow!("no secure random source: {e}"))?;
    Ok(b)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Vault {
    pub fn open(dir: &Path, key: [u8; 32]) -> Result<Vault> {
        std::fs::create_dir_all(dir)?;
        Ok(Vault { dir: dir.into(), key })
    }

    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new((&self.key).into())
    }

    fn path(&self, id: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            bail!("bad record id");
        }
        Ok(self.dir.join(format!("{id}.vault")))
    }

    pub fn save(&self, r: &Record) -> Result<()> {
        let nonce: [u8; 12] = random()?;
        let sealed = self.cipher().encrypt(Nonce::from_slice(&nonce), serde_json::to_vec(r)?.as_slice()).map_err(|_| anyhow!("encryption failed"))?;
        let path = self.path(&r.id)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, [MAGIC, &nonce, &sealed].concat()).context("the label key could not be saved")?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load(&self, id: &str) -> Result<Record> {
        let b = std::fs::read(self.path(id)?)?;
        if b.len() < 16 || &b[..4] != MAGIC {
            bail!("not a label key file");
        }
        let plain = self.cipher().decrypt(Nonce::from_slice(&b[4..16]), &b[16..]).map_err(|_| anyhow!("this label key was made on another computer or is damaged"))?;
        Ok(serde_json::from_slice(&plain)?)
    }

    /// Newest first. Unreadable files are skipped.
    pub fn list(&self) -> Result<Vec<Record>> {
        let mut out: Vec<Record> = std::fs::read_dir(&self.dir)?
            .flatten()
            .filter_map(|e| e.path().file_name()?.to_str()?.strip_suffix(".vault").map(String::from))
            .filter_map(|id| self.load(&id).ok())
            .collect();
        out.sort_by(|a, b| b.created.cmp(&a.created).then(b.id.cmp(&a.id)));
        Ok(out)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        Ok(std::fs::remove_file(self.path(id)?)?)
    }
}

#[derive(Serialize)]
pub struct Restored {
    pub text: String,
    pub replaced: usize,
    /// Labels in the text that this record does not know.
    pub unknown: Vec<String>,
}

/// Assistants drop brackets, change case and escape underscores; accept that.
pub fn restore(text: &str, values: &BTreeMap<String, String>) -> Restored {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        let tags = crate::rules::Category::ALL.map(|c| c.tag()).join("|");
        Regex::new(&format!(r"(?i)\\?\[({tags})\\?[_ ](\d+)\\?\]|\b({tags})\\?_(\d+)\b")).unwrap()
    });
    let (mut replaced, mut unknown) = (0, vec![]);
    let out = R.replace_all(text, |c: &regex::Captures| {
        let (t, n) = (c.get(1).or(c.get(3)).unwrap().as_str(), c.get(2).or(c.get(4)).unwrap().as_str());
        let label = format!("{}_{}", t.to_uppercase(), n);
        match values.get(&label) {
            Some(v) => {
                replaced += 1;
                v.clone()
            }
            None => {
                if !unknown.contains(&label) {
                    unknown.push(label);
                }
                c[0].to_string()
            }
        }
    });
    Restored { text: out.into_owned(), replaced, unknown }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_what_assistants_mangle() {
        let v: BTreeMap<String, String> =
            [("PERSON_1", "John Smith"), ("PERSON_12", "Ann Lee"), ("EIN_1", "47-1234567")].map(|(a, b)| (a.into(), b.into())).into();
        let r = restore(r"**[PERSON_1]**, \[PERSON\_12\], person_1's EIN is EIN_1; see [SSN_9]. A person 1 time.", &v);
        assert_eq!(r.text, "**John Smith**, Ann Lee, John Smith's EIN is 47-1234567; see [SSN_9]. A person 1 time.");
        assert_eq!((r.replaced, r.unknown), (4, vec!["SSN_9".to_string()]));
    }

    #[test]
    fn vault_round_trip_and_wrong_key() {
        let dir = std::env::temp_dir().join(format!("lr-vault-{}", std::process::id()));
        let rec = Record { id: "a-1".into(), name: "n".into(), created: 1, values: [("SSN_1".into(), "412-55-9081".into())].into(), files: Default::default() };
        let v = Vault::open(&dir, [7; 32]).unwrap();
        v.save(&rec).unwrap();
        let disk = std::fs::read(dir.join("a-1.vault")).unwrap();
        assert!(!disk.windows(11).any(|w| w == b"412-55-9081"));
        assert_eq!(v.load("a-1").unwrap().values["SSN_1"], "412-55-9081");
        assert!(Vault::open(&dir, [8; 32]).unwrap().load("a-1").is_err());
        assert!(v.load("../x").is_err());
        v.delete("a-1").unwrap();
        assert!(v.list().unwrap().is_empty());
        std::fs::remove_dir(dir).unwrap();
    }
}
