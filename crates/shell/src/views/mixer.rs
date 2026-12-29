//! Detailed mixer. Build the same list for scrolling, painting and accessibility.
use super::{bar::percent, quick::choice};
use crate::{browser::Key, state::*, ui::*};
use serde_json::json;
use smooth_core::{i18n::tr, rect, Rect};
use smooth_platform::audio::{Cmd, Device, Failure, Flow, Owner, Session as AudioSession, Target};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Picker {
    Expanded(String),
    System(Flow),
    App(Flow, String),
    Tab(Key, Flow),
}

enum Row {
    Heading(String),
    App(String, String, String, bool, Option<(Target, f32, bool, bool)>),
    Fixed(Flow, String),
    Note(String),
    Toggle(char, String, String, Picker),
    Choice(String, bool, Act),
    Level(String, f32, bool, Slide, Act),
    Button(String, Act),
    Tab(String, bool, Key),
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Self::Heading(_) => 32.,
            Self::Note(text) => {
                if text.chars().count() > 45 {
                    40.
                } else {
                    26.
                }
            }
            Self::Toggle(_, _, text, _) if text.chars().count() > 22 => {
                if text.chars().count() > 43 {
                    68.
                } else {
                    52.
                }
            }
            Self::Choice(text, ..) if text.chars().count() > 40 => 54.,
            Self::App(..) => 54.,
            Self::Toggle(..) | Self::Fixed(..) => 44.,
            Self::Level(..) => 44.,
            _ => 40.,
        }
    }
}

fn name(devices: &[Device], id: &str) -> String {
    devices.iter().find(|d| d.id.eq_ignore_ascii_case(id)).map_or_else(|| tr("Unavailable").into(), |d| d.name.clone())
}

fn devices(st: &State, f: Flow) -> (&[Device], &str) {
    match f {
        Flow::Output => (&st.sound.devices, &st.sound.device),
        Flow::Input => (&st.sound.mic.devices, &st.sound.mic.device),
    }
}
fn title(f: Flow) -> &'static str {
    match f {
        Flow::Output => tr("Output device"),
        Flow::Input => tr("Input device"),
    }
}
fn icon(f: Flow) -> char {
    if f == Flow::Input {
        g::MIC
    } else {
        g::SPEAKER
    }
}

fn system(st: &State, f: Flow, list: &mut Vec<Row>) {
    let (all, id) = devices(st, f);
    let system = Picker::System(f);
    list.push(Row::Toggle(icon(f), title(f).into(), name(all, id), system.clone()));
    if st.picker.as_ref() == Some(&system) {
        for d in all {
            list.push(Row::Choice(d.name.clone(), d.id == id, Act::Audio(Cmd::Device(f, d.id.clone()))));
        }
    }
    if f == Flow::Input {
        if let Some((v, m)) = st.sound.mic.level {
            list.push(Row::Level(tr("Microphone · all apps").into(), v, m, Slide::Mic(id.into()), Act::Audio(Cmd::MicMute(id.into(), !m))));
        }
    }
}

fn browser(exe: &str) -> Option<&'static str> {
    match exe.rsplit(['\\', '/']).next()?.to_ascii_lowercase().as_str() {
        "msedge.exe" => Some("Edge"),
        "chrome.exe" => Some("Chrome"),
        _ => None,
    }
}

const MEDIA_PLAYER: &str = "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic";

/// The packaged Media Player and browser-only sessions need AppsFolder IDs.
/// Keep the executable unchanged for session identity and routing.
pub(super) fn app_info<'a>(st: &State, exe: &'a str) -> (String, &'a str) {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or_default();
    if exe.is_empty() {
        (tr("System sounds").into(), "")
    } else if file.eq_ignore_ascii_case("Microsoft.Media.Player.exe") {
        ("Windows Media Player".into(), MEDIA_PLAYER)
    } else if file.eq_ignore_ascii_case("msedge.exe") {
        ("Microsoft Edge".into(), if file == exe { "MSEdge" } else { exe })
    } else if file.eq_ignore_ascii_case("chrome.exe") {
        ("Google Chrome".into(), if file == exe { "Chrome" } else { exe })
    } else {
        (st.app_name(exe), exe)
    }
}

