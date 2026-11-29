//! Local-demo certificate generation. Production operators manage their own TLS identity.
use anyhow::{Context, Result};
use std::io::Write;
fn main() -> Result<()> {
    let folder = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .context("Certificate directory missing")?,
    );
    std::fs::create_dir_all(&folder)?;
    let name = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "localhost".into());
    let certificate = rcgen::generate_simple_self_signed(vec![name])?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(folder.join("relay-key.pem"))?
        .write_all(certificate.signing_key.serialize_pem().as_bytes())?;
    options
        .open(folder.join("relay-cert.pem"))?
        .write_all(certificate.cert.pem().as_bytes())?;
    println!("Created private local-demo TLS identity");
    Ok(())
}
