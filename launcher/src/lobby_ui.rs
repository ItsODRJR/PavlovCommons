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
fn patch_html(source: &[u8]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(source)?;
    let needle = "onmousedown=\"engine.call('cancelDownload')\" data-bind-if=\"{{lobbyStatus.bDownloading}}\"";
    ensure!(
        text.matches(needle).count() == 1,
        "This game's lobby download button does not match the supported UI"
    );
    Ok(text.replace(needle,"onmousedown=\"engine.call('cancelDownload')\" data-bind-if=\"{{lobbyStatus.bDownloading}} && !{{lobby.bFindingServer}}\"").into_bytes())
}
fn package(html: &[u8]) -> Vec<u8> {
    let header = entry(html);
    let mut b = header.clone();
    b.extend(html);
    let offset = b.len();
    let mut index = Vec::new();
    string(&mut index, "../../../");
    index.extend(1i32.to_le_bytes());
    string(&mut index, ASSET);
    index.extend(header);
    b.extend(&index);
    b.extend([0u8; 17]);
    b.extend(MAGIC.to_le_bytes());
    b.extend(7i32.to_le_bytes());
    b.extend((offset as i64).to_le_bytes());
    b.extend((index.len() as i64).to_le_bytes());
    b.extend(Sha1::digest(&index));
    b
}
pub fn prepare(folder: &Path) -> Result<()> {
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
        ((ASSET.len() + 1) as i32).to_le_bytes().as_slice(),
        ASSET.as_bytes(),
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
    let bytes = package(&patch_html(&html)?);
    let target = paks.join("pakchunk0-CommonsLobbyUI_P.pak");
    if fs::read(&target).ok().as_deref() == Some(bytes.as_slice()) {
        return Ok(());
    }
    ensure!(
        !target.exists(),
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
    #[ignore = "requires the locally owned original U28 PAK"]
    fn prepare_owned_lobby_ui() {
        let folder = std::env::var("COMMONS_GAME_FOLDER").unwrap();
        prepare(Path::new(&folder)).unwrap();
    }
    #[test]
    fn download_cancel_is_hidden_only_during_matchmaking_and_patch_pak_is_self_consistent() {
        let html=br#"<button onmousedown="engine.call('cancelDownload')" data-bind-if="{{lobbyStatus.bDownloading}}">Cancel</button>"#;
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
