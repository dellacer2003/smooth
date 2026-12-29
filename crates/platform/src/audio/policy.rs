//! Windows 11 policy ABI. Layout reference:
//! https://github.com/File-New-Project/EarTrumpet/blob/master/EarTrumpet/Interop/MMDeviceAPI/IAudioPolicyConfigFactoryVariantFor21H2.cs
//! An unavailable interface never falls back to changing a system default.
use super::{flow, invalid, Flow};
use windows::core::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::WinRT::RoGetActivationFactory;

#[repr(transparent)]
#[derive(Clone)]
pub(super) struct Policy(IUnknown);

unsafe impl Interface for Policy {
    type Vtable = Table;
    const IID: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
}

#[repr(C)]
pub(super) struct Table {
    base: IInspectable_Vtbl,
    reserved: [usize; 19],
    set: unsafe extern "system" fn(*mut std::ffi::c_void, u32, EDataFlow, ERole, *mut std::ffi::c_void) -> HRESULT,
    get: unsafe extern "system" fn(*mut std::ffi::c_void, u32, EDataFlow, ERole, *mut HSTRING) -> HRESULT,
}

const PREFIX: &str = r"\\?\SWD#MMDEVAPI#";
fn suffix(f: Flow) -> &'static str {
    match f {
        Flow::Output => "#{e6327cad-dcec-4949-ae8a-991e976a79d2}",
        Flow::Input => "#{2eef81be-33fa-4800-9670-1cd474972c3f}",
    }
}
fn pack(id: &str, f: Flow) -> String {
    if id.is_empty() {
        String::new()
    } else {
        format!("{PREFIX}{id}{}", suffix(f))
    }
}
fn unpack(value: &str, f: Flow) -> Result<String> {
    if value.is_empty() {
        return Ok(String::new());
    }
    let value = value.to_ascii_lowercase();
    value.strip_prefix(&PREFIX.to_ascii_lowercase()).and_then(|s| s.strip_suffix(suffix(f))).map(str::to_owned).ok_or_else(invalid)
}
impl Policy {
    pub fn open() -> Option<Self> {
        unsafe { RoGetActivationFactory(h!("Windows.Media.Internal.AudioPolicyConfig")).ok() }
    }

    fn get(&self, pid: u32, f: Flow, role: ERole) -> Result<String> {
        let mut v = HSTRING::new();
        unsafe {
            (self.vtable().get)(self.as_raw(), pid, flow(f), role, &mut v).ok()?;
        }
        unpack(&v.to_string_lossy(), f)
    }
    pub fn read(&self, pid: u32, f: Flow) -> Result<String> {
        self.get(pid, f, eMultimedia)
    }
    fn put(&self, pid: u32, f: Flow, r: ERole, id: &str) -> Result<()> {
        let h = HSTRING::from(pack(id, f));
        unsafe { (self.vtable().set)(self.as_raw(), pid, flow(f), r, std::mem::transmute_copy(&h)).ok() }
    }
    pub fn set(&self, pid: u32, f: Flow, id: &str) -> Result<()> {
        // The Windows volume mixer updates console and multimedia together.
        // Communications can have a separate choice, which must survive.
        let roles = [eMultimedia, eConsole];
        let old = roles.map(|r| self.get(pid, f, r)).into_iter().collect::<Result<Vec<_>>>()?;
        for (i, r) in roles.into_iter().enumerate() {
            if self.put(pid, f, r, id).is_err() || !self.get(pid, f, r).is_ok_and(|s| s.eq_ignore_ascii_case(id)) {
                for j in (0..=i).rev() {
                    let _ = self.put(pid, f, roles[j], &old[j]);
                }
                return Err(invalid());
            }
        }
        Ok(())
    }
}

