//! U28-only, version-checked reuse of the original VR lobby message/bar event.
//! The original executable and UI assets remain untouched. Input is the locally
//! prepared selection copy; the helper supplies bounded session.progressMessage.
use crate::selection_patch::{align, relative, u16_at, u32_at};
use anyhow::{Result, ensure};

fn text_stub(rva: u32) -> Result<(Vec<u8>, u32, u32)> {
    let mut b = vec![0x48, 0x83, 0xec, 0x68];
    let mut refs = Vec::new();
    // Stack FString keys: pointer, UTF-16 length including NUL, capacity.
    for (offset, text) in [(0x20u8, "session"), (0x30, "progressMessage")] {
        refs.push((b.len(), text));
        b.extend([0x48, 0x8d, 0x05, 0, 0, 0, 0]);
        b.extend([0x48, 0x89, 0x44, 0x24, offset]);
        let n = text.encode_utf16().count() as u32 + 1;
        b.extend([0x48, 0xb8]);
        b.extend(((n as u64) | ((n as u64) << 32)).to_le_bytes());
        b.extend([0x48, 0x89, 0x44, 0x24, offset + 8]);
    }
    // Original callback owns the output FString at its rsp+0x30. Account for
    // this call's return address and the stub's aligned 104-byte stack frame.
    b.extend([0x48, 0x8d, 0x94, 0x24, 0xa0, 0, 0, 0]);
    b.extend([0x4c, 0x8d, 0x44, 0x24, 0x20]);
    b.extend([0x4c, 0x8d, 0x4c, 0x24, 0x30]);
    b.extend([0x4c, 0x89, 0xf9]); // R15 = response JSON object, as in original callback
    relative(&mut b, rva, &[0xe8], 0x58fe40)?; // existing nested string getter
    b.extend([0x48, 0x8b, 0x84, 0x24, 0xa0, 0, 0, 0]); // return allocated text pointer
    b.extend([0x48, 0x83, 0xc4, 0x68, 0xc3]);
    let end = b.len() as u32;
    for (at, text) in refs {
        let target = b.len();
        b[at + 3..at + 7]
            .copy_from_slice(&i32::try_from(target as i64 - (at + 7) as i64)?.to_le_bytes());
        for c in text.encode_utf16().chain([0]) {
            b.extend(c.to_le_bytes());
        }
    }
    while b.len() % 4 != 0 {
        b.push(0);
    }
    let unwind = b.len() as u32;
    b.extend([1, 4, 1, 0, 4, 0xc2, 0, 0]); // UWOP_ALLOC_SMALL, 104 bytes
    Ok((b, end, unwind))
}

fn broadcast_stub(rva: u32) -> Result<Vec<u8>> {
    // Existing payload = FString(16), show progress(bool), progress(float).
    // A zero/unknown download amount keeps the native spinner, without a fake %.
    let mut b = vec![
        0x0f, 0x57, 0xc0, 0xf3, 0x0f, 0x10, 0x4a, 0x14, 0x0f, 0x2f, 0xc8, 0x0f, 0x97, 0x42, 0x10,
    ];
    relative(&mut b, rva, &[0xe9], 0x1ff280)?;
    Ok(b)
}

