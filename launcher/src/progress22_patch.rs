//! Exact U22 client callback adapter; original executable is never changed.
//! Reuses the native FString/bError status delegate (U22 has no U28 bar event).
use anyhow::{Result, ensure};
use crate::selection_patch::{align, relative, u16_at, u32_at};

fn stub(rva:u32)->Result<(Vec<u8>,u32,u32)> {
    let mut b=vec![0x48,0x81,0xec,0x98,0,0,0];
    relative(&mut b,rva,&[0xe8],0x993660)?; // original status getter
    b.extend([0x48,0x89,0x84,0x24,0x80,0,0,0]);
    b.extend([0x0f,0x57,0xc0,0x0f,0x11,0x44,0x24,0x30]);
    let key=b.len();b.extend([0x48,0x8d,0x05,0,0,0,0]);
    b.extend([0x48,0x89,0x44,0x24,0x50,0x48,0xb8]);
    b.extend(0x0000001000000010u64.to_le_bytes()); // progressMessage + NUL
    b.extend([0x48,0x89,0x44,0x24,0x58]);
    b.extend([0x48,0x8b,0x8c,0x24,0xe8,0,0,0]); // parent's JSON rsp+48
    b.extend([0x48,0x8d,0x54,0x24,0x30,0x4c,0x8d,0x44,0x24,0x50]);
    relative(&mut b,rva,&[0xe8],0x993660)?;
    // Getter returns owned FString. Native message event consumes that string.
    b.extend([0x48,0x8b,0x44,0x24,0x30,0x48,0x85,0xc0]);
    let empty=b.len();b.extend([0x0f,0x84,0,0,0,0]);
    b.extend([0x4c,0x89,0xe9]); // original weak game-instance pointer R13
    relative(&mut b,rva,&[0xe8],0xb17d10)?;
    b.extend([0x48,0x8d,0x88,0x70,0x02,0,0,0x48,0x8d,0x54,0x24,0x30,0x45,0x33,0xc0]);
    relative(&mut b,rva,&[0xe8],0x8109c0)?;
    let done=b.len();
    b[empty+2..empty+6].copy_from_slice(&i32::try_from(done as i64-(empty+6) as i64)?.to_le_bytes());
    b.extend([0x48,0x8b,0x84,0x24,0x80,0,0,0,0x48,0x81,0xc4,0x98,0,0,0,0xc3]);
    let end=b.len() as u32;
    let at=b.len();b[key+3..key+7].copy_from_slice(&i32::try_from(at as i64-(key+7) as i64)?.to_le_bytes());
    for c in "progressMessage\0".encode_utf16(){b.extend(c.to_le_bytes());}
    while b.len()%4!=0 {b.push(0);}
    let unwind=b.len() as u32;
    b.extend([1,7,2,0,7,1,19,0]); // UWOP_ALLOC_LARGE, 152 bytes
    Ok((b,end,unwind))
}
pub fn prepare(mut b:Vec<u8>)->Result<Vec<u8>> {
    use sha2::{Digest,Sha256};
    ensure!(format!("{:x}",Sha256::digest(&b))==crate::model::Build::Update22.exe_hash(),"Unsupported Update 22 client");
    let pe=u32_at(&b,0x3c)? as usize;let opt=pe+24;
    ensure!(u16_at(&b,pe+4)?==0x8664 && u16_at(&b,opt)?==0x20b && u32_at(&b,opt+144)?==0,"Unsupported U22 image layout");
    let count=u16_at(&b,pe+6)? as usize;let table=opt+u16_at(&b,pe+20)? as usize;
    ensure!((1..64).contains(&count) && u32_at(&b,opt+32)?==4096 && u32_at(&b,opt+36)?==512,"Unsupported U22 sections");
    let locate=|rva:u32|->Result<usize>{for i in 0..count {let h=table+i*40;let start=u32_at(&b,h+12)?;if rva>=start && rva-start<u32_at(&b,h+16)? {return Ok(u32_at(&b,h+20)? as usize+(rva-start) as usize);}}anyhow::bail!("Missing U22 address")};
    let call=locate(0x7c2fd7)?;
    ensure!(b.get(call..call+5)==Some(&[0xe8,0x84,0x06,0x1d,0]),"Unexpected U22 status callback");
    let directory=opt+136;let old=locate(u32_at(&b,directory)?)?;let size=u32_at(&b,directory+4)? as usize;
    ensure!(size%12==0 && size<4_000_000,"Invalid U22 unwind directory");
    let exceptions=b.get(old..old+size).ok_or_else(||anyhow::anyhow!("Incomplete U22 unwind data"))?.to_vec();
    let rva=align(u32_at(&b,opt+56)? as usize,4096) as u32;
    let (mut added,end,unwind)=stub(rva)?;let exception=rva+added.len() as u32;
    added.extend(exceptions);for n in [rva,rva+end,rva+unwind]{added.extend(n.to_le_bytes());}
    let h=table+(count-1)*40;let last_rva=u32_at(&b,h+12)? as usize;let last_raw=u32_at(&b,h+20)? as usize;
    ensure!(b.get(h..h+8)==Some(b".reloc\0\0") && last_raw+u32_at(&b,h+16)? as usize==b.len(),"Unexpected U22 tail");
    let raw=last_raw+rva as usize-last_rva;ensure!(raw>=b.len(),"Overlapping U22 code");
    let raw_size=align(raw-last_raw+added.len(),512);
    let mut hook=Vec::new();relative(&mut hook,0x7c2fd7,&[0xe8],rva)?;b[call..call+5].copy_from_slice(&hook);
    b[opt+56..opt+60].copy_from_slice(&(align(rva as usize+added.len(),4096) as u32).to_le_bytes());b[opt+64..opt+68].fill(0);
    b[directory..directory+4].copy_from_slice(&exception.to_le_bytes());b[directory+4..directory+8].copy_from_slice(&((size+12) as u32).to_le_bytes());
    b[h+8..h+12].copy_from_slice(&((rva as usize-last_rva+added.len()) as u32).to_le_bytes());b[h+16..h+20].copy_from_slice(&(raw_size as u32).to_le_bytes());
    let flags=(u32_at(&b,h+36)?|0x60000020)&!0x02000000;b[h+36..h+40].copy_from_slice(&flags.to_le_bytes());
    b.resize(last_raw+raw_size,0);b[raw..raw+added.len()].copy_from_slice(&added);Ok(b)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_other_builds(){assert!(prepare(vec![0;1024]).is_err());}
    #[test]
    #[ignore="requires the user's original U22 client"]
    fn owned_u22_progress_copy(){let b=std::fs::read(std::env::var("COMMONS_U22_SOURCE").unwrap()).unwrap();let b=prepare(b).unwrap();use sha2::{Digest,Sha256};println!("U22 progress copy {:x}",Sha256::digest(&b));std::fs::write(std::env::var("COMMONS_U22_OUTPUT").unwrap(),b).unwrap();}
}
