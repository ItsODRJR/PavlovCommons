//! Steam-supported item registration/download, isolated from the GUI process.
use crate::{backend, model::*};
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub fn connect_account(base:&str,build:Build,sdk:Build,folder:&Path)->Result<()> {
    #[cfg(windows)] {windows::account(base,build,sdk,folder)}
    #[cfg(not(windows))] {let _=(base,build,sdk,folder);anyhow::bail!("Steam desktop sign-in currently requires Windows.")}
}

pub fn run(build: Build, folder: &Path, id: &str, output: &Path) -> Result<()> {
    crate::workshop::item_id(id)?;
    ensure!(
        output.parent() == Some(backend::root().join("WorkshopJobs").as_path()),
        "Invalid Workshop job path"
    );
    #[cfg(windows)]
    {
        windows::install(build, folder, id.parse()?, output)
    }
    #[cfg(not(windows))]
    {
        let _ = (build, folder, output);
        anyhow::bail!("Automatic Steam Workshop setup currently requires Windows.")
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ffi::{CStr, c_char, c_void},
        os::windows::ffi::OsStrExt,
        ptr,
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }
    type Void = unsafe extern "C" fn();
    type Handle = unsafe extern "C" fn() -> i32;
    type GetUgc = unsafe extern "C" fn(i32, *const c_char) -> *mut c_void;
    type ItemState = unsafe extern "C" fn(*mut c_void, u64) -> u32;
    type Subscribe = unsafe extern "C" fn(*mut c_void, u64) -> u64;
    type Download = unsafe extern "C" fn(*mut c_void, u64, bool) -> bool;
    type Progress = unsafe extern "C" fn(*mut c_void, u64, *mut u64, *mut u64) -> bool;
    type InstallInfo =
        unsafe extern "C" fn(*mut c_void, u64, *mut u64, *mut c_char, u32, *mut u32) -> bool;
    type Register = unsafe extern "C" fn(*mut Callback, i32);
    type Unregister = unsafe extern "C" fn(*mut Callback);
    struct Api {
        module: *mut c_void,
        shutdown: Option<Void>,
    }
    impl Api {
        unsafe fn symbol<T: Copy>(&self, name: &'static [u8]) -> Result<T> {
            let p = unsafe { GetProcAddress(self.module, name.as_ptr()) };
            ensure!(
                !p.is_null(),
                "The original Steam SDK does not support Workshop setup."
            );
            ensure!(
                std::mem::size_of::<T>() == std::mem::size_of_val(&p),
                "Invalid Steam function signature"
            );
            Ok(unsafe { std::mem::transmute_copy(&p) })
        }
    }
    impl Drop for Api {
        fn drop(&mut self) {
            unsafe {
                if let Some(shutdown) = self.shutdown {
                    shutdown();
                }
                FreeLibrary(self.module);
            }
        }
    }
    pub fn account(base:&str,build:Build,sdk:Build,folder:&Path)->Result<()> {
        let library=folder.join("Pavlov/Binaries/Win64/steam_api64.dll");
        ensure!(backend::sha256(&library)?==sdk.steam_hash(),"The game's original Steam files need repair before sign-in.");
        let path:Vec<u16>=library.as_os_str().encode_wide().chain(Some(0)).collect();
        let module=unsafe {LoadLibraryExW(path.as_ptr(),ptr::null_mut(),0x900)};
        ensure!(!module.is_null(),"Could not load the original Steam SDK.");
        let mut api=Api{module,shutdown:None};
        unsafe {
            let init:unsafe extern "C" fn()->bool=api.symbol(b"SteamAPI_Init\0")?;
            ensure!(init(),"Sign in to the Steam app with an account that owns Pavlov, then Continue.");
            api.shutdown=Some(api.symbol(b"SteamAPI_Shutdown\0")?);
            let get_user:Handle=api.symbol(b"SteamAPI_GetHSteamUser\0")?;
            let get_pipe:Handle=api.symbol(b"SteamAPI_GetHSteamPipe\0")?;
            let get:GetUgc=api.symbol(b"SteamInternal_FindOrCreateUserInterface\0")?;
            let user=get(get_user(),b"SteamUser021\0".as_ptr().cast());
            ensure!(!user.is_null(),"Steam account access is unavailable. Update Steam and try again.");
            let logged_on:unsafe extern "C" fn(*mut c_void)->bool=api.symbol(b"SteamAPI_ISteamUser_BLoggedOn\0")?;
            let identity:unsafe extern "C" fn(*mut c_void)->u64=api.symbol(b"SteamAPI_ISteamUser_GetSteamID\0")?;
            let steam_id=identity(user).to_string();
            if crate::native_lobbies::reuse_steam_account(base,build,&steam_id) {return Ok(());}
            ensure!(logged_on(user),"Sign in to the Steam app, then Continue.");
            let request:unsafe extern "C" fn(*mut c_void,*mut u8,i32,*mut u32)->u32=api.symbol(b"SteamAPI_ISteamUser_GetAuthSessionTicket\0")?;
            let cancel:unsafe extern "C" fn(*mut c_void,u32)=api.symbol(b"SteamAPI_ISteamUser_CancelAuthTicket\0")?;
            let mut bytes=vec![0u8;4096];let mut size=0;
            let handle=request(user,bytes.as_mut_ptr(),bytes.len() as i32,&mut size);
            ensure!(handle!=0&&size>0&&size<=4096,"Steam could not create a sign-in ticket.");
            let result=(||->Result<()> {
                #[repr(C)] struct Event {user:i32,id:i32,data:*const u8,size:i32}
                let init:Void=api.symbol(b"SteamAPI_ManualDispatch_Init\0")?;
                let frame:unsafe extern "C" fn(i32)=api.symbol(b"SteamAPI_ManualDispatch_RunFrame\0")?;
                let next:unsafe extern "C" fn(i32,*mut Event)->bool=api.symbol(b"SteamAPI_ManualDispatch_GetNextCallback\0")?;
                let free:unsafe extern "C" fn(i32)=api.symbol(b"SteamAPI_ManualDispatch_FreeLastCallback\0")?;
                init();let pipe=get_pipe();let until=Instant::now()+Duration::from_secs(15);let mut confirmed=false;
                while Instant::now()<until&&!confirmed {
                    frame(pipe);let mut event=Event{user:0,id:0,data:ptr::null(),size:0};
                    while next(pipe,&mut event) {
                        if event.id==163 && event.size>=8 && !event.data.is_null() {
                            let got=ptr::read_unaligned(event.data.cast::<u32>());let result=ptr::read_unaligned(event.data.add(4).cast::<i32>());
                            if got==handle && result==1 {confirmed=true;}
                        }
                        free(pipe);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                ensure!(confirmed,"Steam did not confirm sign-in. Check its connection and try again.");
                let ticket:String=bytes[..size as usize].iter().map(|v|format!("{v:02x}")).collect();
                crate::native_lobbies::connect_steam_ticket(base,build,&ticket,&steam_id)
            })();
            cancel(user,handle);bytes.fill(0);result
        }
    }
    // Public Steam CCallbackBase ABI: Run, call-result Run, and size. Each SDK
    // owns registration; this object stays at a stable address until unregistered.
    #[repr(C)]
    struct CallbackVtable {
        run: unsafe extern "C" fn(*mut Callback, *const DownloadResult),
        call_result: unsafe extern "C" fn(*mut Callback, *const DownloadResult, bool, u64),
        size: unsafe extern "C" fn(*mut Callback) -> i32,
    }
    #[repr(C)]
    struct Callback {
        vtable: *const CallbackVtable,
        flags: u8,
        padding: [u8; 3],
        callback_id: i32,
        item: u64,
        result: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DownloadResult {
        app: u32,
        item: u64,
        result: i32,
    }
    unsafe extern "C" fn received(this: *mut Callback, event: *const DownloadResult) {
        if this.is_null() || event.is_null() {
            return;
        }
        let event = unsafe { ptr::read_unaligned(event) };
        if event.app == 555160 && event.item == unsafe { (*this).item } {
            unsafe {
                (*this).result = event.result;
            }
        }
    }
    unsafe extern "C" fn received_call(
        this: *mut Callback,
        event: *const DownloadResult,
        _failed: bool,
        _call: u64,
    ) {
        unsafe {
            received(this, event);
        }
    }
    unsafe extern "C" fn callback_size(_this: *mut Callback) -> i32 {
        std::mem::size_of::<DownloadResult>() as i32
    }
    static VTABLE: CallbackVtable = CallbackVtable {
        run: received,
        call_result: received_call,
        size: callback_size,
    };

    pub fn install(build: Build, folder: &Path, item: u64, output: &Path) -> Result<()> {
        let library = folder.join("Pavlov/Binaries/Win64/steam_api64.dll");
        ensure!(
            backend::sha256(&library)? == build.steam_hash(),
            "The game's original Steam files need repair before map setup."
        );
        let path: Vec<u16> = library.as_os_str().encode_wide().chain(Some(0)).collect();
        let module =
            unsafe { LoadLibraryExW(path.as_ptr(), ptr::null_mut(), 0x00000100 | 0x00000800) };
        ensure!(
            !module.is_null(),
            "Could not load the game's original Steam SDK."
        );
        let mut api = Api {
            module,
            shutdown: None,
        };
        unsafe {
            let init: unsafe extern "C" fn() -> bool = api.symbol(b"SteamAPI_Init\0")?;
            ensure!(
                init(),
                "Open Steam with the account that owns Pavlov, then try Play again."
            );
            api.shutdown = Some(api.symbol(b"SteamAPI_Shutdown\0")?);
            let user: Handle = api.symbol(b"SteamAPI_GetHSteamUser\0")?;
            let get: GetUgc = api.symbol(b"SteamInternal_FindOrCreateUserInterface\0")?;
            // Match the interface used by this unchanged original game/SDK pair.
            let version: &[u8] = match build {
                Build::Update22 => b"STEAMUGC_INTERFACE_VERSION013\0",
                Build::Update28 => b"STEAMUGC_INTERFACE_VERSION014\0",
            };
            let ugc = get(user(), version.as_ptr().cast());
            ensure!(
                !ugc.is_null(),
                "Steam Workshop isn't available for this installed build."
            );
            let state: ItemState = api.symbol(b"SteamAPI_ISteamUGC_GetItemState\0")?;
            let subscribe: Subscribe = api.symbol(b"SteamAPI_ISteamUGC_SubscribeItem\0")?;
            let download: Download = api.symbol(b"SteamAPI_ISteamUGC_DownloadItem\0")?;
            let progress: Progress = api.symbol(b"SteamAPI_ISteamUGC_GetItemDownloadInfo\0")?;
            let info: InstallInfo = api.symbol(b"SteamAPI_ISteamUGC_GetItemInstallInfo\0")?;
            let callbacks: Void = api.symbol(b"SteamAPI_RunCallbacks\0")?;
            let register: Register = api.symbol(b"SteamAPI_RegisterCallback\0")?;
            let unregister: Unregister = api.symbol(b"SteamAPI_UnregisterCallback\0")?;
            if state(ugc, item) & 1 == 0 {
                backend::save(output, &json!({"state":"subscribing"}))?;
                ensure!(
                    subscribe(ugc, item) != 0,
                    "Steam could not subscribe to this map."
                );
                let start = Instant::now();
                while state(ugc, item) & 1 == 0 && start.elapsed() < Duration::from_secs(30) {
                    callbacks();
                    std::thread::sleep(Duration::from_millis(100));
                }
                ensure!(
                    state(ugc, item) & 1 != 0,
                    "Steam did not confirm the subscription. The item may be unavailable or restricted."
                );
            }
            // A fully installed, current item needs no new download/callback.
            let current = state(ugc, item);
            let mut callback = Box::new(Callback {
                vtable: &VTABLE,
                flags: 0,
                padding: [0; 3],
                callback_id: 3406,
                item,
                result: 0,
            });
            register(&mut *callback, 3406);
            let result = (|| -> Result<PathBuf> {
                if current & 4 == 0 || current & (8 | 16 | 32) != 0 {
                    ensure!(
                        download(ugc, item, false),
                        "Steam refused the map download. Check its download queue and your Steam connection."
                    );
                    let start = Instant::now();
                    let mut last = Instant::now() - Duration::from_secs(2);
                    while callback.result == 0 && start.elapsed() < Duration::from_secs(600) {
                        callbacks();
                        if last.elapsed() >= Duration::from_secs(1) {
                            let (mut done, mut total) = (0, 0);
                            progress(ugc, item, &mut done, &mut total);
                            backend::save(
                                output,
                                &json!({"state":"downloading","downloaded":done,"total":total}),
                            )?;
                            last = Instant::now();
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    ensure!(
                        callback.result != 0,
                        "Steam's map download timed out. Check its download queue and try again."
                    );
                    ensure!(
                        callback.result == 1,
                        "Steam could not finish installing this map (result {}).",
                        callback.result
                    );
                }
                let mut bytes = 0;
                let mut stamp = 0;
                let mut directory = vec![0u8; 32768];
                ensure!(
                    info(
                        ugc,
                        item,
                        &mut bytes,
                        directory.as_mut_ptr().cast(),
                        directory.len() as u32,
                        &mut stamp
                    ),
                    "Steam finished downloading but hasn't registered the map's install location."
                );
                let folder = PathBuf::from(
                    CStr::from_ptr(directory.as_ptr().cast())
                        .to_str()
                        .context("Steam returned an unreadable map location.")?,
                );
                ensure!(
                    folder.is_absolute() && folder.is_dir(),
                    "Steam returned an invalid map folder."
                );
                Ok(folder)
            })();
            unregister(&mut *callback);
            let installed = result?;
            backend::save(output, &json!({"state":"installed","folder":installed}))?;
        }
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn callbacks_ignore_other_apps_and_items() {
            assert_eq!(std::mem::size_of::<DownloadResult>(), 24);
            let mut callback = Callback {
                vtable: &VTABLE,
                flags: 0,
                padding: [0; 3],
                callback_id: 3406,
                item: 123,
                result: 0,
            };
            unsafe {
                received(
                    &mut callback,
                    &DownloadResult {
                        app: 440,
                        item: 123,
                        result: 1,
                    },
                );
                received(
                    &mut callback,
                    &DownloadResult {
                        app: 555160,
                        item: 999,
                        result: 1,
                    },
                );
            }
            assert_eq!(callback.result, 0);
            unsafe {
                received(
                    &mut callback,
                    &DownloadResult {
                        app: 555160,
                        item: 123,
                        result: 9,
                    },
                );
            }
            assert_eq!(callback.result, 9);
        }
    }
}