fn expansion_key(exe: &str) -> &str {
    match browser(exe) {
        Some("Edge") => "msedge.exe",
        Some("Chrome") => "chrome.exe",
        _ => exe,
    }
}

fn routing(st: &State, exe: &str, sessions: &[(Flow, &AudioSession)], f: Flow, list: &mut Vec<Row>) {
    let (all, default) = devices(st, f);
    let selected = sessions.iter().filter_map(|(source, s)| s.preference(f).map(|pref| (*source, s, pref))).min_by_key(|(source, s, _)| (*source != f, !s.playing));
    let Some((source, s, pref)) = selected else {
        list.push(Row::Fixed(f, if exe.is_empty() { tr("Default") } else { tr("Unavailable") }.into()));
        return;
    };
    let owner = Owner { exe: exe.into(), source, endpoint: s.target.endpoint.clone(), instance: pref.owner.clone() };
    let label = if pref.device.is_empty() { format!("{} · {}", tr("Default"), name(all, default)) } else { name(all, &pref.device) };
    let picker = Picker::App(f, exe.into());
    list.push(Row::Toggle(icon(f), title(f).into(), label, picker.clone()));
    if st.picker.as_ref() == Some(&picker) {
        let route = |id: String| Act::Audio(Cmd::Route(f, owner.clone(), id));
        list.push(Row::Choice(tr("Default").into(), pref.device.is_empty(), route(String::new())));
        for d in all {
            list.push(Row::Choice(d.name.clone(), d.id.eq_ignore_ascii_case(&pref.device), route(d.id.clone())));
        }
    }
    let expected = if pref.device.is_empty() { default } else { &pref.device };
    let live = || sessions.iter().filter(|(dir, r)| *dir == f && r.playing);
    if live().next().is_some() && !live().any(|(_, r)| r.target.endpoint.eq_ignore_ascii_case(expected)) {
        if let Some((_, actual)) = live().next() {
            list.push(Row::Note(tr("In use · {}").replace("{}", &name(all, &actual.target.endpoint))));
        }
        if !expected.is_empty() && all.iter().any(|d| d.id.eq_ignore_ascii_case(expected)) {
            list.push(Row::Note(tr("Waiting for {}").replace("{}", &name(all, expected))));
        }
    }
}

