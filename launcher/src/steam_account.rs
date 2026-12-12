//! Reuse the signed-in Steam desktop client through its original SDK.
use crate::{backend,model::Build};
use anyhow::{Result,ensure,Context};
use std::{path::Path,sync::{atomic::{AtomicBool,Ordering},mpsc::Sender},time::{Duration,Instant}};

pub fn start_steam() -> Result<()> {
    if !backend::running("steam.exe") {open::that("steam://open/main").context("Install and open Steam to continue.")?;}
    Ok(())
}
pub fn has_sdk() -> bool {
    let settings=backend::settings();
    Build::ALL.into_iter().any(|b|settings.folder(b).join("Pavlov/Binaries/Win64/steam_api64.dll").is_file())
}
pub fn connect(base:&str,build:Build,notice:&Sender<String>,cancel:&AtomicBool)->Result<()> {
    // Desktop identity is shared. U23 has no production native-lobby scope yet;
    // use the existing account scope without claiming a U23 worker is available.
    let build=if build==Build::Update23 {Build::Update28}else{build};
    start_steam()?;
    let _=notice.send("Waiting for Steam to finish starting and sign in…".into());
    let started=Instant::now();
    while !backend::running("steam.exe") && started.elapsed()<Duration::from_secs(30) {
        ensure!(!cancel.load(Ordering::Relaxed),"Steam sign-in cancelled.");
        std::thread::sleep(Duration::from_millis(500));
    }
    ensure!(backend::running("steam.exe"),"Steam is still starting. Finish opening Steam, then Continue.");
    let settings=backend::settings();
    let sdk=std::iter::once(build).chain(Build::ALL).find(|b|settings.folder(*b).join("Pavlov/Binaries/Win64/steam_api64.dll").is_file()).context("Install a game build first so Commons can connect through its original Steam files.")?;
    let folder=settings.folder(sdk);let jobs=backend::root().join("SteamAccountJobs");std::fs::create_dir_all(&jobs)?;
    let output=jobs.join(format!("{}.json",uuid::Uuid::new_v4()));
    let mut child=backend::hidden(std::process::Command::new(std::env::current_exe()?).args(["--steam-account-connect",base,build.key(),sdk.key()]).arg(&folder).arg(&output))
        .env("SteamAppId","555160").env("SteamGameId","555160")
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()?;
    let result=(||->Result<()> {
        let deadline=Instant::now()+Duration::from_secs(100);
        loop {
            if cancel.load(Ordering::Relaxed)||Instant::now()>deadline {
                let _=child.kill();let _=child.wait();
                anyhow::bail!(if cancel.load(Ordering::Relaxed){"Steam sign-in cancelled."}else{"Steam sign-in timed out. Open Steam and try again."});
            }
            if let Some(status)=child.try_wait()? {
                let v:serde_json::Value=backend::load(&output).context("Steam could not connect. Open Steam and try again.")?;
                ensure!(status.success()&&v["state"]=="done","{}",v["message"].as_str().unwrap_or("Steam could not connect. Open Steam and try again."));
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    })();
    let _=std::fs::remove_file(output);result
}
pub fn worker(base:&str,build:Build,sdk:Build,folder:&Path,output:&Path)->Result<()> {
    ensure!(output.parent()==Some(backend::root().join("SteamAccountJobs").as_path())&&output.file_name().and_then(|s|s.to_str()).and_then(|s|s.strip_suffix(".json")).is_some_and(|s|uuid::Uuid::parse_str(s).is_ok()),"Invalid Steam account job.");
    let result=crate::steam_workshop::connect_account(base,build,sdk,folder);
    let state=match &result {Ok(())=>serde_json::json!({"state":"done"}),Err(e)=>serde_json::json!({"state":"failed","message":e.to_string()})};
    backend::save(output,&state)?;result
}
