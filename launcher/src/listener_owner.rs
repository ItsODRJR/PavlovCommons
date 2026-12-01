//! Identify the loopback port owner before replacing a Commons helper.
use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};

fn helper_command(image: &Path, args: &[String], port: u16) -> bool {
    args.len() == 4
        && Path::new(&args[0]).canonicalize().ok().as_deref() == Some(image)
        && args[1] == "--discovery-bridge"
        && crate::backend::url(&args[2]).is_ok()
        && args[3] == port.to_string()
}

fn trusted_image(image: &Path, current: &Path, roots: &[PathBuf]) -> bool {
    if image == current { return true; }
    if image.file_name().is_none_or(|v| !v.eq_ignore_ascii_case("PavlovCommons.exe")) { return false; }
    let Some(folder) = image.parent() else { return false; };
    let Some(versions) = folder.parent() else { return false; };
    if versions.file_name().is_none_or(|v| v != "versions") { return false; }
    let Some(root) = versions.parent() else { return false; };
    if !roots.iter().any(|r| r.canonicalize().ok().as_deref() == Some(root))
        || crate::updates::read_install(root).is_err() { return false; }
    let Some(name) = folder.file_name().and_then(|s| s.to_str()) else { return false; };
    let Some((version, digest)) = name.rsplit_once('-') else { return false; };
    semver::Version::parse(version).is_ok() && digest.len() == 12
        && crate::backend::sha256(image).is_ok_and(|hash| hash.starts_with(digest))
}