pub fn add_progress(mut b: Vec<u8>) -> Result<Vec<u8>> {
    let pe = u32_at(&b, 0x3c)? as usize;
    ensure!(
        b.get(pe..pe + 4) == Some(b"PE\0\0") && u16_at(&b, pe + 4)? == 0x8664,
        "Unsupported progress image"
    );
    let count = u16_at(&b, pe + 6)? as usize;
    let opt = pe + 24;
    let table = opt + u16_at(&b, pe + 20)? as usize;
    ensure!(
        (1..64).contains(&count) && u16_at(&b, opt)? == 0x20b,
        "Unsupported progress image"
    );
    ensure!(
        u32_at(&b, opt + 32)? == 4096
            && u32_at(&b, opt + 36)? == 512
            && u32_at(&b, opt + 144)? == 0,
        "Unexpected progress image layout"
    );
    let locate = |rva: u32| -> Result<usize> {
        for i in 0..count {
            let h = table + i * 40;
            let start = u32_at(&b, h + 12)?;
            if rva >= start && rva - start < u32_at(&b, h + 16)? {
                return Ok(u32_at(&b, h + 20)? as usize + (rva - start) as usize);
            }
        }
        anyhow::bail!("Progress address unavailable")
    };
    let text = locate(0x5bbe2a)?;
    let broadcast = locate(0x5bbecc)?;
    let condition = locate(0x5bbda8)?;
    ensure!(
        b.get(text..text + 7) == Some(&[0x33, 0xd2, 0x4c, 0x89, 0x64, 0x24, 0x30]),
        "Unexpected progress text code"
    );
    ensure!(
        b.get(broadcast..broadcast + 5) == Some(&[0xe8, 0xaf, 0x33, 0xc4, 0xff]),
        "Unexpected progress event code"
    );
    ensure!(
        b.get(condition..condition + 6) == Some(&[0x0f, 0x86, 0x45, 0x01, 0, 0]),
        "Unexpected progress guard"
    );
    let directory = opt + 136;
    let old = locate(u32_at(&b, directory)?)?;
    let size = u32_at(&b, directory + 4)? as usize;
    ensure!(
        size % 12 == 0 && size < 4_000_000,
        "Invalid progress unwind table"
    );
    let exceptions = b
        .get(old..old + size)
        .ok_or_else(|| anyhow::anyhow!("Incomplete progress unwind table"))?
        .to_vec();
    let rva = align(u32_at(&b, opt + 56)? as usize, 4096) as u32;
    let (mut added, end, unwind) = text_stub(rva)?;
    while added.len() % 16 != 0 {
        added.push(0);
    }
    let event_rva = rva + added.len() as u32;
    added.extend(broadcast_stub(event_rva)?);
    while added.len() % 4 != 0 {
        added.push(0);
    }
    let exception_rva = rva + added.len() as u32;
    added.extend(exceptions);
    for n in [rva, rva + end, rva + unwind] {
        added.extend(n.to_le_bytes());
    }
    let mut call = Vec::new();
    relative(&mut call, 0x5bbe2a, &[0xe8], rva)?;
    call.extend([0x48, 0x89, 0xc3]); // RBX owns the string, original code frees it.
    b[text..text + 0x41].fill(0x90);
    b[text..text + call.len()].copy_from_slice(&call);
    call.clear();
    relative(&mut call, 0x5bbecc, &[0xe8], event_rva)?;
    b[broadcast..broadcast + 5].copy_from_slice(&call);
    b[condition + 1] = 0x82; // unknown amount zero still updates text, negative is rejected
    let h = table + (count - 1) * 40;
    let last_rva = u32_at(&b, h + 12)? as usize;
    let last_raw = u32_at(&b, h + 20)? as usize;
    ensure!(
        b.get(h..h + 8) == Some(b".reloc\0\0")
            && last_raw + u32_at(&b, h + 16)? as usize == b.len(),
        "Unexpected progress image tail"
    );
    let raw = last_raw + rva as usize - last_rva;
    ensure!(raw >= b.len(), "Progress code overlaps original image");
    let raw_size = align(raw - last_raw + added.len(), 512);
    b[opt + 56..opt + 60]
        .copy_from_slice(&(align(rva as usize + added.len(), 4096) as u32).to_le_bytes());
    b[opt + 64..opt + 68].fill(0);
    b[directory..directory + 4].copy_from_slice(&exception_rva.to_le_bytes());
    b[directory + 4..directory + 8].copy_from_slice(&((size + 12) as u32).to_le_bytes());
    b[h + 8..h + 12]
        .copy_from_slice(&((rva as usize - last_rva + added.len()) as u32).to_le_bytes());
    b[h + 16..h + 20].copy_from_slice(&(raw_size as u32).to_le_bytes());
    let flags = (u32_at(&b, h + 36)? | 0x60000020) & !0x02000000;
    b[h + 36..h + 40].copy_from_slice(&flags.to_le_bytes());
    b.resize(last_raw + raw_size, 0);
    b[raw..raw + added.len()].copy_from_slice(&added);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the locally owned prepared U28 executable"]
    fn verify_owned_progress_copy() {
        use sha2::{Digest, Sha256};
        let source = std::env::var("COMMONS_PROGRESS_SOURCE").unwrap();
        let output = std::env::var("COMMONS_PROGRESS_OUTPUT").unwrap();
        let b = std::fs::read(source).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&b)),
            "0b634c3f82d23af11c86b02340bdb6d6baeb2e2bd40a3bf064122ac486b1f47e"
        );
        let b = add_progress(b).unwrap();
        println!("Prepared progress image: {:x}", Sha256::digest(&b));
        std::fs::write(output, b).unwrap();
    }
}
