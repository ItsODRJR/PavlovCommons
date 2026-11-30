use crate::{backend::*, model::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc::Sender},
};

#[derive(Serialize, Deserialize)]
struct Request {
    exe: PathBuf,
    args: Vec<String>,
    destination: PathBuf,
}
#[derive(Serialize, Deserialize)]
struct Outcome {
    success: bool,
    message: String,
    account: Option<String>,
}

fn valid_account(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
fn account_from_line(line: &str) -> Option<String> {
    let name = line
        .split("Next time you can login with -username ")
        .nth(1)?
        .split_whitespace()
        .next()?;
    valid_account(name).then(|| name.into())
}
fn safe_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    ![
        "token", "password", "steam://", "http://", "https://", "qr code",
    ]
    .iter()
    .any(|s| lower.contains(s))
        && line.is_ascii()
}
fn arguments(mut args: Vec<String>, account: &str) -> Vec<String> {
    if let Some(index) = args.iter().position(|s| s == "-qr") {
        args.remove(index);
        if valid_account(account) {
            args.extend(["-username".into(), account.into()]);
        } else {
            args.push("-qr".into());
        }
        args.push("-remember-password".into());
    }
    args
}
pub fn run(
    s: &Settings,
    args: Vec<String>,
    destination: &Path,
    notice: &Sender<String>,
) -> Result<()> {
    let exe = tool(s)?;
    fs::create_dir_all(destination)?;
    let remembered = load::<String>(&root().join("steam-account.json")).unwrap_or_default();
    let account = if s.steam_username.trim().is_empty() {
        remembered.as_str()
    } else {
        s.steam_username.trim()
    };
    let authenticated = args.iter().any(|a| a == "-qr");
    let _ = notice.send(
        if authenticated {
            if valid_account(account) {
                "Signing in with your remembered Steam account…"
            } else {
                "Sign in once in the Steam download window. Future downloads reuse this session."
            }
        } else {
            "Downloading from Steam…"
        }
        .into(),
    );
    let job = root()
        .join("DownloadJobs")
        .join(uuid::Uuid::new_v4().to_string())
        .with_extension("json");
    save(
        &job,
        &Request {
            exe,
            args: arguments(args, account),
            destination: destination.into(),
        },
    )?;
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("--steam-download").arg(&job);
    crate::tasks::check()?;
    let mut worker = hidden(&mut command).spawn()?;
    while worker.try_wait()?.is_none() {
        if crate::tasks::cancelled() {
            fs::write(job.with_extension("cancel"), b"cancel")?;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    crate::tasks::check()?;
    let result_path = job.with_extension("result.json");
    let result = load::<Outcome>(&result_path);
    let _ = fs::remove_file(&job);
    let _ = fs::remove_file(result_path);
    let result = result.context(
        "The Steam download window closed before finishing. See Download log in Settings.",
    )?;
    if let Some(account) = result.account.filter(|s| valid_account(s)) {
        save(&root().join("steam-account.json"), &account)?;
    }
    ensure!(
        result.success,
        "{}. See Download log in Settings.",
        result.message
    );
    Ok(())
}

pub fn worker() -> Result<()> {
    let path = PathBuf::from(
        std::env::args()
            .nth(2)
            .context("Download request missing")?,
    );
    // Accept only jobs created in this user's launcher data directory.
    ensure!(
        path.canonicalize()?.parent()
            == Some(root().join("DownloadJobs").canonicalize()?.as_path()),
        "Invalid download job"
    );
    let request: Request = load(&path)?;
    let result = execute(&request, &path.with_extension("cancel")).unwrap_or_else(|e| Outcome {
        success: false,
        message: e.to_string(),
        account: None,
    });
    save(&path.with_extension("result.json"), &result)
}
fn execute(request: &Request, cancel: &Path) -> Result<Outcome> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AllocConsole() -> i32;
        }
        // This worker owns the console; it never attaches to another process.
        unsafe {
            AllocConsole();
        }
    }
    let console = fs::OpenOptions::new()
        .write(true)
        .open(if cfg!(windows) {
            "CONOUT$"
        } else {
            "/dev/stdout"
        })
        .ok();
    let output = Arc::new(Mutex::new(console));
    let log = Arc::new(Mutex::new(fs::File::create(root().join("download.log"))?));
    let account = Arc::new(Mutex::new(None));
    let last_error = Arc::new(Mutex::new(String::new()));
    let mut command = Command::new(&request.exe);
    command
        .args(&request.args)
        .arg("-dir")
        .arg(&request.destination)
        .arg("-validate")
        .current_dir(&request.destination)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    if let Ok(input) = fs::File::open("CONIN$") {
        command.stdin(input);
    }
    let mut child = command.spawn()?;
    let mut readers = vec![];
    for stream in [
        Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>,
        Box::new(child.stderr.take().unwrap()),
    ] {
        let (output, log, account, last_error) = (
            output.clone(),
            log.clone(),
            account.clone(),
            last_error.clone(),
        );
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(stream)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Some(console) = output.lock().unwrap().as_mut() {
                    let _ = writeln!(console, "{line}");
                }
                if let Some(name) = account_from_line(&line) {
                    *account.lock().unwrap() = Some(name);
                }
                if safe_line(&line) {
                    let _ = writeln!(log.lock().unwrap(), "{line}");
                    let lower = line.to_ascii_lowercase();
                    if lower.starts_with("total downloaded:") {
                        last_error.lock().unwrap().clear();
                    } else if ["error:", "failed", "exception", "eresult", "access denied"]
                        .iter()
                        .any(|s| lower.contains(s))
                    {
                        *last_error.lock().unwrap() = line.chars().take(300).collect();
                    }
                }
            }
        }));
    }
    let exit = loop {
        if let Some(exit) = child.try_wait()? {
            break exit;
        }
        if cancel.exists() {
            let _ = child.kill();
            break child.wait()?;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    for reader in readers {
        let _ = reader.join();
    }
    let error = last_error.lock().unwrap().clone();
    let success = exit.success() && error.is_empty();
    let message = if success {
        "Download complete".into()
    } else if !error.is_empty() {
        error
    } else {
        format!(
            "Steam download stopped (exit {})",
            exit.code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "unknown".into())
        )
    };
    if !success && !cancel.exists() {
        if let Some(console) = output.lock().unwrap().as_mut() {
            let _ = writeln!(
                console,
                "\n{message}\nDetails are saved in Settings > Download log. This window closes in 15 seconds."
            );
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
    let account = account.lock().unwrap().clone();
    Ok(Outcome {
        success,
        message,
        account,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_manifests_stay_anonymous_and_signed_downloads_reuse_account() {
        let public = vec![
            "-app".into(),
            "555160".into(),
            "-ugc".into(),
            "5120556982375226963".into(),
        ];
        assert_eq!(arguments(public.clone(), "player"), public);
        let auth = vec!["-app".into(), "555160".into(), "-qr".into()];
        assert_eq!(
            arguments(auth.clone(), "player"),
            vec![
                "-app",
                "555160",
                "-username",
                "player",
                "-remember-password"
            ]
        );
        assert_eq!(
            arguments(auth, ""),
            vec!["-app", "555160", "-qr", "-remember-password"]
        );
        assert_eq!(
            account_from_line(
                "Success! Next time you can login with -username player -remember-password instead of -qr."
            ),
            Some("player".into())
        );
        assert!(!safe_line("access_token=secret"));
        assert!(!safe_line("https://login.steam.com/qr/secret"));
        assert!(!safe_line("█▀▄"));
        assert!(safe_line("EResult 15 AccessDenied"));
    }
}
