//! Opt-in browser mixer. The only inbound data is a bounded list of tab states.
use crate::{
    jobs::{Link, Msg},
    state::State,
    wire,
};
use serde::Deserialize;
use serde_json::Value;
use smooth_platform::util;
use std::{
    fs::File,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle},
    sync::mpsc::{self, SyncSender},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{Com::CoCreateGuid, Pipes::*, Registry::HKEY_CURRENT_USER},
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key(pub u64, pub String);

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub key: String,
    pub title: String,
    pub muted: bool,
    pub audible: bool,
    pub gain: Option<f32>,
    #[serde(default)]
    pub sinks: Vec<String>,
    #[serde(default, rename = "sinkKeys")]
    pub sink_keys: Vec<String>,
    #[serde(default)]
    pub sink: usize,
    #[serde(default)]
    pub inputs: Vec<String>,
    #[serde(default)]
    pub input: usize,
    #[serde(default)]
    pub sending: Option<bool>,
    #[serde(default)]
    pub error: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    version: u8,
    pub browser: String,
    pub tabs: Vec<Tab>,
}

pub struct Connection {
    pub data: Snapshot,
    tx: SyncSender<Value>,
}

pub fn send(st: &State, key: &Key, action: Value) {
    if let Some(c) = st.browsers.get(&key.0) {
        if c.data.tabs.iter().any(|t| t.key == key.1) {
            let _ = c.tx.try_send(serde_json::json!({"version":1,"key":key.1,"action":action}));
        }
    }
}

fn parse(bytes: &[u8]) -> Option<Snapshot> {
    let data: Snapshot = serde_json::from_slice(bytes).ok()?;
    let mut keys = std::collections::HashSet::new();
    let label = |s: &String| s.len() <= 512 && !s.chars().any(char::is_control);
    if data.version != 1
        || !matches!(data.browser.as_str(), "Chrome" | "Edge")
        || data.tabs.len() > 64
        || data.tabs.iter().any(|t| {
            !keys.insert(&t.key)
                || t.key.is_empty()
                || t.key.len() > 64
                || !label(&t.title)
                || t.gain.is_some_and(|g| !(0.0..=1.0).contains(&g))
                || t.sinks.len() > 32
                || (!t.sink_keys.is_empty()
                    && (t.sink_keys.len() != t.sinks.len()
                        || t.sink_keys.iter().any(|key| key.is_empty() || key.len() > 64 || !label(key))
                        || t.sink_keys.iter().collect::<std::collections::HashSet<_>>().len() != t.sink_keys.len()))
                || t.inputs.len() > 32
                || !t.sinks.iter().chain(&t.inputs).all(label)
                || t.sink > t.sinks.len()
                || t.input > t.inputs.len()
        })
    {
        return None;
    }
    Some(data)
}

// Two one-way streams keep blocking reads independent of writes. Only the owner
// can open them. No network, polling, or shell actions from a browser message.
fn pipe(name: &str) -> io::Result<File> {
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;OW)"), SDDL_REVISION_1, &mut sd, None).map_err(io::Error::other)?;
        let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, ..Default::default() };
        let h = CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_DUPLEX, PIPE_REJECT_REMOTE_CLIENTS, 16, 8192, 8192, 0, Some(&sa));
        let err = io::Error::last_os_error();
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        if h.is_invalid() {
            return Err(err);
        }
        Ok(File::from_raw_handle(h.0))
    }
}
fn accept(f: &File) -> io::Result<()> {
    match unsafe { ConnectNamedPipe(HANDLE(f.as_raw_handle()), None) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
        Err(e) => Err(io::Error::other(e)),
    }
}
fn session(link: Link, id: u64, name: &str, mut input: File) -> io::Result<()> {
    let ticket = unsafe { CoCreateGuid() }.map_err(io::Error::other)?.to_u128();
    let mut output = pipe(&format!("{name}-{ticket:032x}"))?;
    wire::write(&mut input, &ticket.to_le_bytes())?;
    accept(&output)?;
    let (tx, rx) = mpsc::sync_channel::<Value>(128);
    util::thread("audio commands", move || {
        for action in rx {
            if wire::write(&mut output, action.to_string().as_bytes()).is_err() {
                break;
            }
        }
    });
    while let Ok(frame) = wire::read(&mut input) {
        let Some(data) = parse(&frame) else { break };
        link.send(Msg::Browser(id, Some(Connection { data, tx: tx.clone() })));
    }
    link.send(Msg::Browser(id, None));
    Ok(())
}
pub fn listen(link: &Link, mixer_only: bool) {
    let Some(name) = wire::channel() else { return };
    if !mixer_only && std::env::var_os("SMOOTH_HOME").is_some() {
        return;
    }
    let link = link.clone();
    util::thread("browser audio", move || {
        for id in 1u64.. {
            let Ok(input) = pipe(&name) else { break };
            if accept(&input).is_err() {
                break;
            }
            let link = link.clone();
            let n = name.clone();
            util::thread("browser tabs", move || {
                let _ = session(link, id, &n, input);
            });
        }
    });
}

