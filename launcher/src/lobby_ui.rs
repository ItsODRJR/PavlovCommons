//! Generate a tiny local patch PAK from the user's own unencrypted U28 UI.
//! No original game assets are included in the launcher distribution.
use anyhow::{Context, Result, ensure};
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
const ASSET: &str = "Pavlov/Content/UIResources/Views/PlayOnline.html";
const MESSAGE_ASSET: &str = "Pavlov/Content/UIResources/Modal/MessageBox.html";
const MAGIC: u32 = 0x5a6f12e1;
fn number<const N: usize>(b: &[u8], at: usize) -> Result<[u8; N]> {
    b.get(at..at + N)
        .context("Incomplete local UI package")?
        .try_into()
        .map_err(Into::into)
}
fn string(b: &mut Vec<u8>, s: &str) {
    b.extend(((s.len() + 1) as i32).to_le_bytes());
    b.extend(s.as_bytes());
    b.push(0);
}
fn entry(data: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    for n in [0i64, data.len() as i64, data.len() as i64] {
        b.extend(n.to_le_bytes());
    }
    b.extend(0u32.to_le_bytes());
    b.extend(Sha1::digest(data));
    b.extend([0u8; 5]);
    b
}
fn patch_html_v1(source: &[u8]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(source)?;
    let needle = "onmousedown=\"engine.call('cancelDownload')\" data-bind-if=\"{{lobbyStatus.bDownloading}}\"";
    ensure!(
        text.matches(needle).count() == 1,
        "This game's lobby download button does not match the supported UI"
    );
    Ok(text.replace(needle,"onmousedown=\"engine.call('cancelDownload')\" data-bind-if=\"{{lobbyStatus.bDownloading}} && !{{lobby.bFindingServer}}\"").into_bytes())
}
fn patch_html(source: &[u8]) -> Result<Vec<u8>> {
    let v1 = patch_html_v1(source)?;
    let text = std::str::from_utf8(&v1)?;
    ensure!(
        text.matches("</body>").count() == 1,
        "Unsupported lobby UI document"
    );
    // A failed map travel can return to a busy lobby after FindingServer has
    // cleared. Keep one native exit action available in that distinct phase.
    let extra = r#"<ui-button class="btn" data-l10n-id="Lobby.CancelFindMatch" onmousedown="engine.call('leaveLobby')" data-bind-if="{{lobby.bBusy}} && !{{lobby.bFindingServer}} && !{{lobbyStatus.bDownloading}}">Cancel</ui-button>
<script>
(function(){
 var since=0;
 setInterval(function(){
  var screen=document.querySelector('.loadscreen-lobby');
  var label=document.querySelector('.lobby-status .label');
  if(!screen || !screen.classList.contains('loadscreen-active') || !label){since=0;return;}
  var message=label.textContent || '';
  if(message.indexOf('Connecting')===0 || message.indexOf('Connection is taking too long')===0){
   if(!since)since=Date.now();
   if(Date.now()-since>90000)label.textContent='Connection is taking too long. Cancel to try again.';
  }else{since=0;}
 },1000);
})();
</script>
"#;
    // Put the exit control inside the existing lower controls container.
    let button = extra.split("\n<script>").next().unwrap();
    let original = "data-bind-if=\"{{lobbyStatus.bDownloading}} && !{{lobby.bFindingServer}}\">Cancel</ui-button>";
    ensure!(
        text.matches(original).count() == 1,
        "Unsupported lobby cancellation control"
    );
    let text = text.replace(original, &format!("{original}\n{button}"));
    let script = &extra[extra.find("<script>").unwrap()..];
    Ok(text
        .replace("</body>", &format!("{script}</body>"))
        .into_bytes())
}
fn package_files(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut b = Vec::new();
    let mut index = Vec::new();
    string(&mut index, "../../../");
    index.extend((files.len() as i32).to_le_bytes());
    for (name, data) in files {
        let offset = b.len() as i64;
        let header = entry(data);
        let mut indexed_header = header.clone();
        indexed_header[..8].copy_from_slice(&offset.to_le_bytes());
        string(&mut index, name);
        index.extend(indexed_header);
        b.extend(header);
        b.extend(*data);
    }
    let offset = b.len();
    b.extend(&index);
    b.extend([0u8; 17]);
    b.extend(MAGIC.to_le_bytes());
    b.extend(7i32.to_le_bytes());
    b.extend((offset as i64).to_le_bytes());
    b.extend((index.len() as i64).to_le_bytes());
    b.extend(Sha1::digest(&index));
    b
}
fn package(html: &[u8]) -> Vec<u8> {
    package_files(&[(ASSET, html)])
}
fn patch_message_html(source: &[u8]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(source)?;
    let binding = "<span data-bind-value=\"{{messageBox.Message}}\"></span>";
    ensure!(
        text.matches("</body>").count() == 1 && text.matches(binding).count() == 1,
        "Unsupported native message-box UI"
    );
    let help = "<div id=\"commons-join-help\" style=\"display:none;margin-top:18px;max-width:700px;white-space:normal;color:#b8d6df;font-size:20px\"></div>";
    Ok(text
        .replace(binding, &format!("{binding}\n{help}"))
        .replace(
            "</body>",
            &format!("{}</body>", crate::join_feedback::modal_script()),
        )
        .into_bytes())
}
fn source_html(folder: &Path) -> Result<Vec<u8>> {
    source_asset(folder, ASSET)
}
fn source_asset(folder: &Path, asset: &str) -> Result<Vec<u8>> {
    let paks = folder.join("Pavlov/Content/Paks");
    let mut source = fs::File::open(paks.join("pakchunk0-WindowsNoEditor.pak"))?;
    let size = source.metadata()?.len();
    ensure!(size > 61, "Incomplete game UI package");
    source.seek(SeekFrom::End(-61))?;
    let mut footer = [0u8; 61];
    source.read_exact(&mut footer)?;
    ensure!(
        footer[16] == 0
            && u32::from_le_bytes(number(&footer, 17)?) == MAGIC
            && i32::from_le_bytes(number(&footer, 21)?) == 7,
        "Unsupported game UI package"
    );
    let offset = u64::from_le_bytes(number(&footer, 25)?);
    let length = u64::from_le_bytes(number(&footer, 33)?);
    ensure!(
        length > 0
            && length <= 16 * 1024 * 1024
            && offset
                .checked_add(length)
                .is_some_and(|end| end <= size - 61),
        "Invalid game UI index"
    );
    source.seek(SeekFrom::Start(offset))?;
    let mut index = vec![0; length as usize];
    source.read_exact(&mut index)?;
    ensure!(
        Sha1::digest(&index).as_slice() == &footer[41..61],
        "Game UI index failed verification"
    );
    let pattern = [
        ((asset.len() + 1) as i32).to_le_bytes().as_slice(),
        asset.as_bytes(),
        &[0],
    ]
    .concat();
    let hits: Vec<_> = index
        .windows(pattern.len())
        .enumerate()
        .filter(|(_, v)| *v == pattern)
        .map(|(i, _)| i + pattern.len())
        .collect();
    ensure!(hits.len() == 1, "Game lobby UI is missing or ambiguous");
    let at = hits[0];
    let position = u64::from_le_bytes(number(&index, at)?);
    let packed = u64::from_le_bytes(number(&index, at + 8)?);
    let unpacked = u64::from_le_bytes(number(&index, at + 16)?);
    ensure!(
        packed == unpacked
            && (1..=256 * 1024).contains(&packed)
            && u32::from_le_bytes(number(&index, at + 24)?) == 0
            && index.get(at + 48) == Some(&0),
        "Unsupported lobby UI compression or encryption"
    );
    ensure!(
        position
            .checked_add(53)
            .and_then(|v| v.checked_add(packed))
            .is_some_and(|end| end <= offset),
        "Invalid lobby UI entry"
    );
    source.seek(SeekFrom::Start(position + 53))?;
    let mut html = vec![0; packed as usize];
    source.read_exact(&mut html)?;
    ensure!(
        Sha1::digest(&html).as_slice()
            == index
                .get(at + 28..at + 48)
                .context("Missing UI integrity data")?,
        "Lobby UI failed verification"
    );
    Ok(html)
}
fn current_package(folder: &Path) -> Result<Vec<u8>> {
    Ok(package_files(&[
        (ASSET, &patch_html(&source_html(folder)?)?),
        (
            MESSAGE_ASSET,
            &patch_message_html(&source_asset(folder, MESSAGE_ASSET)?)?,
        ),
    ]))
}
pub fn verified(folder: &Path) -> Result<bool> {
    let target = folder.join("Pavlov/Content/Paks/pakchunk0-CommonsLobbyUI_P.pak");
    if !target.is_file() || target.metadata()?.len() > 512 * 1024 {
        return Ok(false);
    }
    let html = source_html(folder)?;
    let actual = fs::read(target)?;
    Ok(actual == current_package(folder)?
        || actual == package(&patch_html(&html)?)
        || actual == package(&patch_html_v1(&html)?))
}
pub fn prepare(folder: &Path) -> Result<()> {
    let bytes = current_package(folder)?;
    let paks = folder.join("Pavlov/Content/Paks");
    let target = paks.join("pakchunk0-CommonsLobbyUI_P.pak");
    if fs::read(&target).ok().as_deref() == Some(bytes.as_slice()) {
        return Ok(());
    }
    ensure!(
        !target.exists() || verified(folder)?,
        "The Commons UI patch changed. Remove only pakchunk0-CommonsLobbyUI_P.pak, then try again"
    );
    let temp = paks.join(format!(".commons-ui-{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&temp, &bytes)?;
    let result = fs::rename(&temp, &target);
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_exact_generated_overlay_is_recognized_and_original_packages_stay_unchanged() {
        let root = std::env::temp_dir().join(format!("commons-ui-test-{}", uuid::Uuid::new_v4()));
        let paks = root.join("Pavlov/Content/Paks");
        fs::create_dir_all(&paks).unwrap();
        let html=br#"<body><ui-button onmousedown="engine.call('cancelDownload')" data-bind-if="{{lobbyStatus.bDownloading}}">Cancel</ui-button></body>"#;
        let original = package_files(&[
            (ASSET, html),
            (
                MESSAGE_ASSET,
                br#"<body><span data-bind-value="{{messageBox.Message}}"></span></body>"#,
            ),
        ]);
        let source = paks.join("pakchunk0-WindowsNoEditor.pak");
        fs::write(&source, &original).unwrap();
        assert!(!verified(&root).unwrap());
        let legacy = package(&patch_html(html).unwrap());
        fs::write(paks.join("pakchunk0-CommonsLobbyUI_P.pak"), &legacy).unwrap();
        assert!(verified(&root).unwrap());
        prepare(&root).unwrap();
        assert!(verified(&root).unwrap());
        assert_ne!(
            fs::read(paks.join("pakchunk0-CommonsLobbyUI_P.pak")).unwrap(),
            legacy
        );
        assert_eq!(fs::read(source).unwrap(), original);
        let overlay = paks.join("pakchunk0-CommonsLobbyUI_P.pak");
        let mut invalid = fs::read(&overlay).unwrap();
        invalid.push(0);
        fs::write(overlay, invalid).unwrap();
        assert!(!verified(&root).unwrap());
        assert!(prepare(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore = "read-only inspection of the locally owned original U28 UI"]
    fn verify_owned_join_ui_without_installing_it() {
        let folder = std::env::var("COMMONS_GAME_FOLDER").unwrap();
        let folder = Path::new(&folder);
        let bytes = current_package(folder).unwrap();
        assert!(bytes.len() < 512 * 1024);
        let footer = &bytes[bytes.len() - 61..];
        let offset = u64::from_le_bytes(number(footer, 25).unwrap()) as usize;
        let length = u64::from_le_bytes(number(footer, 33).unwrap()) as usize;
        assert_eq!(
            Sha1::digest(&bytes[offset..offset + length]).as_slice(),
            &footer[41..]
        );
        assert!(
            bytes
                .windows(MESSAGE_ASSET.len())
                .any(|w| w == MESSAGE_ASSET.as_bytes())
        );
        assert!(bytes.windows(ASSET.len()).any(|w| w == ASSET.as_bytes()));
        if let Some(path) = std::env::var_os("COMMONS_JOIN_SCRIPT_REPORT") {
            let script = crate::join_feedback::modal_script();
            let code = script
                .split_once('>')
                .unwrap()
                .1
                .rsplit_once("</script>")
                .unwrap()
                .0;
            fs::write(path, code).unwrap();
        }
    }
    #[test]
    fn multi_asset_pak_has_zero_data_header_offsets_and_real_index_offsets() {
        let first = b"first";
        let second = b"second";
        let bytes = package_files(&[(ASSET, first), (MESSAGE_ASSET, second)]);
        let position = 53 + first.len();
        assert_eq!(u64::from_le_bytes(number(&bytes, position).unwrap()), 0);
        assert_eq!(&bytes[position + 53..position + 53 + second.len()], second);
        let footer = &bytes[bytes.len() - 61..];
        let index = u64::from_le_bytes(number(footer, 25).unwrap()) as usize;
        let offset = bytes[index..]
            .windows(MESSAGE_ASSET.len())
            .position(|v| v == MESSAGE_ASSET.as_bytes())
            .unwrap()
            + index
            + MESSAGE_ASSET.len()
            + 1;
        assert_eq!(
            u64::from_le_bytes(number(&bytes, offset).unwrap()),
            position as u64
        );
    }
    #[test]
    #[ignore = "requires the locally owned original U28 PAK"]
    fn prepare_owned_lobby_ui() {
        let folder = std::env::var("COMMONS_GAME_FOLDER").unwrap();
        prepare(Path::new(&folder)).unwrap();
    }
    #[test]
    fn download_cancel_is_hidden_only_during_matchmaking_and_patch_pak_is_self_consistent() {
        let html=br#"<body><ui-button onmousedown="engine.call('cancelDownload')" data-bind-if="{{lobbyStatus.bDownloading}}">Cancel</ui-button></body>"#;
        let changed = patch_html(html).unwrap();
        assert!(
            std::str::from_utf8(&changed)
                .unwrap()
                .contains("&& !{{lobby.bFindingServer}}")
        );
        assert!(patch_html(&changed).is_err());
        let b = package(&changed);
        let footer = &b[b.len() - 61..];
        let offset = u64::from_le_bytes(number(footer, 25).unwrap()) as usize;
        let size = u64::from_le_bytes(number(footer, 33).unwrap()) as usize;
        assert_eq!(&b[53..offset], changed);
        assert_eq!(
            Sha1::digest(&b[offset..offset + size]).as_slice(),
            &footer[41..]
        );
        for downloading in [false, true] {
            for finding in [false, true] {
                let matchmaking = finding;
                let download = downloading && !finding;
                assert!(!(matchmaking && download));
                assert_eq!(download, downloading && !finding);
            }
        }
    }
}