fn rows(st: &State) -> Vec<Row> {
    let mut list = vec![Row::Heading(tr("System").into())];
    if matches!(st.sound.failure, Some(Failure::System)) {
        list.push(Row::Note(tr("Could not change audio").into()));
    }
    if !st.sound.device.is_empty() {
        list.push(Row::Level(tr("Volume").into(), st.sound.volume, st.sound.muted, Slide::Volume(st.sound.device.clone()), Act::Audio(Cmd::Mute(st.sound.device.clone(), !st.sound.muted))));
    }
    system(st, Flow::Output, &mut list);
    system(st, Flow::Input, &mut list);
    list.push(Row::Heading(tr("Apps").into()));
    // Keep one expandable header per executable, across both flows and all
    // endpoints. A second active output keeps a separately scoped slider.
    let mut apps: BTreeMap<&str, Vec<(Flow, &AudioSession)>> = BTreeMap::new();
    for (flow, rows) in [(Flow::Output, &st.sound.sessions), (Flow::Input, &st.sound.mic.sessions)] {
        for s in rows {
            apps.entry(&s.exe).or_default().push((flow, s));
        }
    }
    let mut hosts = BTreeMap::new();
    for exe in apps.keys() {
        if let Some(kind) = browser(exe) {
            hosts.entry(kind).or_insert(*exe);
        }
    }
    for c in st.browsers.values() {
        let (kind, stub) = if c.data.browser == "Edge" { ("Edge", "msedge.exe") } else { ("Chrome", "chrome.exe") };
        apps.entry(*hosts.entry(kind).or_insert(stub)).or_default();
    }
    if apps.is_empty() {
        list.push(Row::Note(tr("Nothing is playing").into()));
    }
    let mut apps: Vec<_> = apps.into_iter().map(|(exe, sessions)| (exe, sessions, app_info(st, exe))).collect();
    // Keep system sounds first, then sort by the displayed name instead of the executable path.
    apps.sort_by(|(a, _, (left, _)), (b, _, (right, _))| b.is_empty().cmp(&a.is_empty()).then_with(|| left.cmp(right)));
    for (exe, sessions, (app_name, icon_id)) in apps {
        let capture = sessions.iter().any(|(d, s)| *d == Flow::Input && s.playing);
        let mut outputs: Vec<_> = sessions.iter().filter_map(|(d, s)| (*d == Flow::Output).then_some(*s)).collect();
        outputs.sort_by_key(|s| (!s.playing, s.target.endpoint != st.sound.device));
        let volume = outputs.first().map(|s| (s.target.clone(), s.volume, s.muted, s.mixed));
        list.push(Row::App(exe.into(), app_name, icon_id.into(), capture, volume));
        if matches!(&st.sound.failure,Some(Failure::App(failed)) if failed==exe) {
            list.push(Row::Note(tr("Could not change audio").into()));
        }
        if !st.mixer_expanded.contains(expansion_key(exe)) {
            continue;
        }
        if !sessions.is_empty() {
            for f in [Flow::Output, Flow::Input] {
                routing(st, exe, &sessions, f, &mut list);
            }
            for s in outputs.into_iter().skip(1).filter(|s| s.playing) {
                list.push(Row::Level(name(&st.sound.devices, &s.target.endpoint), s.volume, s.muted, Slide::App(s.target.clone()), Act::Audio(Cmd::SessionMute(s.target.clone(), !s.muted))));
            }
        }
        if let Some(kind) = browser(exe).filter(|kind| hosts.get(kind) == Some(&exe)) {
            tab_rows(st, kind, &mut list);
        }
    }
    list.push(Row::Button(tr("Windows settings").into(), Act::Url("ms-settings:apps-volume".into())));
    list
}

fn tab_rows(st: &State, kind: &str, list: &mut Vec<Row>) {
    for (id, c) in st.browsers.iter().filter(|(_, c)| c.data.browser == kind) {
        list.push(Row::Heading(format!("{} · {} #{id}", c.data.browser, tr("Browser tabs"))));
        if c.data.tabs.is_empty() {
            list.push(Row::Note(tr("Nothing is playing").into()));
        }
        for (i, t) in c.data.tabs.iter().enumerate() {
            let key = Key(*id, t.key.clone());
            let label = if t.title.is_empty() { format!("{} {}", tr("Tab"), i + 1) } else { t.title.clone() };
            let cmd = |op: &str| Act::Browser(key.clone(), json!({"op":op}));
            list.push(Row::Tab(label.clone(), t.muted, key.clone()));
            if t.error {
                list.push(Row::Note(tr("Could not change audio").into()));
            }
            if let Some(v) = t.gain {
                list.push(Row::Level(label, v, t.muted, Slide::TabGain(key.clone()), Act::Browser(key.clone(), json!({"op":"mute","value":!t.muted}))));
                list.push(Row::Button(tr("Stop routing").into(), cmd("stop")));
            } else if t.audible {
                list.push(Row::Note(tr("Use the extension to choose a speaker").into()));
            }
            for (f, options, n, op) in [(Flow::Output, &t.sinks, t.sink, "sink"), (Flow::Input, &t.inputs, t.input, "input")] {
                if f == Flow::Output && t.sink_keys.len() != options.len() {
                    list.push(Row::Note(tr("Use the extension to choose a speaker").into()));
                    continue;
                }
                if options.is_empty() {
                    continue;
                }
                let picker = Picker::Tab(key.clone(), f);
                let current = options.get(n.wrapping_sub(1)).cloned().unwrap_or_else(|| tr("Default device").into());
                list.push(Row::Toggle(icon(f), title(f).into(), current, picker.clone()));
                if st.picker.as_ref() == Some(&picker) {
                    for (i, name) in std::iter::once(tr("Default device")).chain(options.iter().map(String::as_str)).enumerate() {
                        let value = if f == Flow::Output { json!(t.sink_keys.get(i.wrapping_sub(1)).map_or("", String::as_str)) } else { json!(i) };
                        list.push(Row::Choice(name.into(), n == i, Act::Browser(key.clone(), json!({"op":op,"value":value}))));
                    }
                }
            }
            if let Some(sending) = t.sending {
                list.push(Row::Button(if sending { tr("Mute microphone") } else { tr("Unmute microphone") }.into(), Act::Browser(key, json!({"op":"send","value":!sending}))));
            } else {
                list.push(Row::Button(tr("Open tab for microphone settings").into(), cmd("focus")));
            }
        }
    }
}
pub fn height(st: &State) -> f32 {
    rows(st).iter().map(Row::height).sum()
}