pub fn unregister() {
    let Some(root) = std::env::var_os("LOCALAPPDATA") else { return };
    let folder = std::path::PathBuf::from(root).join("Smooth");
    let manifest = folder.join("org.smooth.audio.json");
    for vendor in [r"Google\Chrome", r"Microsoft\Edge"] {
        let path = format!(r"Software\{vendor}\NativeMessagingHosts\org.smooth.audio");
        if util::reg_text(HKEY_CURRENT_USER, &path, "").is_some_and(|s| std::path::Path::new(&s) == manifest) {
            util::reg_delete_tree(HKEY_CURRENT_USER, &path);
        }
    }
    let _ = std::fs::remove_file(folder.join("audio-channel"));
    let _ = std::fs::remove_file(manifest);
}

pub fn demo() -> Connection {
    let (tx, _) = mpsc::sync_channel(1);
    Connection {
        tx,
        data: Snapshot {
            version: 1,
            browser: "Edge".into(),
            tabs: vec![
                Tab {
                    key: "sample".into(),
                    title: "Studio · Jazz".into(),
                    audible: true,
                    gain: Some(0.42),
                    sinks: vec!["USB Audio".into()],
                    sink_keys: vec!["sample-speaker".into()],
                    sink: 1,
                    ..Default::default()
                },
                Tab { key: "call".into(), title: "WebRTC".into(), inputs: vec!["USB Microphone".into()], sending: Some(false), ..Default::default() },
            ],
        },
    }
}

#[test]
fn local_pipe_round_trip() {
    use std::time::Duration;
    let name = format!(r"\\.\pipe\SmoothTest-{}", std::process::id());
    let input = pipe(&name).unwrap();
    let (link, rx) = Link::new(0);
    let host = name.clone();
    std::thread::spawn(move || {
        accept(&input).unwrap();
        session(link, 41, &host, input).unwrap();
    });
    let open = |name: &str| File::options().read(true).write(true).open(name).unwrap();
    let mut send = open(&name);
    let token = u128::from_le_bytes(wire::read(&mut send).unwrap().try_into().unwrap());
    let mut receive = open(&format!("{name}-{token:032x}"));
    wire::write(&mut send, br#"{"version":1,"browser":"Chrome","tabs":[]}"#).unwrap();
    let wait = || rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let Msg::Browser(41, Some(c)) = wait() else { panic!() };
    c.tx.send(serde_json::json!({"op":"focus"})).unwrap();
    assert_eq!(wire::read(&mut receive).unwrap(), br#"{"op":"focus"}"#);
    drop(send);
    assert!(matches!(wait(), Msg::Browser(41, None)));
}

#[test]
fn accept_only_tab_snapshots() {
    let tab = serde_json::json!({"key":"a","title":"Tab","muted":true,"audible":false});
    let mut v = serde_json::json!({"version":1,"browser":"Edge","tabs":[tab]});
    assert!(parse(v.to_string().as_bytes()).is_some());
    v["tabs"][0]["sinks"] = serde_json::json!(["A", "B"]);
    v["tabs"][0]["sinkKeys"] = serde_json::json!(["a", "a"]);
    assert!(parse(v.to_string().as_bytes()).is_none());
    v["tabs"][0]["sinkKeys"] = serde_json::json!(["a", "b"]);
    assert!(parse(v.to_string().as_bytes()).is_some());
    v["tabs"][0]["url"] = "private".into();
    assert!(parse(v.to_string().as_bytes()).is_none());
    v["tabs"] = serde_json::json!([tab, tab]);
    assert!(parse(v.to_string().as_bytes()).is_none());
}
