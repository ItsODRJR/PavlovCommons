use crate::{backend::*, model::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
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
    #[serde(default)]
    retryable: bool,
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
    let args = connection_arguments(args, s.download_connections.clamp(1, 32));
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
    let mut worker = crate::download_process::OwnedProcess::spawn(hidden(&mut command))?;
    let status_path = job.with_extension("status.json");
    let mut last_status = String::new();
    while worker.child.try_wait()?.is_none() {
        if let Ok(status) = load::<String>(&status_path) {
            if status != last_status && !crate::tasks::cancelled() {
                let _ = notice.send(status.clone());
                last_status = status;
            }
        }
        if crate::tasks::cancelled() {
            fs::write(job.with_extension("cancel"), b"cancel")?;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let result_path = job.with_extension("result.json");
    let result = load::<Outcome>(&result_path);
    let _ = fs::remove_file(&job);
    let _ = fs::remove_file(result_path);
    let _ = fs::remove_file(status_path);
    let _ = fs::remove_file(job.with_extension("cancel"));
    if let Ok(result) = &result {
        if let Some(account) = result.account.as_ref().filter(|s| valid_account(s)) {
            save(&root().join("steam-account.json"), account)?;
        }
    }
    crate::tasks::check()?;
    let result = result.context(
        "The Steam download window closed before finishing. See Download log in Settings.",
    )?;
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
    let result = execute(
        &request,
        &path.with_extension("cancel"),
        &path.with_extension("status.json"),
    )
    .unwrap_or_else(|e| Outcome {
        success: false,
        retryable: false,
        message: e.to_string(),
        account: None,
    });
    save(&path.with_extension("result.json"), &result)
}
// QRCoder emits Unicode blocks. An OEM-encoded row must not make a UTF-8
// .lines() iterator stop permanently and hide the QR and all later output.
fn decode_console_line(raw: &[u8]) -> String {
    let raw = raw.strip_suffix(b"\n").unwrap_or(raw);
    let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
    if let Ok(text) = std::str::from_utf8(raw) {
        return text.into();
    }
    if raw
        .iter()
        .all(|b| matches!(b, b' ' | b'\t' | 0xdb | 0xdc | 0xdf))
    {
        return raw
            .iter()
            .map(|b| match b {
                0xdb => '█',
                0xdc => '▄',
                0xdf => '▀',
                b'\t' => '\t',
                _ => ' ',
            })
            .collect();
    }
    String::from_utf8_lossy(raw).into_owned()
}
fn forward_lines(reader: impl Read, mut line: impl FnMut(String)) -> std::io::Result<()> {
    let mut reader = BufReader::new(reader);
    const LIMIT: u64 = 65536;
    loop {
        let mut raw = Vec::new();
        if reader.by_ref().take(LIMIT).read_until(b'\n', &mut raw)? == 0 {
            return Ok(());
        }
        if raw.len() == LIMIT as usize && !raw.ends_with(b"\n") {
            // Bound memory without dropping the remainder of the pipe.
            loop {
                let buffer = reader.fill_buf()?;
                if buffer.is_empty() {
                    break;
                }
                let end = buffer.iter().position(|b| *b == b'\n');
                let used = end.map_or(buffer.len(), |n| n + 1);
                reader.consume(used);
                if end.is_some() {
                    break;
                }
            }
            continue;
        }
        line(decode_console_line(&raw));
    }
}
fn console_line(console: &mut fs::File, line: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn WriteConsoleW(
                handle: *mut std::ffi::c_void,
                buffer: *const u16,
                count: u32,
                written: *mut u32,
                reserved: *mut std::ffi::c_void,
            ) -> i32;
        }
        let wide: Vec<u16> = line.encode_utf16().chain([13, 10]).collect();
        let mut offset = 0;
        while offset < wide.len() {
            let mut written = 0;
            let count = (wide.len() - offset).min(16384) as u32;
            let result = unsafe {
                WriteConsoleW(
                    console.as_raw_handle(),
                    wide[offset..].as_ptr(),
                    count,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if result == 0 || written == 0 {
                return Err(std::io::Error::last_os_error());
            }
            offset += written as usize;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        writeln!(console, "{line}")
    }
}
fn execute(request: &Request, cancel: &Path, status: &Path) -> Result<Outcome> {
    #[cfg(windows)]
    let _download_lock = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new().create(true).truncate(false).write(true).share_mode(0)
            .open(root().join("download.lock"))
            .context("Another Commons download is running. Cancel it in its original window before retrying")?
    };
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AllocConsole() -> i32;
            fn SetConsoleOutputCP(code_page: u32) -> i32;
            fn SetConsoleCP(code_page: u32) -> i32;
            fn GetConsoleMode(handle: *mut std::ffi::c_void, mode: *mut u32) -> i32;
            fn SetConsoleMode(handle: *mut std::ffi::c_void, mode: u32) -> i32;
        }
        // This worker owns the console; it never attaches to another process.
        unsafe {
            AllocConsole();
            // Set only this worker's newly allocated console. The .NET child
            // inherits UTF-8 output; Windows/global terminal settings are untouched.
            SetConsoleOutputCP(65001);
            SetConsoleCP(65001);
        }
        // Classic conhost blocks WriteConsole while Quick Edit is selecting.
        // Change only this worker's input buffer; preserve password input modes.
        use std::os::windows::io::AsRawHandle;
        if let Ok(input) = fs::OpenOptions::new().read(true).write(true).open("CONIN$") {
            let mut mode = 0;
            if unsafe { GetConsoleMode(input.as_raw_handle(), &mut mode) } != 0 {
                unsafe {
                    SetConsoleMode(input.as_raw_handle(), download_console_mode(mode));
                }
            }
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

    let _ = fs::rename(
        root().join("download.log"),
        root().join("download.previous.log"),
    );
    let log = Arc::new(Mutex::new(fs::File::create(root().join("download.log"))?));
    execute_with_retries(
        request,
        cancel,
        status,
        output,
        log,
        std::time::Duration::from_secs(2),
    )
}
fn execute_with_retries(
    request: &Request,
    cancel: &Path,
    status: &Path,
    output: Arc<Mutex<Option<fs::File>>>,
    log: Arc<Mutex<fs::File>>,
    retry_delay: std::time::Duration,
) -> Result<Outcome> {
    let mut request = Request {
        exe: request.exe.clone(),
        args: request.args.clone(),
        destination: request.destination.clone(),
    };
    let mut remembered = None;
    for attempt in 0..3 {
        if cancel.exists() {
            return Ok(Outcome {
                success: false,
                retryable: false,
                message: "Cancelled. Downloaded files are kept for resume.".into(),
                account: remembered,
            });
        }
        let result = execute_attempt(&request, cancel, status, output.clone(), log.clone())?;
        if result.account.is_some() {
            remembered = result.account.clone();
        }
        if !result.retryable || attempt == 2 || cancel.exists() {
            return Ok(Outcome {
                account: remembered,
                ..result
            });
        }
        let message = format!(
            "Steam connection interrupted. Resuming saved files (retry {}/2)…",
            attempt + 1
        );
        let _ = save(status, &message);
        let _ = writeln!(log.lock().unwrap(), "{message}");
        if let Some(console) = output.lock().unwrap().as_mut() {
            let _ = console_line(console, &message);
        }
        if let Some(account) = &remembered {
            if request.args.iter().any(|v| v == "-qr") {
                request.args.retain(|v| v != "-qr");
                request.args.extend(["-username".into(), account.clone()]);
            }
        }
        let connections = request
            .args
            .iter()
            .position(|v| v == "-max-downloads")
            .and_then(|n| request.args.get(n + 1))
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(8);
        request.args = connection_arguments(request.args, (connections / 2).max(1));
        if !wait_for_retry(cancel, retry_delay * (1 << attempt)) {
            return Ok(Outcome {
                success: false,
                retryable: false,
                message: "Cancelled. Downloaded files are kept for resume.".into(),
                account: remembered,
            });
        }
    }
    unreachable!()
}

fn connection_arguments(mut args: Vec<String>, connections: u8) -> Vec<String> {
    if let Some(index) = args.iter().position(|s| s == "-max-downloads") {
        args.remove(index);
        if index < args.len() {
            args.remove(index);
        }
    }
    args.extend([
        "-max-downloads".into(),
        connections.clamp(1, 32).to_string(),
    ]);
    args
}
fn wait_for_retry(cancel: &Path, delay: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + delay;
    while std::time::Instant::now() < deadline {
        if cancel.exists() {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    !cancel.exists()
}
fn permanent_error(message: &str) -> bool {
    let text = message.to_ascii_lowercase();
    [
        "access denied",
        "accessdenied",
        "not available from this account",
        "no valid depot key",
        "invalid password",
        "invalidpassword",
        "loggedinelsewhere",
        "account logon denied",
        "steam guard",
        "disk full",
        "not enough space",
        "no space left",
        "unauthorized",
        "forbidden",
        "unable to locate manifest",
        "failed to find any server with chunk",
    ]
    .iter()
    .any(|s| text.contains(s))
        || text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|s| matches!(s, "401" | "403" | "404"))
}
fn retryable_error(message: &str) -> bool {
    let text = message.to_ascii_lowercase();
    if permanent_error(&text) {
        return false;
    }
    [
        "timeout",
        "timed out",
        "connection reset",
        "connection aborted",
        "connection refused",
        "temporarily unavailable",
        "bad gateway",
        "service unavailable",
        "serviceunavailable",
        "error while copying content to a stream",
        "name resolution",
        "remote name",
        "network is unreachable",
        "network unreachable",
    ]
    .iter()
    .any(|s| text.contains(s))
        || text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|s| matches!(s, "429" | "502" | "503" | "504"))
}
#[cfg(any(windows, test))]
fn download_console_mode(mode: u32) -> u32 {
    (mode | 0x80) & !0x40 // EXTENDED_FLAGS on, QUICK_EDIT off; keep all other modes.
}
#[derive(Debug)]
struct Activity {
    phase: &'static str,
    completed: Option<f32>,
    last_output: std::time::Instant,
}
impl Activity {
    fn stalled_transfer(&self, idle: u64, measured_io: bool) -> bool {
        measured_io
            && idle >= 600
            && matches!(
                self.phase,
                "Downloading from Steam"
                    | "Downloading / verifying files"
                    | "Fetching Steam manifest"
            )
    }
    fn new() -> Self {
        Self {
            phase: "Connecting to Steam",
            completed: None,
            last_output: std::time::Instant::now(),
        }
    }
    fn line(&mut self, line: &str) {
        self.last_output = std::time::Instant::now();
        let text = line.to_ascii_lowercase();
        if text.contains("qr code")
            || text.contains("enter account password")
            || text.contains("steam guard")
            || text.contains("two-factor")
        {
            self.phase = "Waiting for Steam approval in the download window";
        } else if text.starts_with("validating ") {
            self.phase = "Verifying saved files";
        } else if text.starts_with("pre-allocating ") {
            self.phase = "Preparing files on disk";
        } else if text.starts_with("downloading depot") && text.contains("manifest") {
            self.phase = "Fetching Steam manifest";
        } else if text.starts_with("downloading depot") {
            self.phase = "Downloading from Steam";
        } else if let Some(value) = line
            .split_whitespace()
            .next()
            .and_then(|s| s.strip_suffix('%'))
            .and_then(|s| s.parse::<f32>().ok())
        {
            if value.is_finite() && (0.0..=100.0).contains(&value) {
                self.completed = Some(value);
                self.phase = "Downloading / verifying files";
            }
        }
    }
    fn message(&self, elapsed: u64, idle: u64) -> String {
        let completed = self
            .completed
            .map(|n| format!(" · last completed files {n:.1}%"))
            .unwrap_or_default();
        let activity = if idle < 15 {
            "Activity detected".into()
        } else if idle < 120 {
            format!("No new activity for {idle}s; Steam may be checking files")
        } else {
            format!(
                "No new activity for {}m; if this persists, Cancel then Retry to resume",
                idle / 60
            )
        };
        format!(
            "{}{completed} · {activity} · {}m {:02}s",
            self.phase,
            elapsed / 60,
            elapsed % 60
        )
    }
}
fn execute_attempt(
    request: &Request,
    cancel: &Path,
    status: &Path,
    output: Arc<Mutex<Option<fs::File>>>,
    log: Arc<Mutex<fs::File>>,
) -> Result<Outcome> {
    let account = Arc::new(Mutex::new(None));
    let last_error = Arc::new(Mutex::new(String::new()));
    let activity = Arc::new(Mutex::new(Activity::new()));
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
    let mut owned = crate::download_process::OwnedProcess::spawn(&mut command)?;
    let child = &mut owned.child;
    let mut readers = vec![];
    let streams = [
        Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>,
        Box::new(child.stderr.take().unwrap()),
    ];
    for stream in streams {
        let activity = activity.clone();
        let (output, log, account, last_error) = (
            output.clone(),
            log.clone(),
            account.clone(),
            last_error.clone(),
        );
        readers.push(std::thread::spawn(move || {
            let read_result = forward_lines(stream, |line| {
                activity.lock().unwrap().line(&line);
                if let Some(console) = output.lock().unwrap().as_mut() {
                    let _ = console_line(console, &line);
                }
                if let Some(name) = account_from_line(&line) {
                    *account.lock().unwrap() = Some(name);
                }
                if safe_line(&line) {
                    let _ = writeln!(log.lock().unwrap(), "{line}");
                    let lower = line.to_ascii_lowercase();
                    if lower.starts_with("total downloaded:") {
                        last_error.lock().unwrap().clear();
                    } else if retryable_error(&line)
                        || [
                            "error:",
                            "failed",
                            "exception",
                            "eresult",
                            "access denied",
                            "not available from this account",
                            "unable to download manifest",
                            "no valid depot key",
                        ]
                        .iter()
                        .any(|s| lower.contains(s))
                    {
                        let mut error = last_error.lock().unwrap();
                        if error.is_empty() || permanent_error(&line) || !retryable_error(&error) {
                            *error = line.chars().take(300).collect();
                        }
                    }
                }
            });
            if read_result.is_err() {
                *last_error.lock().unwrap() =
                    "Steam download output could not be read. Try the download again.".into();
            }
        }));
    }
    let started = std::time::Instant::now();
    let mut last_activity = started;
    let mut previous_io = owned.activity();
    let mut last_status = started - std::time::Duration::from_secs(1);
    let exit = loop {
        if let Some(exit) = owned.child.try_wait()? {
            break exit;
        }
        if cancel.exists() {
            let _ = owned.child.kill();
            break owned.child.wait()?;
        }
        if last_status.elapsed().as_secs() >= 1 {
            let io = owned.activity();
            if io != previous_io {
                last_activity = std::time::Instant::now();
                previous_io = io;
            }
            let state = activity.lock().unwrap();
            let idle = last_activity.max(state.last_output).elapsed().as_secs();
            if state.stalled_transfer(idle, io.is_some()) {
                *last_error.lock().unwrap() = "Steam transfer timeout: no output or disk/network activity for 10 minutes. Saved files will be resumed.".into();
                drop(state);
                let _ = owned.child.kill();
                break owned.child.wait()?;
            }
            let _ = save(status, &state.message(started.elapsed().as_secs(), idle));
            last_status = std::time::Instant::now();
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    // Close the owned job before joining readers: an abandoned descendant must
    // not hold its inherited stdout pipe open forever after the tool exits.
    drop(owned);
    for reader in readers {
        let _ = reader.join();
    }
    let error = last_error.lock().unwrap().clone();
    let success = exit.success() && error.is_empty();
    let retryable = !success && !cancel.exists() && retryable_error(&error);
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
    if !success && !retryable && !cancel.exists() {
        if let Some(console) = output.lock().unwrap().as_mut() {
            let _ = console_line(
                console,
                &format!(
                    "\n{message}\nDetails are saved in Settings > Download log. Downloaded files are kept. Use Retry in Commons to resume."
                ),
            );
        }
    }
    let account = account.lock().unwrap().clone();
    Ok(Outcome {
        success,
        retryable,
        message,
        account,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_policy_distinguishes_network_errors_from_permissions_and_missing_content() {
        for text in [
            "Connection timeout downloading chunk abc401dead404",
            "HTTP 503",
            "Connection reset by peer",
            "Encountered error downloading chunk abc: ServiceUnavailable",
            "Error while copying content to a stream.",
        ] {
            assert!(retryable_error(text), "{text}");
        }
        for text in [
            "AccessDenied",
            "InvalidPassword",
            "HTTP 404",
            "No space left on device",
            "Steam Guard timeout",
            "unknown exit",
            "Failed to find any server with chunk abc. Aborting.",
        ] {
            assert!(!retryable_error(text), "{text}");
        }
    }
    #[test]
    fn console_mode_preserves_keyboard_and_password_input_flags() {
        assert_eq!(download_console_mode(0x47), 0x87);
        assert_eq!(download_console_mode(0x97), 0x97);
    }
    #[test]
    fn progress_labels_file_completion_and_does_not_invent_a_stall_or_transfer_speed() {
        let mut state = Activity::new();
        state.line("  1.80% C:\\game\\test.dll");
        assert_eq!(state.completed, Some(1.8));
        let quiet = state.message(121, 120);
        assert!(quiet.contains("last completed files 1.8%"));
        assert!(quiet.contains("Cancel then Retry"));
        assert!(!quiet.contains("MB/s"));
        state.line("Validating giant.pak");
        assert_eq!(state.phase, "Verifying saved files");
        assert!(!state.stalled_transfer(3600, true));
        state.line("Use the Steam Mobile App to sign in with this QR code:");
        assert!(state.phase.contains("Waiting for Steam approval"));
        assert!(!state.stalled_transfer(3600, true));
        state.line("Downloading depot 555161");
        assert!(!state.stalled_transfer(599, true));
        assert!(!state.stalled_transfer(600, false));
        assert!(state.stalled_transfer(600, true));
    }
    #[test]
    fn cancelled_retry_delay_exits_promptly() {
        let path = std::env::temp_dir().join(format!("commons-cancel-{}", uuid::Uuid::new_v4()));
        fs::write(&path, b"cancel").unwrap();
        let start = std::time::Instant::now();
        assert!(!wait_for_retry(&path, std::time::Duration::from_secs(30)));
        assert!(start.elapsed().as_secs() < 1);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn process_recovery_reuses_partial_data_and_retries_only_network_failures() {
        let directory =
            std::env::temp_dir().join(format!("commons-download-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let python = Command::new("python")
            .args(["-c", "import sys;print(sys.executable)"])
            .output()
            .unwrap();
        assert!(python.status.success());
        let exe = PathBuf::from(String::from_utf8(python.stdout).unwrap().trim());
        let cancel = directory.join("cancel");
        let status = directory.join("status.json");
        let log = Arc::new(Mutex::new(
            fs::File::create(directory.join("test.log")).unwrap(),
        ));
        let request = Request { exe:exe.clone(), destination:directory.clone(), args:vec!["-c".into(),
            "from pathlib import Path;import sys;p=Path('partial');had=p.exists();p.write_bytes(b'kept');print('Total downloaded: 4 bytes' if had else 'Connection timeout downloading chunk abc401def');sys.exit(0 if had else 1)".into()] };
        let result = execute_with_retries(
            &request,
            &cancel,
            &status,
            Arc::new(Mutex::new(None)),
            log.clone(),
            std::time::Duration::ZERO,
        )
        .unwrap();
        assert!(result.success, "{}", result.message);
        assert_eq!(fs::read(directory.join("partial")).unwrap(), b"kept");
        let denied = Request { exe, destination:directory.clone(), args:vec!["-c".into(), "from pathlib import Path;import sys;p=Path('attempts');p.write_text(p.read_text()+'x' if p.exists() else 'x');print('Error: AccessDenied');sys.exit(1)".into()] };
        let result = execute_with_retries(
            &denied,
            &cancel,
            &status,
            Arc::new(Mutex::new(None)),
            log.clone(),
            std::time::Duration::ZERO,
        )
        .unwrap();
        assert!(!result.success);
        assert!(!result.retryable);
        assert_eq!(fs::read_to_string(directory.join("attempts")).unwrap(), "x");
        let always_down = Request { exe: denied.exe.clone(), destination: directory.clone(), args: vec!["-c".into(), "from pathlib import Path;import sys;p=Path('network-attempts');p.write_text(p.read_text()+'x' if p.exists() else 'x');print('ServiceUnavailable');sys.exit(1)".into()] };
        let result = execute_with_retries(
            &always_down,
            &cancel,
            &status,
            Arc::new(Mutex::new(None)),
            log.clone(),
            std::time::Duration::ZERO,
        )
        .unwrap();
        assert!(!result.success);
        assert_eq!(
            fs::read_to_string(directory.join("network-attempts")).unwrap(),
            "xxx"
        );
        // An owned descendant retaining stdout must not keep the readers stuck.
        let descendant = Request { exe: denied.exe.clone(), destination: directory.clone(), args: vec!["-c".into(), "import subprocess,sys;subprocess.Popen([sys.executable,'-c','import time;time.sleep(60)']);print('Total downloaded: 4 bytes')".into()] };
        let started = std::time::Instant::now();
        let result = execute_with_retries(
            &descendant,
            &cancel,
            &status,
            Arc::new(Mutex::new(None)),
            log.clone(),
            std::time::Duration::ZERO,
        )
        .unwrap();
        assert!(result.success);
        assert!(started.elapsed().as_secs() < 5);
        let slow = Request {
            exe: denied.exe.clone(),
            destination: directory.clone(),
            args: vec!["-c".into(), "import time;time.sleep(60)".into()],
        };
        let cancel_copy = cancel.clone();
        let cancelling = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            fs::write(cancel_copy, b"cancel").unwrap();
        });
        let started = std::time::Instant::now();
        let result = execute_with_retries(
            &slow,
            &cancel,
            &status,
            Arc::new(Mutex::new(None)),
            log.clone(),
            std::time::Duration::ZERO,
        )
        .unwrap();
        cancelling.join().unwrap();
        assert!(!result.success);
        assert!(!result.retryable);
        assert!(started.elapsed().as_secs() < 5);
        let text = fs::read_to_string(directory.join("test.log")).unwrap();
        assert!(text.contains("retry 1/2"));
        drop(log);
        // Remove only the fixture directory created above.
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn qr_rows_survive_utf8_and_legacy_encoding_without_stopping_the_stream() {
        let mut bytes = b"Steam3 connected\n".to_vec();
        bytes.extend_from_slice("█▀▄  ██\r\n".as_bytes());
        bytes.extend_from_slice(&[0xdb, 0xdb, b' ', 0xdc, 0xdf, b'\n', 0xff, b'\n']);
        bytes.extend_from_slice(b"Done!\n");
        let mut lines = Vec::new();
        forward_lines(bytes.as_slice(), |line| lines.push(line)).unwrap();
        assert_eq!(lines[1], "█▀▄  ██");
        assert_eq!(lines[2], "██ ▄▀");
        assert_eq!(lines.last().unwrap(), "Done!");
        assert!(!safe_line(&lines[1]));
        assert!(!safe_line(&lines[2]));
    }
    #[test]
    fn oversized_output_cannot_consume_unbounded_memory_or_hide_later_rows() {
        let mut bytes = vec![b'x'; 70000];
        bytes.extend_from_slice(b"\nvisible\n");
        let mut lines = Vec::new();
        forward_lines(bytes.as_slice(), |line| lines.push(line)).unwrap();
        assert_eq!(lines, ["visible"]);
    }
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
