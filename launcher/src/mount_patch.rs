//! U28: carry the verified Workshop ID into the original lobby join path.
//! UWorkshop::DownloadCustomMap then mounts the installed package and emits its
//! normal completion callback before connecting. Never bypass Steam checks.
use crate::selection_patch::{align, relative, u16_at, u32_at};
use anyhow::{Result, ensure};
fn stub(rva: u32) -> Result<(Vec<u8>, u32, u32)> {
    let mut b = vec![
        0x48, 0x83, 0xec, 0x78, 0x48, 0x89, 0x4c, 0x24, 0x20, 0x89, 0x54, 0x24, 0x28,
    ];
    let mut strings = Vec::new();
    for (slot, text) in [(0x30u8, "session"), (0x40, "clientMap"), (0x60, "MAP")] {
        strings.push((b.len(), text));
        b.extend([0x48, 0x8d, 0x05, 0, 0, 0, 0]);
        b.extend([0x48, 0x89, 0x44, 0x24, slot]);
        let n = text.len() as u64 + 1;
        b.extend([0x48, 0xb8]);
        b.extend((n | (n << 32)).to_le_bytes());
        b.extend([0x48, 0x89, 0x44, 0x24, slot + 8]);
    }
    b.extend([
        0x4c, 0x89, 0xf9, 0x48, 0x8d, 0x54, 0x24, 0x50, 0x4c, 0x8d, 0x44, 0x24, 0x30, 0x4c, 0x8d,
        0x4c, 0x24, 0x40,
    ]);
    relative(&mut b, rva, &[0xe8], 0x58fe40)?;
    b.extend([0x4c, 0x8b, 0x44, 0x24, 0x50, 0x4d, 0x85, 0xc0]);
    let mut skips = Vec::new();
    fn branch(b: &mut Vec<u8>, opcode: u8) -> usize {
        b.extend([0x0f, opcode]);
        let at = b.len();
        b.extend([0; 4]);
        at
    }
    skips.push(branch(&mut b, 0x84));
    b.extend([0x8b, 0x4c, 0x24, 0x58, 0x83, 0xf9, 5]);
    skips.push(branch(&mut b, 0x82));
    b.extend([0x83, 0xf9, 24]);
    skips.push(branch(&mut b, 0x87));
    b.extend([0x41, 0x81, 0x38, 0x55, 0, 0x47, 0]);
    skips.push(branch(&mut b, 0x85));
    b.extend([0x66, 0x41, 0x83, 0x78, 4, 0x43]);
    skips.push(branch(&mut b, 0x85));
    b.extend([0xba, 3, 0, 0, 0]);
    let digits = b.len();
    b.extend([0x41, 0x0f, 0xb7, 0x04, 0x50, 0x66, 0x85, 0xc0]);
    let terminated = branch(&mut b, 0x84);
    b.extend([0x83, 0xf8, 0x30]);
    skips.push(branch(&mut b, 0x82));
    b.extend([0x83, 0xf8, 0x39]);
    skips.push(branch(&mut b, 0x87));
    b.extend([0xff, 0xc2, 0x39, 0xca]);
    let repeat = branch(&mut b, 0x82);
    let no_null = b.len();
    b.extend([0xe9, 0, 0, 0, 0]);
    skips.push(no_null + 1);
    let end_digits = b.len();
    b[terminated..terminated + 4]
        .copy_from_slice(&((end_digits as i32) - (terminated as i32 + 4)).to_le_bytes());
    b[repeat..repeat + 4].copy_from_slice(&((digits as i32) - (repeat as i32 + 4)).to_le_bytes());
    b.extend([0x8d, 0x41, 0xff, 0x39, 0xc2]);
    skips.push(branch(&mut b, 0x85));
    // Keep both the native shared lobby attribute and its local FString in sync.
    b.extend([
        0x48, 0x8b, 0x4c, 0x24, 0x20, 0x48, 0x8d, 0x54, 0x24, 0x60, 0x4c, 0x8d, 0x44, 0x24, 0x50,
    ]);
    relative(&mut b, rva, &[0xe8], 0x5a81d0)?;
    b.extend([
        0x48, 0x8b, 0x4c, 0x24, 0x20, 0x48, 0x81, 0xc1, 0x68, 2, 0, 0, 0x48, 0x8d, 0x54, 0x24, 0x50,
    ]);
    relative(&mut b, rva, &[0xe8], 0x1dd330)?;
    let cleanup = b.len();
    for at in skips {
        b[at..at + 4].copy_from_slice(&((cleanup as i32) - (at as i32 + 4)).to_le_bytes());
    }
    b.extend([0x48, 0x8b, 0x4c, 0x24, 0x50, 0x48, 0x85, 0xc9]);
    let empty = branch(&mut b, 0x84);
    relative(&mut b, rva, &[0xe8], 0x7161b0)?;
    let original = b.len();
    b[empty..empty + 4].copy_from_slice(&((original as i32) - (empty as i32 + 4)).to_le_bytes());
    b.extend([0x48, 0x8b, 0x4c, 0x24, 0x20, 0x8b, 0x54, 0x24, 0x28]);
    relative(&mut b, rva, &[0xe8], 0x5e3cb0)?;
    b.extend([0x48, 0x83, 0xc4, 0x78, 0xc3]);
    let end = b.len() as u32;
    for (at, text) in strings {
        let target = b.len();
        b[at + 3..at + 7].copy_from_slice(&((target as i32) - (at as i32 + 7)).to_le_bytes());
        for c in text.encode_utf16().chain([0]) {
            b.extend(c.to_le_bytes());
        }
    }
    while b.len() % 4 != 0 {
        b.push(0);
    }
    let unwind = b.len() as u32;
    b.extend([1, 4, 1, 0, 4, 0xe2, 0, 0]);
    Ok((b, end, unwind))
}
pub fn add_mount(mut b: Vec<u8>) -> Result<Vec<u8>> {
    let pe = u32_at(&b, 0x3c)? as usize;
    ensure!(
        b.get(pe..pe + 4) == Some(b"PE\0\0") && u16_at(&b, pe + 4)? == 0x8664,
        "Unsupported native map preparation image"
    );
    let count = u16_at(&b, pe + 6)? as usize;
    let opt = pe + 24;
    let table = opt + u16_at(&b, pe + 20)? as usize;
    ensure!(
        (1..64).contains(&count)
            && u16_at(&b, opt)? == 0x20b
            && u32_at(&b, opt + 32)? == 4096
            && u32_at(&b, opt + 36)? == 512
            && u32_at(&b, opt + 144)? == 0,
        "Unexpected native map preparation layout"
    );
    let locate = |rva: u32| -> Result<usize> {
        for i in 0..count {
            let h = table + i * 40;
            let start = u32_at(&b, h + 12)?;
            if rva >= start && rva - start < u32_at(&b, h + 16)? {
                return Ok(u32_at(&b, h + 20)? as usize + (rva - start) as usize);
            }
        }
        anyhow::bail!("Native map preparation address unavailable")
    };
    let call = locate(0x5bc01b)?;
    ensure!(
        b.get(call..call + 5) == Some(&[0xe8, 0x90, 0x7c, 2, 0]),
        "Native join state code changed"
    );
    let lookup=locate(0x5c09c1)?;
    let mut expected_lookup=Vec::new();relative(&mut expected_lookup,0x5c09c1,&[0xe8],0x58e3c0)?;
    ensure!(b.get(lookup..lookup+5)==Some(expected_lookup.as_slice()),"Native installed-map lookup changed");
    let directory = opt + 136;
    let old = locate(u32_at(&b, directory)?)?;
    let size = u32_at(&b, directory + 4)? as usize;
    ensure!(
        size % 12 == 0 && size < 4_000_000,
        "Invalid native map preparation unwind table"
    );
    let exceptions = b
        .get(old..old + size)
        .ok_or_else(|| anyhow::anyhow!("Incomplete unwind table"))?
        .to_vec();
    let rva = align(u32_at(&b, opt + 56)? as usize, 4096) as u32;
    let (mut added, end, unwind) = stub(rva)?;
    while added.len()%16!=0 {added.push(0);}
    let lookup_rva=rva+added.len() as u32;
    added.extend(mounted_lookup(lookup_rva)?);
    while added.len()%4!=0 {added.push(0);}
    let new_directory = rva + added.len() as u32;
    added.extend(exceptions);
    for n in [rva, rva + end, rva + unwind] {
        added.extend(n.to_le_bytes());
    }
    let mut replacement = Vec::new();
    relative(&mut replacement, 0x5bc01b, &[0xe8], rva)?;
    b[call..call + 5].copy_from_slice(&replacement);
    replacement.clear();relative(&mut replacement,0x5c09c1,&[0xe8],lookup_rva)?;
    b[lookup..lookup+5].copy_from_slice(&replacement);
    let h = table + (count - 1) * 40;
    let last_rva = u32_at(&b, h + 12)? as usize;
    let last_raw = u32_at(&b, h + 20)? as usize;
    ensure!(
        b.get(h..h + 8) == Some(b".reloc\0\0")
            && last_raw + u32_at(&b, h + 16)? as usize == b.len(),
        "Unexpected native map preparation tail"
    );
    let raw = last_raw + rva as usize - last_rva;
    ensure!(raw >= b.len(), "Native map preparation overlaps game data");
    let raw_size = align(raw - last_raw + added.len(), 512);
    b[opt + 56..opt + 60]
        .copy_from_slice(&(align(rva as usize + added.len(), 4096) as u32).to_le_bytes());
    b[opt + 64..opt + 68].fill(0);
    b[directory..directory + 4].copy_from_slice(&new_directory.to_le_bytes());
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
fn mounted_lookup(rva:u32)->Result<Vec<u8>> {
    // An existing map definition is metadata, not proof that its freshly
    // downloaded PAK is mounted. UGC selections must take the original native
    // Workshop preparation/callback branch even when that metadata is cached.
    // Stock maps retain the original lookup. This is a leaf/tail-call stub.
    let mut b=vec![0x83,0x7a,8,5];let mut branches=Vec::new();
    fn jump(b:&mut Vec<u8>,condition:u8)->usize {b.extend([0x0f,condition]);let at=b.len();b.extend([0;4]);at}
    branches.push(jump(&mut b,0x82));b.extend([0x4c,0x8b,2,0x4d,0x85,0xc0]);branches.push(jump(&mut b,0x84));
    b.extend([0x41,0x81,0x38,0x55,0,0x47,0]);branches.push(jump(&mut b,0x85));
    b.extend([0x66,0x41,0x83,0x78,4,0x43]);branches.push(jump(&mut b,0x85));b.extend([0x31,0xc0,0xc3]);
    let original=b.len();for at in branches {b[at..at+4].copy_from_slice(&((original as i32)-(at as i32+4)).to_le_bytes());}
    relative(&mut b,rva,&[0xe9],0x58e3c0)?;Ok(b)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the locally owned U28 progress copy"]
    fn verify_owned_mount_copy() {
        use sha2::{Digest, Sha256};
        let b = std::fs::read(std::env::var("COMMONS_MOUNT_SOURCE").unwrap()).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&b)),
            "f43344020fef985154c0ac2d44bb42aaf80d9a0667c7a3fccb75fe5470f1f0ba"
        );
        let b = add_mount(b).unwrap();
        println!("Native map preparation image: {:x}", Sha256::digest(&b));
        std::fs::write(std::env::var("COMMONS_MOUNT_OUTPUT").unwrap(), b).unwrap();
    }
}