fn level(ui: &mut Ui, r: &mut Rect, label: &str, v: f32, muted: bool, slide: Slide, action: Act) {
    let c = ui.c;
    let area = r.cut_right(if matches!(slide, Slide::App(_)) { 88. } else { 112. }).inset(8., 0.);
    let b = rect(area.x, area.cy() - 2.5, area.w, 5.);
    let value = v;
    let tint = if muted { c.dim } else { c.accent };
    ui.p.fill(b, 2.5, c.track);
    let x = b.x + b.w * value;
    ui.p.fill(rect(b.x, b.y, (x - b.x).max(1.), b.h), 2.5, tint);
    ui.p.circle(x, b.cy(), 6., tint);
    let slider = ui.spot(area.center(area.w, 24.), label, 0., Act::Slide(slide));
    slider.glow = None;
    slider.role = Role::Slider;
    slider.value = value;
    ui.right(&percent(v), r.cut_right(32.), 11.5, 500, c.dim);
    let mic = matches!(action, Act::Audio(Cmd::MicMute(..)));
    let name = if muted { tr("Unmute") } else { tr("Mute") };
    let gl = if muted {
        g::MUTE
    } else if mic {
        g::MIC
    } else {
        g::SPEAKER
    };
    let s = ui.icon_button(r.cut_right(30.).center(30., 30.), gl, &format!("{name} · {label}"), action);
    s.tip = Some(s.label.clone());
    s.role = Role::Toggle(muted);
}

fn reveal_area(rows: &[Row], picker: &Picker, width: f32) -> Option<Rect> {
    let mut y = 0.;
    for (i, row) in rows.iter().enumerate() {
        let count = match (row, picker) {
            (Row::App(exe, ..), Picker::Expanded(key)) if expansion_key(exe) == key => rows[i + 1..].iter().take_while(|r| !matches!(r, Row::App(..) | Row::Button(..))).take(4).count(),
            (Row::Toggle(_, _, _, key), _) if key == picker => rows[i + 1..].iter().take_while(|r| matches!(r, Row::Choice(..))).count(),
            _ => {
                y += row.height();
                continue;
            }
        };
        return Some(rect(0., y, width, rows[i..=i + count].iter().map(Row::height).sum()));
    }
    None
}

