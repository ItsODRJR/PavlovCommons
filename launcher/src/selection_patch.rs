//! Version-pinned U28 request metadata in the separate community executable.
//! Adds mapLabel beside map. No authentication, networking or game rules change.
use anyhow::{Result, ensure};

pub(crate) fn u16_at(b: &[u8], p: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        b.get(p..p + 2)
            .ok_or_else(|| anyhow::anyhow!("Incomplete game image"))?
            .try_into()?,
    ))
}
pub(crate) fn u32_at(b: &[u8], p: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(p..p + 4)
            .ok_or_else(|| anyhow::anyhow!("Incomplete game image"))?
            .try_into()?,
    ))
}
pub(crate) fn align(n: usize, a: usize) -> usize {
    (n + a - 1) & !(a - 1)
}
pub(crate) fn relative(code: &mut Vec<u8>, base: u32, opcode: &[u8], target: u32) -> Result<()> {
    let next = base as i64 + code.len() as i64 + opcode.len() as i64 + 4;
    let displacement = i32::try_from(target as i64 - next)?;
    code.extend(opcode);
    code.extend(displacement.to_le_bytes());
    Ok(())
}
fn stub(rva: u32) -> Result<Vec<u8>> {
    let mut code = vec![0x48, 0x83, 0xec, 0x38]; // aligned stack and Windows shadow space
    relative(&mut code, rva, &[0xe8], 0x5a99d0)?; // preserve original map field
    let label_ref = code.len();
    code.extend([0x48, 0x8d, 0x05, 0, 0, 0, 0]);
    code.extend([0x48, 0x89, 0x44, 0x24, 0x20]);
    code.extend([0x48, 0xb8]);
    code.extend(0x0000000900000009u64.to_le_bytes());
    code.extend([0x48, 0x89, 0x44, 0x24, 0x28]); // FString key: pointer, length, capacity
    code.extend([0x48, 0x8d, 0x54, 0x24, 0x20]);
    code.extend([0x4d, 0x8d, 0x86, 0x78, 0x02, 0, 0]); // verified UPavlovLobby::MapLabel
    code.extend([0x48, 0x89, 0xf1]); // request held in nonvolatile RSI
    relative(&mut code, rva, &[0xe8], 0x5a99d0)?;
    code.extend([0x48, 0x83, 0xc4, 0x38, 0xc3]);
    let end = code.len();
    let displacement = i32::try_from(end as i64 - (label_ref + 7) as i64)?;
    code[label_ref + 3..label_ref + 7].copy_from_slice(&displacement.to_le_bytes());
    for c in "mapLabel\0".encode_utf16() {
        code.extend(c.to_le_bytes());
    }
    // Unwind data for the added function: sub rsp,56 (UWOP_ALLOC_SMALL).
    while code.len() % 4 != 0 {
        code.push(0);
    }
    code.extend([1, 4, 1, 0, 4, 0x62, 0, 0]);
    Ok(code)
}
pub fn add_label(mut b: Vec<u8>) -> Result<Vec<u8>> {
    let pe = u32_at(&b, 0x3c)? as usize;
    ensure!(
        b.get(pe..pe + 4) == Some(b"PE\0\0") && u16_at(&b, pe + 4)? == 0x8664,
        "Unsupported game image"
    );
    let count = u16_at(&b, pe + 6)? as usize;
    let opt = pe + 24;
    let table = opt + u16_at(&b, pe + 20)? as usize;
    ensure!(
        u16_at(&b, opt)? == 0x20b && count > 0 && count < 64,
        "Unsupported game image"
    );
    let sa = u32_at(&b, opt + 32)? as usize;
    let fa = u32_at(&b, opt + 36)? as usize;
    ensure!(sa == 4096 && fa == 512, "Unexpected game image alignment");
    ensure!(
        u32_at(&b, opt + 112 + 4 * 8)? == 0,
        "Signed images cannot be prepared this way"
    );
    let locate = |rva: u32| -> Result<usize> {
        for i in 0..count {
            let h = table + i * 40;
            let start = u32_at(&b, h + 12)?;
            let size = u32_at(&b, h + 16)?;
            if rva >= start && rva - start < size {
                return Ok(u32_at(&b, h + 20)? as usize + (rva - start) as usize);
            }
        }
        anyhow::bail!("Game metadata address is unavailable")
    };
    let call = locate(0x5c4b14)?;
    ensure!(
        b.get(call..call + 5) == Some(&[0xe8, 0xb7, 0x4e, 0xfe, 0xff]),
        "Game selection code does not match this build"
    );
    let directory = opt + 112 + 3 * 8;
    let old_exception = locate(u32_at(&b, directory)?)?;
    let exception_size = u32_at(&b, directory + 4)? as usize;
    ensure!(
        exception_size % 12 == 0 && exception_size < 4_000_000,
        "Invalid game unwind directory"
    );
    let exceptions = b
        .get(old_exception..old_exception + exception_size)
        .ok_or_else(|| anyhow::anyhow!("Incomplete game unwind directory"))?
        .to_vec();
    let rva = align(u32_at(&b, opt + 56)? as usize, sa) as u32;
    let mut added = stub(rva)?;
    let unwind = rva + added.len() as u32 - 8;
    // The return is immediately before the UTF-16 key.
    let end = added
        .windows(5)
        .position(|w| w == [0x48, 0x83, 0xc4, 0x38, 0xc3])
        .ok_or_else(|| anyhow::anyhow!("Missing selection return"))?
        + 5;
    let new_exception = rva + added.len() as u32;
    added.extend(exceptions);
    added.extend(rva.to_le_bytes());
    added.extend((rva + end as u32).to_le_bytes());
    added.extend(unwind.to_le_bytes());
    // Extend the final relocation section rather than moving original image data.
    let h = table + (count - 1) * 40;
    let last_rva = u32_at(&b, h + 12)? as usize;
    let last_raw = u32_at(&b, h + 20)? as usize;
    let old_size = u32_at(&b, h + 16)? as usize;
    ensure!(
        b.get(h..h + 8) == Some(b".reloc\0\0") && last_raw + old_size == b.len(),
        "Unexpected game image tail"
    );
    let raw = last_raw + (rva as usize - last_rva);
    ensure!(raw >= b.len(), "Selection metadata overlaps original image");
    let raw_size = align(raw - last_raw + added.len(), fa);
    let mut replacement = Vec::new();
    relative(&mut replacement, 0x5c4b14, &[0xe8], rva)?;
    b[call..call + 5].copy_from_slice(&replacement);
    b[opt + 56..opt + 60]
        .copy_from_slice(&(align(rva as usize + added.len(), sa) as u32).to_le_bytes());
    b[opt + 64..opt + 68].fill(0); // checksum not used by this user-mode image
    b[directory..directory + 4].copy_from_slice(&new_exception.to_le_bytes());
    b[directory + 4..directory + 8].copy_from_slice(&((exception_size + 12) as u32).to_le_bytes());
    b[h + 8..h + 12]
        .copy_from_slice(&((rva as usize - last_rva + added.len()) as u32).to_le_bytes());
    b[h + 16..h + 20].copy_from_slice(&(raw_size as u32).to_le_bytes());
    let flags = (u32_at(&b, h + 36)? | 0x60000020) & !0x02000000; // keep added code/unwind mapped, read+execute
    b[h + 36..h + 40].copy_from_slice(&flags.to_le_bytes());
    b.resize(last_raw + raw_size, 0);
    b[raw..raw + added.len()].copy_from_slice(&added);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the locally owned original routing copy; never a bundled fixture"]
    fn verify_owned_routing_copy() {
        use sha2::{Digest, Sha256};
        let source = std::env::var("COMMONS_SELECTION_SOURCE").expect("Owned source required");
        let output = std::env::var("COMMONS_SELECTION_OUTPUT").expect("Private output required");
        let bytes = std::fs::read(source).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            "b1c818da207332bfb9e7b6f2d75a33687d95af485f563e198ca086d1b1fa7392"
        );
        let patched = add_label(bytes).unwrap();
        println!("Prepared selection image: {:x}", Sha256::digest(&patched));
        std::fs::write(output, patched).unwrap();
    }
    #[test]
    fn label_stub_preserves_the_original_setter_and_uses_relative_calls() {
        let b = stub(0x3000000).unwrap();
        assert_eq!(&b[..4], &[0x48, 0x83, 0xec, 0x38]);
        assert_eq!(
            0x3000000i64 + 9 + i32::from_le_bytes(b[5..9].try_into().unwrap()) as i64,
            0x5a99d0
        );
        assert!(
            b.windows(7)
                .any(|w| w == [0x4d, 0x8d, 0x86, 0x78, 0x02, 0, 0])
        );
        assert!(b.windows(18).any(|w| {
            w == "mapLabel\0"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        }));
        assert!(add_label(vec![0; 512]).is_err());
    }
}
