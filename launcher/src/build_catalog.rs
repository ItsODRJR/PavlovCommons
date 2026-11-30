use crate::{backend, model::*};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, io::Read};

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub label: String,
    pub client_manifest: String,
    pub server_manifest: String,
}
impl Entry {
    pub fn supported(&self, key: &str) -> Option<Build> {
        Build::ALL.into_iter().find(|b| {
            b.key() == key
                && b.manifest() == self.client_manifest
                && b.server_manifest() == self.server_manifest
        })
    }
}
#[derive(Clone, Deserialize)]
pub struct Catalog {
    pub builds: BTreeMap<String, Entry>,
}
impl Catalog {
    pub fn bundled() -> Self {
        Self::parse(include_bytes!("../../config/supported-builds.json"))
            .expect("Bundled build catalog")
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= 64 * 1024, "Build catalog is too large.");
        let catalog: Self =
            serde_json::from_slice(bytes).context("Build catalog is unavailable.")?;
        ensure!(
            !catalog.builds.is_empty() && catalog.builds.len() <= 64,
            "Invalid build catalog."
        );
        for (key, entry) in &catalog.builds {
            ensure!(
                !key.is_empty()
                    && key.len() <= 64
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    && !entry.label.is_empty()
                    && entry.label.len() <= 100
                    && !entry.label.chars().any(char::is_control)
                    && [&entry.client_manifest, &entry.server_manifest]
                        .iter()
                        .all(|id| {
                            !id.starts_with('0') && id.parse::<u64>().is_ok_and(|n| n > 0)
                        }),
                "Invalid build catalog entry."
            );
        }
        Ok(catalog)
    }
    pub fn fetch(community: &str) -> Result<Self> {
        let base = backend::url(community)?;
        let mut response = backend::http()?
            .get(format!(
                "{}/api/builds",
                base.as_str().trim_end_matches('/')
            ))
            .send()?
            .error_for_status()?;
        let mut bytes = Vec::new();
        response
            .by_ref()
            .take(64 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        Self::parse(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_never_treats_unknown_or_changed_manifests_as_supported() {
        let mut catalog = Catalog::bundled();
        for b in Build::ALL {
            assert_eq!(catalog.builds[b.key()].supported(b.key()), Some(b));
        }
        let entry = catalog.builds.get_mut("update22").unwrap();
        assert_eq!(entry.supported("update99"), None);
        entry.client_manifest = "123".into();
        assert_eq!(entry.supported("update22"), None);
    }
    #[test]
    fn malformed_and_oversized_catalogs_are_rejected() {
        assert!(Catalog::parse(&vec![b' '; 65537]).is_err());
        assert!(Catalog::parse(br#"{"builds":{}}"#).is_err());
        assert!(Catalog::parse(br#"{"builds":{"update22":{"label":"Test","clientManifest":"-1","serverManifest":"2"}}}"#).is_err());
    }
}
