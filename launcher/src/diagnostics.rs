//! Opt-in support export. Build a fresh allowlist, never redact/copy raw logs.
use crate::{backend, model::*};
use anyhow::Result;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
fn count(value: &Value) -> Option<u64> {
    value.as_u64().filter(|n| *n <= 100000)
}
fn capabilities(lobbies: &Value, relay: &Value) -> Value {
    let builds:serde_json::Map<String,Value>=Build::ALL.into_iter().map(|b|{
        let v=&lobbies["builds"][b.key()];
        (b.key().into(),json!({"configured":v["configured"].as_bool(),"capacity":count(&v["capacity"]),"availableWorkers":count(&v["availableWorkers"]),"unavailable":v["unavailable"].as_bool()}))
    }).collect();
    json!({"nativeLobbies":builds,"relayEnabled":relay["enabled"].as_bool(),"privateRelayEnrollment":relay["privateEnrollment"].as_bool()})
}
fn get(client: &reqwest::blocking::Client, base: &str, path: &str) -> Value {
    let result = (|| -> Result<Value> {
        use std::io::Read;
        let response = client
            .get(format!("{base}{path}"))
            .send()?
            .error_for_status()?;
        let mut raw = Vec::new();
        response.take(32769).read_to_end(&mut raw)?;
        anyhow::ensure!(raw.len() <= 32768, "Response too large");
        Ok(serde_json::from_slice(&raw)?)
    })();
    result.unwrap_or(Value::Null)
}
fn package_fingerprint(path: &Path) -> Result<Value> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let before = match path.metadata() {
        Ok(v) => v,
        Err(_) => return Ok(json!({"present":false})),
    };
    let result = (|| -> Result<String> {
        let mut file = std::fs::File::open(path)?;
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 1024 * 1024];
        loop {
            crate::tasks::check()?;
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        Ok(format!("{:x}", hash.finalize()))
    })();
    crate::tasks::check()?;
    let after = path.metadata().ok();
    let stable = after
        .is_some_and(|v| v.len() == before.len() && v.modified().ok() == before.modified().ok());
    Ok(
        json!({"present":true,"bytes":before.len(),"stableRead":stable,"sha256":if stable{result.ok()}else{None}}),
    )
}
fn matches_package(a: &Value, b: &Value) -> Option<bool> {
    Some(a["sha256"].as_str()? == b["sha256"].as_str()?)
}
fn selected_packages(settings: &Settings) -> Result<Value> {
    use std::collections::BTreeMap;
    let selected: BTreeMap<String, BTreeMap<String, String>> =
        backend::load(&backend::root().join("selections.json")).unwrap_or_default();
    let library = crate::workshop::library();
    let steam = crate::workshop::steam_libraries();
    let mut rows = Vec::new();
    let mut checked: BTreeMap<std::path::PathBuf, Value> = BTreeMap::new();
    let mut fingerprint = |path: &Path| -> Result<Value> {
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
        if let Some(value) = checked.get(&key) {
            return Ok(value.clone());
        }
        let value = package_fingerprint(path)?;
        checked.insert(key, value.clone());
        Ok(value)
    };
    for build in Build::ALL {
        for (item, revision) in selected
            .get(build.key())
            .into_iter()
            .flat_map(|m| m.iter())
            .take(32)
        {
            if crate::workshop::item_id(item).is_err()
                || crate::workshop::item_id(revision).is_err()
            {
                continue;
            }
            let folder = library
                .iter()
                .find(|m| m.id == *item)
                .and_then(|m| m.versions.iter().find(|v| v.content_id == *revision))
                .and_then(|v| v.folder.clone())
                .unwrap_or_else(|| settings.library.join("Maps").join(item).join(revision));
            let downloaded = fingerprint(&folder.join("WindowsNoEditor.pak"))?;
            let mut copies = Vec::new();
            for root in &steam {
                let folder = root.join("steamapps/workshop/content/555160").join(item);
                if !folder.join("WindowsNoEditor.pak").is_file() {
                    continue;
                }
                let value = fingerprint(&folder.join("WindowsNoEditor.pak"))?;
                copies.push(json!({"package":value,"matchesSelectedDownload":matches_package(&downloaded,&value),"steamDownloadInProgress":root.join("steamapps/workshop/downloads/555160").join(item).exists()}));
            }
            rows.push(json!({"build":build.key(),"workshopItem":item,"selectedRevision":revision,"downloadedPackage":downloaded,"steamInstalledCopies":copies}));
        }
    }
    Ok(
        json!({"scope":"Selected Workshop packages on disk only; this does not prove which package an already-running game mounted.","maxSelectedPerBuild":32,"maps":rows}),
    )
}
pub fn export(settings: &Settings, path: &Path) -> Result<()> {
    let own = std::env::current_exe()?;
    let folder = own.parent().unwrap();
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let base = settings.directory.trim_end_matches('/');
    backend::url(base)?;
    let health = get(&client, base, "/api/health");
    let lobbies = get(&client, base, "/api/lobbies/config");
    let relay = get(&client, base, "/api/relay/config");
    let builds:Vec<Value>=Build::ALL.into_iter().map(|b|{
        let sdk=settings.folder(b).join("Pavlov/Binaries/Win64/steam_api64.dll");
        json!({"build":b.key(),"gamePresent":settings.folder(b).join("Pavlov/Binaries/Win64/Pavlov-Win64-Shipping.exe").is_file(),"originalSteamSdk":backend::sha256(&sdk).is_ok_and(|hash|hash==b.steam_hash())})
    }).collect();
    let report = json!({"schema":1,"createdAt":chrono::Utc::now().to_rfc3339(),"launcherVersion":env!("CARGO_PKG_VERSION"),"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,"steamRunning":backend::running("steam.exe"),"signedIn":crate::native_lobbies::has_account(base),"directoryHealthy":health["status"]=="ok","builds":builds,"selectedWorkshopPackages":selected_packages(settings)?,"bundledTools":{"downloader":folder.join("Tools/DepotDownloader.exe").is_file(),"workshopHistory":folder.join("WorkshopHistory/PavlovWorkshopHistory.exe").is_file()},"community":capabilities(&lobbies,&relay),"privacy":"Contains capability checks and selected Workshop package fingerprints. No logs, paths, addresses, account identifiers, credentials or authentication tickets. Nothing was uploaded."});
    backend::save(path, &report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_comparison_uses_actual_bytes_and_never_exports_paths() {
        let folder =
            std::env::temp_dir().join(format!("commons-private-map-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let downloaded = folder.join("downloaded.pak");
        let installed = folder.join("installed.pak");
        std::fs::write(&downloaded, b"selected-map").unwrap();
        std::fs::write(&installed, b"different-map").unwrap();
        let a = package_fingerprint(&downloaded).unwrap();
        let b = package_fingerprint(&installed).unwrap();
        assert_eq!(matches_package(&a, &b), Some(false));
        std::fs::write(&installed, b"selected-map").unwrap();
        let c = package_fingerprint(&installed).unwrap();
        assert_eq!(matches_package(&a, &c), Some(true));
        assert!(a["stableRead"].as_bool().unwrap());
        assert!(!a.to_string().contains("private-map"));
        assert!(!a.to_string().contains("downloaded.pak"));
        assert!(
            matches_package(&a, &package_fingerprint(&folder.join("missing")).unwrap()).is_none()
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn support_export_uses_only_explicit_capabilities() {
        let v = json!({"token":"private-token","host":"192.0.2.1","steamId":"76561198000000000","builds":{"update28":{"configured":true,"capacity":2,"availableWorkers":1,"token":"secret","error":"C:/Users/PrivateName"}}});
        let relay = json!({"enabled":true,"privateEnrollment":true,"ticket":"private-ticket","caCertificate":"private-certificate"});
        let report = capabilities(&v, &relay);
        let text = report.to_string();
        for private in [
            "token",
            "192.0.2.1",
            "76561198000000000",
            "PrivateName",
            "ticket",
            "certificate",
        ] {
            assert!(!text.contains(private));
        }
        assert_eq!(report["nativeLobbies"]["update28"]["capacity"], 2);
        assert_eq!(report["relayEnabled"], true);
        assert!(
            capabilities(
                &json!({"builds":{"update28":{"capacity":-1}}}),
                &Value::Null
            )["nativeLobbies"]["update28"]["capacity"]
                .is_null()
        );
    }
}