pub fn replace(port: u16) -> Result<()> {
    #[cfg(windows)]
    { windows::replace(port) }
    #[cfg(not(windows))]
    { let _ = port; anyhow::bail!("Another app is using the community connection port.") }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{ffi::c_void, os::windows::ffi::OsStringExt, ptr};
    type Handle = *mut c_void;
    #[link(name="iphlpapi")]
    unsafe extern "system" { fn GetExtendedTcpTable(table: *mut c_void, size: *mut u32, order: i32, family: u32, class: u32, reserved: u32) -> u32; }
    #[link(name="kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        fn TerminateProcess(process: Handle, code: u32) -> i32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetCurrentProcess() -> Handle;
        fn LocalFree(memory: Handle) -> Handle;
    }
    #[link(name="advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn GetTokenInformation(token: Handle, class: u32, data: *mut c_void, size: u32, needed: *mut u32) -> i32;
        fn EqualSid(first: *mut c_void, second: *mut c_void) -> i32;
    }
    #[link(name="ntdll")]
    unsafe extern "system" { fn NtQueryInformationProcess(process: Handle, class: u32, data: *mut c_void, size: u32, needed: *mut u32) -> i32; }
    #[link(name="shell32")]
    unsafe extern "system" { fn CommandLineToArgvW(line: *const u16, count: *mut i32) -> *mut *mut u16; }
    struct Owned(Handle);
    impl Drop for Owned { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
    fn owner(port: u16) -> Result<Option<u32>> {
        let mut size=0;
        unsafe { GetExtendedTcpTable(ptr::null_mut(), &mut size, 0, 2, 3, 0); }
        ensure!((4..=1024*1024).contains(&size), "Could not inspect the community connection port.");
        let mut table=vec![0u32;(size as usize+3)/4];
        let result=unsafe { GetExtendedTcpTable(table.as_mut_ptr().cast(), &mut size, 0, 2, 3, 0) };
        ensure!(result==0 && table[0] as usize <= (size as usize-4)/24, "Could not inspect the community connection port.");
        let mut found=None;
        for row in table[1..].chunks_exact(6).take(table[0] as usize) {
            if row[0]==2 && row[1]==u32::from_ne_bytes([127,0,0,1]) && u16::from_be(row[2] as u16)==port {
                ensure!(found.is_none_or(|p|p==row[5]), "The community connection port has multiple owners.");
                found=Some(row[5]);
            }
        }
        Ok(found)
    }
    fn image(process: Handle) -> Result<PathBuf> {
        let mut text=vec![0u16;32768];let mut size=text.len() as u32;
        ensure!(unsafe {QueryFullProcessImageNameW(process,0,text.as_mut_ptr(),&mut size)}!=0, "Could not identify the existing listener.");
        PathBuf::from(std::ffi::OsString::from_wide(&text[..size as usize])).canonicalize().context("Could not verify the listener installation.")
    }
    fn user(process: Handle) -> Result<Vec<usize>> {
        let mut token=ptr::null_mut();
        ensure!(unsafe {OpenProcessToken(process,8,&mut token)}!=0, "Could not verify the listener's Windows account.");
        let token=Owned(token);let mut needed=0;
        unsafe {GetTokenInformation(token.0,1,ptr::null_mut(),0,&mut needed);}
        ensure!((8..=65536).contains(&needed),"Invalid listener account information.");
        let mut data=vec![0usize;(needed as usize+std::mem::size_of::<usize>()-1)/std::mem::size_of::<usize>()];
        ensure!(unsafe {GetTokenInformation(token.0,1,data.as_mut_ptr().cast(),needed,&mut needed)}!=0,"Could not verify the listener's Windows account.");
        Ok(data)
    }
    fn args(process: Handle) -> Result<Vec<String>> {
        let mut needed=0;
        unsafe {NtQueryInformationProcess(process,60,ptr::null_mut(),0,&mut needed);}
        ensure!((16..=65536).contains(&needed),"Could not inspect the listener command.");
        let mut data=vec![0usize;(needed as usize+std::mem::size_of::<usize>()-1)/std::mem::size_of::<usize>()];
        let status=unsafe {NtQueryInformationProcess(process,60,data.as_mut_ptr().cast(),needed,&mut needed)};
        ensure!(status>=0,"Could not inspect the listener command.");
        #[repr(C)] struct Unicode { length:u16, maximum:u16, buffer:*const u16 }
        let text=unsafe {&*(data.as_ptr().cast::<Unicode>())};
        let start=data.as_ptr() as usize;let end=start+data.len()*std::mem::size_of::<usize>();let at=text.buffer as usize;
        ensure!(text.length%2==0 && at>=start && at.checked_add(text.length as usize).is_some_and(|n|n<=end),"Invalid listener command.");
        let mut line=unsafe {std::slice::from_raw_parts(text.buffer,text.length as usize/2)}.to_vec();line.push(0);
        let mut count=0;let argv=unsafe {CommandLineToArgvW(line.as_ptr(),&mut count)};
        ensure!(!argv.is_null(),"Could not parse the listener command.");
        let result=(||->Result<Vec<String>> {
            ensure!(count==4,"The port belongs to another Commons process, not its background listener.");
            let mut args=Vec::new();
            for i in 0..count as usize {
                let p=unsafe {*argv.add(i)};let mut n=0;
                while n<32768 && unsafe {*p.add(n)}!=0 {n+=1;}
                ensure!(n<32768,"Invalid listener argument.");
                args.push(String::from_utf16(unsafe {std::slice::from_raw_parts(p,n)})?);
            }
            Ok(args)
        })();
        unsafe {LocalFree(argv.cast());}
        result
    }
    pub(super) fn replace(port: u16) -> Result<()> {
        let Some(pid)=owner(port)? else {anyhow::bail!("Another app is using the community connection port.")};
        ensure!(pid!=std::process::id(),"This process already owns the community connection port.");
        let handle=unsafe {OpenProcess(0x1000|0x100000|1,0,pid)};
        ensure!(!handle.is_null(),"Could not restart the existing community listener.");
        let process=Owned(handle);
        let their_user=user(process.0)?;let our_user=user(unsafe {GetCurrentProcess()})?;
        ensure!(unsafe {EqualSid(their_user[0] as *mut c_void,our_user[0] as *mut c_void)}!=0,"The connection port belongs to another Windows account.");
        let image=image(process.0)?;let current=std::env::current_exe()?.canonicalize()?;
        let mut roots=vec![crate::updates::default_root()];
        if let Some(root)=crate::backend::settings().managed_root {roots.push(root);}
        ensure!(trusted_image(&image,&current,&roots) && helper_command(&image,&args(process.0)?,port),"Another app is using the community connection port; it was left running.");
        // Retain this handle throughout inspection and termination; recheck the
        // actual listener immediately before stopping this exact process.
        ensure!(owner(port)?==Some(pid),"The community listener changed while it was being restarted. Try Play again.");
        ensure!(unsafe {TerminateProcess(process.0,0)}!=0,"Could not restart the existing community listener.");
        ensure!(unsafe {WaitForSingleObject(process.0,5000)}==0,"The old community listener is still shutting down. Try Play again.");
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        #[ignore = "Read-only inspection of an existing local Commons helper"]
        fn inspect_existing_helper_without_stopping_it() {
            let port:u16=std::env::var("COMMONS_INSPECT_LISTENER").unwrap().parse().unwrap();
            let pid=owner(port).unwrap().unwrap();
            let process=Owned(unsafe {OpenProcess(0x1000,0,pid)});assert!(!process.0.is_null());
            let image=image(process.0).unwrap();let arguments=args(process.0).unwrap();
            let their=user(process.0).unwrap();let our=user(unsafe {GetCurrentProcess()}).unwrap();
            assert_ne!(unsafe {EqualSid(their[0] as *mut c_void,our[0] as *mut c_void)},0);
            let current=std::env::current_exe().unwrap().canonicalize().unwrap();
            assert!(trusted_image(&image,&current,&[crate::updates::default_root()]));
            assert!(helper_command(&image,&arguments,port));
            assert_eq!(owner(port).unwrap(),Some(pid));
        }
        #[test] fn identifies_a_real_loopback_listener_and_refuses_the_gui_process() {
            let socket=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port=socket.local_addr().unwrap().port();
            assert_eq!(owner(port).unwrap(),Some(std::process::id()));
            assert!(replace(port).unwrap_err().to_string().contains("This process"));
            assert!(std::net::TcpStream::connect(socket.local_addr().unwrap()).is_ok());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn managed_listener_requires_its_recorded_content_hash() {
        let root=std::env::temp_dir().join(format!("commons-listener-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let seed=root.join("seed.exe");std::fs::write(&seed,b"test application bytes").unwrap();
        let digest=crate::backend::sha256(&seed).unwrap();let directory=format!("0.9.0-{}",&digest[..12]);
        let folder=root.join("versions").join(&directory);std::fs::create_dir_all(&folder).unwrap();
        let image=folder.join("PavlovCommons.exe");std::fs::rename(seed,&image).unwrap();
        crate::backend::save(&root.join("launcher.json"),&serde_json::json!({"app":"PavlovCommons","schema":1,"current":{"version":"0.9.0","directory":directory},"previous":null})).unwrap();
        let current=std::env::current_exe().unwrap().canonicalize().unwrap();let image=image.canonicalize().unwrap();
        assert!(trusted_image(&image,&current,&[root.clone()]));
        assert!(!trusted_image(&image,&current,&[]));
        std::fs::write(&image,b"changed application").unwrap();assert!(!trusted_image(&image,&current,&[root.clone()]));
        assert!(root.canonicalize().unwrap().starts_with(std::env::temp_dir().canonicalize().unwrap()));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test] fn a_name_or_extra_helper_argument_is_not_enough_to_authorize_replacement() {
        let current=std::env::current_exe().unwrap().canonicalize().unwrap();
        let args=vec![current.to_string_lossy().into_owned(),"--discovery-bridge".into(),"https://community.example".into(),"3107".into()];
        assert!(helper_command(&current,&args,3107));
        assert!(!helper_command(&current,&args,3116));
        let mut extra=args.clone();extra.push("--other-task".into());assert!(!helper_command(&current,&extra,3107));
        let mut gui=args;gui[1]="--launcher-start".into();assert!(!helper_command(&current,&gui,3107));
        assert!(!trusted_image(&PathBuf::from("C:/unrelated/PavlovCommons.exe"),&current,&[]));
    }
}
