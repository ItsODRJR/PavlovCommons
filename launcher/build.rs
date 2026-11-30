//! Embed the Windows Explorer/shortcut icon using the installed Windows SDK.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=../public/brand/app.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    assert_eq!(
        env::var("CARGO_CFG_TARGET_ENV").as_deref(),
        Ok("msvc"),
        "Windows builds require the documented MSVC toolchain."
    );
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = manifest
        .join("../public/brand/app.ico")
        .canonicalize()
        .unwrap();
    let resource = out.join("commons.rc");
    let compiled = out.join("commons.res");
    fs::write(
        &resource,
        format!(
            "1 ICON \"{}\"\n",
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    let mut candidates = Vec::new();
    if let Some(value) = env::var_os("RC") {
        candidates.push(PathBuf::from(value));
    }
    candidates.push(PathBuf::from("rc.exe"));
    let kits = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(
                env::var_os("ProgramFiles(x86)").unwrap_or("C:/Program Files (x86)".into()),
            )
            .join("Windows Kits/10")
        });
    if let Ok(dirs) = fs::read_dir(kits.join("bin")) {
        let mut dirs: Vec<_> = dirs
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("10."))
            })
            .collect();
        dirs.sort();
        dirs.reverse();
        candidates.extend(dirs.into_iter().map(|p| p.join("x64/rc.exe")));
    }
    let compiler = candidates
        .into_iter()
        .find(|p| Command::new(p).arg("/?").output().is_ok())
        .expect("Windows SDK rc.exe is required to embed the app icon.");
    let status = Command::new(compiler)
        .arg("/nologo")
        .arg("/fo")
        .arg(&compiled)
        .arg(&resource)
        .status()
        .expect("Could not run the Windows resource compiler");
    assert!(status.success(), "Could not compile the launcher icon");
    println!(
        "cargo:rustc-link-arg-bin=pavlov-commons={}",
        compiled.display()
    );
}