#[test]
fn preferred_device_ids_are_directional() {
    let id = "{0.0.0.00000000}.{abc}";
    assert_eq!(unpack(&pack(id, Flow::Input), Flow::Input).unwrap(), id);
    assert!(unpack(&pack(id, Flow::Output), Flow::Input).is_err());
    assert_eq!(pack("", Flow::Output), "");
}

/// Manual integration check. A silent render session in this test executable
/// supplies the Windows identity for both preferences. Never open a microphone.
#[test]
#[ignore = "requires Windows audio devices and temporarily changes this test binary's own preferences"]
fn own_silent_session_roundtrip() -> Result<()> {
    use super::*;
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let e = enumerator()?;
        let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let fmt = client.GetMixFormat()?;
        let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, fmt, None);
        CoTaskMemFree(Some(fmt as _));
        init?;
        client.Start()?;
        let pid = std::process::id();
        let before = inspect()?;
        let system = defaults()?;
        let policy = Some(Policy::open().ok_or_else(invalid)?);
        // Observe changes from a second policy client through the same
        // background watcher the popup uses, with no synthetic refresh.
        let (tx, rx) = std::sync::mpsc::channel();
        let watch = start(std::sync::Arc::new(move |snapshot| {
            let _ = tx.send(snapshot);
        }));
        watch.send(Cmd::Watch(true)).unwrap();
        let seen = |direction: Flow, expected: &str| {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
            while let Ok(sound) = rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) {
                if sound.sessions.iter().any(|s| s.preference(direction).is_some_and(|x| x.owner.pid == pid && x.device.eq_ignore_ascii_case(expected))) {
                    return true;
                }
            }
            false
        };
        assert!(seen(Flow::Input, ""));
        for direction in [Flow::Input, Flow::Output] {
            let s = before.sessions.iter().find(|s| s.target.instances.iter().any(|i| i.pid == pid)).expect("own playback session");
            let pref = s.preference(direction).expect("Windows policy for this test executable");
            assert_eq!(pref.owner.pid, pid);
            let owner = Owner { exe: s.exe.clone(), source: Flow::Output, endpoint: s.target.endpoint.clone(), instance: pref.owner.clone() };
            let (choices, default) = if direction == Flow::Input { (&before.mic.devices, &before.mic.device) } else { (&before.devices, &before.device) };
            let id = choices.iter().find(|d| d.id != *default && d.id != pref.device).expect("a second endpoint").id.clone();
            let p = policy.as_ref().unwrap();
            let old_console = p.get(pid, direction, eConsole)?;
            let old_calls = p.get(pid, direction, eCommunications)?;
            assert!(old_console.is_empty() && pref.device.is_empty(), "only run with a clean test profile");
            let result = (|| -> Result<bool> {
                apply(&e, &Cmd::Route(direction, owner, id.clone()), &policy)?;
                if !seen(direction, &id) {
                    return Err(invalid());
                }
                let other = Policy::open().ok_or_else(invalid)?;
                let readback = other.read(pid, direction)?;
                let console = other.get(pid, direction, eConsole)?;
                let calls = other.get(pid, direction, eCommunications)?;
                // IMMDeviceEnumerator resolves defaults for the calling process.
                // The test should see its override here, not the system device.
                let current = defaults()?;
                let which = usize::from(direction == Flow::Input);
                Ok(readback.eq_ignore_ascii_case(&id)
                    && console.eq_ignore_ascii_case(&id)
                    && calls == old_calls
                    && current[which][1].eq_ignore_ascii_case(&id)
                    && current[1 - which] == system[1 - which])
            })();
            let restore = p.set(pid, direction, "");
            eprintln!("{direction:?}: set/read = {result:?}, restore = {restore:?}");
            restore?;
            assert!(p.read(pid, direction)?.is_empty());
            assert!(result?);
            assert!(seen(direction, ""));
        }
        watch.send(Cmd::Watch(false)).unwrap();
        let _ = client.Stop();
        assert_eq!(defaults()?, system);
    }
    Ok(())
}
