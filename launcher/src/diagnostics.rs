//! Opt-in support export. Build a fresh allowlist, never redact/copy raw logs.
use crate::{backend,model::*};
use anyhow::Result;
use serde_json::{Value,json};
use std::{path::Path,time::Duration};
fn count(value:&Value)->Option<u64>{value.as_u64().filter(|n|*n<=100000)}
fn capabilities(lobbies:&Value,relay:&Value)->Value{
    let builds:serde_json::Map<String,Value>=Build::ALL.into_iter().map(|b|{
        let v=&lobbies["builds"][b.key()];
        (b.key().into(),json!({"configured":v["configured"].as_bool(),"capacity":count(&v["capacity"]),"availableWorkers":count(&v["availableWorkers"]),"unavailable":v["unavailable"].as_bool()}))
    }).collect();
    json!({"nativeLobbies":builds,"relayEnabled":relay["enabled"].as_bool(),"privateRelayEnrollment":relay["privateEnrollment"].as_bool()})
}
fn get(client:&reqwest::blocking::Client,base:&str,path:&str)->Value{
    let result=(||->Result<Value>{
        use std::io::Read;
        let response=client.get(format!("{base}{path}")).send()?.error_for_status()?;
        let mut raw=Vec::new();response.take(32769).read_to_end(&mut raw)?;
        anyhow::ensure!(raw.len()<=32768,"Response too large");
        Ok(serde_json::from_slice(&raw)?)
    })();
    result.unwrap_or(Value::Null)
}
pub fn export(settings:&Settings,path:&Path)->Result<()> {
    let own=std::env::current_exe()?;let folder=own.parent().unwrap();
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none()).build()?;
    let base=settings.directory.trim_end_matches('/');backend::url(base)?;
    let health=get(&client,base,"/api/health");
    let lobbies=get(&client,base,"/api/lobbies/config");let relay=get(&client,base,"/api/relay/config");
    let builds:Vec<Value>=Build::ALL.into_iter().map(|b|{
        let sdk=settings.folder(b).join("Pavlov/Binaries/Win64/steam_api64.dll");
        json!({"build":b.key(),"gamePresent":settings.folder(b).join("Pavlov/Binaries/Win64/Pavlov-Win64-Shipping.exe").is_file(),"originalSteamSdk":backend::sha256(&sdk).is_ok_and(|hash|hash==b.steam_hash())})
    }).collect();
    let report=json!({"schema":1,"createdAt":chrono::Utc::now().to_rfc3339(),"launcherVersion":env!("CARGO_PKG_VERSION"),"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,"steamRunning":backend::running("steam.exe"),"signedIn":crate::native_lobbies::has_account(base),"directoryHealthy":health["status"]=="ok","builds":builds,"bundledTools":{"downloader":folder.join("Tools/DepotDownloader.exe").is_file(),"workshopHistory":folder.join("WorkshopHistory/PavlovWorkshopHistory.exe").is_file()},"community":capabilities(&lobbies,&relay),"privacy":"Contains capability checks only. No logs, paths, addresses, account identifiers, credentials or authentication tickets. Nothing was uploaded."});
    backend::save(path,&report)
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn support_export_uses_only_explicit_capabilities(){
  let v=json!({"token":"private-token","host":"192.0.2.1","steamId":"76561198000000000","builds":{"update28":{"configured":true,"capacity":2,"availableWorkers":1,"token":"secret","error":"C:/Users/PrivateName"}}});
  let relay=json!({"enabled":true,"privateEnrollment":true,"ticket":"private-ticket","caCertificate":"private-certificate"});
  let report=capabilities(&v,&relay);let text=report.to_string();
  for private in ["token","192.0.2.1","76561198000000000","PrivateName","ticket","certificate"]{assert!(!text.contains(private));}
  assert_eq!(report["nativeLobbies"]["update28"]["capacity"],2);assert_eq!(report["relayEnabled"],true);
  assert!(capabilities(&json!({"builds":{"update28":{"capacity":-1}}}),&Value::Null)["nativeLobbies"]["update28"]["capacity"].is_null());
 }
}