pub fn draw(ui: &mut Ui, mut area: Rect) {
    let c = ui.c;
    let rows = rows(ui.st);
    ui.out.reveal_area = ui.st.picker.as_ref().and_then(|p| reveal_area(&rows, p, area.w));
    for row in rows {
        let mut r = area.cut_top(row.height()).inset(0., 2.);
        // Every strip publishes hit targets for the entire list.
        match row {
            Row::App(exe, label, icon_id, capture, volume) => {
                let open = ui.st.mixer_expanded.contains(expansion_key(&exe));
                let header = r;
                ui.p.fill(r, 12., if open { c.accent.alpha(0.13) } else { c.card });
                let arrow = r.cut_right(24.);
                ui.p.icon(if open { g::UP } else { g::DOWN }, arrow, 11., c.dim);
                let mut accessible = label.clone();
                if capture {
                    accessible.push_str(&format!(" · {}", tr("Using microphone")));
                }
                if volume.as_ref().is_some_and(|v| v.3) {
                    accessible.push_str(&format!(" · {}", tr("Mixed levels")));
                }
                // One focus stop. Later controls take pointer priority over the row.
                let s = ui.spot(header, &accessible, 10., Act::ExpandMixerApp(expansion_key(&exe).into()));
                s.role = Role::Toggle(open);
                s.tip = Some(accessible);
                if let Some((target, v, m, _)) = volume {
                    level(ui, &mut r, &label, v, m, Slide::App(target.clone()), Act::Audio(Cmd::SessionMute(target, !m)));
                }
                let i = r.cut_left(36.).center(21., 21.);
                if exe.is_empty() {
                    ui.p.icon(g::HEADPHONES, i, 16., c.text);
                } else {
                    ui.picture(&IconRef::App(icon_id), i);
                }
                if capture {
                    let mut text = r.center(r.w, 36.);
                    ui.text(&label, text.cut_top(19.), 12.5, 600, c.text);
                    ui.p.icon(g::MIC, text.cut_left(15.), 10., c.accent);
                    ui.text(tr("Using microphone"), text, 10.5, 400, c.dim);
                } else {
                    ui.text(&label, r, 12.5, 600, c.text);
                }
            }
            Row::Fixed(f, value) => {
                ui.p.fill(r, 10., c.card);
                let spot = ui.spot(r, &format!("{} · {value} · {}", title(f), tr("Windows settings")), 10., Act::Url("ms-settings:apps-volume".into()));
                spot.tip = Some(tr("Windows settings").into());
                ui.p.icon(icon(f), r.cut_left(34.), 14., c.dim);
                ui.right(&value, r.cut_right(134.).inset(12., 0.), 12., 400, c.faint);
                ui.text(title(f), r, 12., 500, c.dim);
            }
            Row::Heading(t) if t == tr("System") => super::quick::part(ui, r, &t, "ms-settings:sound"),
            Row::Heading(t) => ui.text(&t, r.inset(5., 0.), 12.5, 600, c.dim),
            Row::Note(t) => {
                ui.para(&t, r.inset(6., 3.), 11.8, if t == tr("Could not change audio") { c.warn } else { c.dim });
            }
            Row::Toggle(gl, title, subtitle, key) => {
                let open = ui.st.picker.as_ref() == Some(&key);
                ui.p.fill(r, 12., if open { c.accent.alpha(0.18) } else { c.card });
                let s = ui.spot(r, &format!("{title} · {subtitle}"), 12., Act::ExpandAudio(key));
                s.role = Role::Toggle(open);
                s.tip = Some(s.label.clone());
                ui.p.icon(gl, r.cut_left(32.), 14., c.dim);
                r.cut_right(6.);
                if r.h > 40. || ui.p.measure(&subtitle, 11.8, 400) > 146. || ui.p.measure(&title, 12., 500) > r.w - 182. {
                    ui.p.icon(if open { g::UP } else { g::DOWN }, r.cut_right(22.), 11., c.dim);
                    r.cut_top(3.);
                    ui.text(&title, r.cut_top(17.), 11., 500, c.dim);
                    ui.para(&subtitle, r, 12., c.text);
                    continue;
                }
                let mut box_rect = r.cut_right(180.).inset(0., 4.);
                ui.p.fill(box_rect, 8., c.track);
                ui.p.icon(if open { g::UP } else { g::DOWN }, box_rect.cut_right(24.), 10., c.dim);
                box_rect.cut_left(9.);
                ui.text(&subtitle, box_rect, 11.8, 400, c.text);
                ui.text(&title, r, 12., 500, c.text);
            }
            Row::Choice(label, on, act) if ui.p.measure(&label, 13., 600) > 290. => {
                r = r.inset(6., 0.);
                ui.p.fill(r, 10., if on { c.accent.alpha(0.22) } else { c.card });
                let spot = ui.spot(r, &label, 10., act);
                spot.role = Role::Radio(on);
                spot.tip = Some(label.clone());
                if on {
                    ui.p.icon(g::CHECK, r.cut_right(28.), 13., c.accent);
                }
                ui.para(&label, r.inset(10., 3.), 11.8, c.text);
            }
            Row::Choice(label, on, act) => choice(ui, r.inset(6., 0.), &label, on, act),
            Row::Button(label, act) => {
                ui.button(r, None, &label, Kind::Normal, act);
            }
            Row::Level(label, v, m, slide, action) => {
                ui.p.fill(r, 10., c.card);
                r = r.inset(12., 0.);
                level(ui, &mut r, &label, v, m, slide, action);
                if ui.p.measure(&label, 12., 500) > r.w {
                    ui.para(&label, r.inset(0., 4.), 11.5, c.text);
                } else {
                    ui.text(&label, r, 12., 500, c.text);
                }
            }
            Row::Tab(label, m, key) => {
                ui.p.icon(g::GLOBE, r.cut_left(34.), 15., c.dim);
                let mute = if m { tr("Unmute") } else { tr("Mute") };
                ui.icon_button(r.cut_right(36.), if m { g::MUTE } else { g::SPEAKER }, &format!("{mute} · {label}"), Act::Browser(key.clone(), json!({"op":"mute","value":!m}))).role = Role::Toggle(m);
                ui.text(&label, r, 13., 600, c.text);
                ui.spot(r, &label, 8., Act::Browser(key, json!({"op":"focus"}))).tip = Some(label.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::{audio::Device, util::SystemLook};

    fn state() -> State {
        State::new(Default::default(), SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None })
    }

    #[test]
    fn app_headers_use_shell_icons_without_changing_the_routing_key() {
        let mut st = state();
        let player = r"C:\Program Files\WindowsApps\Microsoft.Media.Player.exe";
        for exe in [player, "msedge.exe", ""] {
            st.sound.sessions.push(AudioSession { exe: exe.into(), ..Default::default() });
        }
        let headers: Vec<_> = rows(&st)
            .into_iter()
            .filter_map(|row| match row {
                Row::App(exe, _, icon, ..) => Some((exe, icon)),
                _ => None,
            })
            .collect();
        assert_eq!(headers, vec![("".into(), "".into()), ("msedge.exe".into(), "MSEdge".into()), (player.into(), MEDIA_PLAYER.into())]);
        let edge = r"C:\Apps\msedge.exe";
        assert_eq!(app_info(&st, edge).1, edge);
    }

    #[test]
    fn either_session_can_route_both_directions_without_changing_system_defaults() {
        for source in [Flow::Input, Flow::Output] {
            let mut st = state();
            let app = "player.exe";
            st.mixer_expanded.insert(app.into());
            let session = AudioSession { exe: app.into(), playing: source == Flow::Input, input: Some(Default::default()), output: Some(Default::default()), ..Default::default() };
            if source == Flow::Input {
                st.sound.mic.sessions.push(session);
            } else {
                st.sound.sessions.push(session);
            }
            st.sound.mic.devices.push(Device { id: "mic".into(), ..Default::default() });
            st.sound.devices.push(Device { id: "speaker".into(), ..Default::default() });
            for dir in [Flow::Output, Flow::Input] {
                st.picker = Some(Picker::App(dir, app.into()));
                let list = rows(&st);
                assert_eq!(list.iter().filter(|r| matches!(r, Row::Toggle(_, _, _, Picker::App(..)))).count(), 2);
                assert_eq!(list.iter().filter(|r| matches!(r,Row::Choice(_,_,Act::Audio(Cmd::Route(d,o,_))) if *d==dir && o.source==source)).count(), 2);
                assert!(!list.iter().any(|r| matches!(r, Row::Choice(_, _, Act::Audio(Cmd::Device(..))))));
            }
        }
    }
    #[test]
    fn preference_live_device_failure_and_dropdown_are_scoped_to_the_app() {
        let mut st = state();
        st.sound.device = "usb".into();
        st.sound.devices = vec![
            Device { id: "usb".into(), name: "USB headphones with an unusually long display name".into(), ..Default::default() },
            Device { id: "other".into(), name: "Desk speakers".into(), ..Default::default() },
        ];
        let exe = "sample.exe";
        let mut session = AudioSession { exe: exe.into(), playing: true, output: Some(Default::default()), input: Some(Default::default()), ..Default::default() };
        session.target.endpoint = "other".into();
        st.sound.sessions.push(session);
        st.sound.failure = Some(Failure::App(exe.into()));
        st.mixer_expanded.insert(exe.into());
        let picker = Picker::App(Flow::Output, exe.into());
        st.picker = Some(picker.clone());
        let list = rows(&st);
        let header = list.iter().position(|r| matches!(r, Row::App(..))).unwrap();
        assert!(matches!(&list[header+1],Row::Note(msg) if msg==tr("Could not change audio")));
        assert!(matches!(&list[header+2],Row::Toggle(_,_,label,_) if label.contains("USB headphones")));
        assert!(list.iter().any(|r| matches!(r,Row::Note(msg) if msg.contains("Desk speakers"))));
        let area = reveal_area(&list, &picker, 352.).unwrap();
        let expected: f32 = list[header + 2..header + 6].iter().map(Row::height).sum();
        assert_eq!(area.h, expected);
        assert!(area.y > 0.);
        st.sound.sessions[0].target.endpoint = "usb".into();
        assert!(!rows(&st).iter().any(|r| matches!(r,Row::Note(msg) if msg.contains("Desk speakers"))));
    }

    #[test]
    fn tab_output_choice_carries_an_opaque_key_instead_of_position() {
        let mut st = state();
        st.browsers.insert(1, crate::browser::demo());
        st.mixer_expanded.insert("msedge.exe".into());
        st.picker = Some(Picker::Tab(Key(1, "sample".into()), Flow::Output));
        let list = rows(&st);
        assert!(list.iter().any(|r| matches!(r,Row::Choice(_,true,Act::Browser(_,cmd)) if cmd["value"]=="sample-speaker")));
        assert!(list.iter().any(|r| matches!(r,Row::Choice(_,false,Act::Browser(_,cmd)) if cmd["value"]=="")));
    }

    #[test]
    fn grouped_browser_and_system_rows_have_no_duplicate_tabs() {
        let mut st = state();
        let exe = r"C:\Edge\msedge.exe";
        let app = AudioSession { exe: exe.into(), ..Default::default() };
        st.sound.sessions = vec![app.clone(), Default::default(), Default::default()];
        st.sound.mic.sessions.push(app);
        st.browsers.insert(1, crate::browser::demo());
        let list = rows(&st);
        assert_eq!(list.iter().filter(|r| matches!(r, Row::App(..))).count(), 2);
        assert!(!list.iter().any(|r| matches!(r, Row::Tab(..))));
        st.mixer_expanded.insert(expansion_key(exe).into());
        let list = rows(&st);
        assert_eq!(list.iter().filter(|r| matches!(r, Row::Tab(..))).count(), 2);
        assert!(list.iter().any(|r| matches!(r, Row::Level(_, _, _, Slide::TabGain(_), _))));
    }
}
