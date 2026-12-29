//! Mixer identities never depend on a position in the list or on a PID alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Flow {
    #[default]
    Output,
    Input,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instance {
    pub id: String,
    pub pid: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub endpoint: String,
    pub instances: Vec<Instance>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub exe: String,
    pub target: Target,
    pub volume: f32,
    pub muted: bool,
    pub playing: bool,
    pub mixed: bool,
    /// Windows stores both directions for a process, even if it only plays audio.
    pub output: Option<Preference>,
    pub input: Option<Preference>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Preference {
    pub owner: Instance,
    /// Empty follows the Windows default for this direction.
    pub device: String,
}

/// Bind a command to the session that supplied its owner, independently of
/// the direction being edited. An output session can select a microphone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub exe: String,
    pub source: Flow,
    pub endpoint: String,
    pub instance: Instance,
}

impl Session {
    pub fn preference(&self, direction: Flow) -> Option<&Preference> {
        match direction {
            Flow::Output => self.output.as_ref(),
            Flow::Input => self.input.as_ref(),
        }
    }

    pub fn resolve(&mut self, mut read: impl FnMut(u32, Flow) -> Option<String>) {
        if self.exe.is_empty() {
            return;
        }
        for instance in &self.target.instances {
            if instance.pid == 0 {
                continue;
            }
            for (direction, slot) in [(Flow::Output, &mut self.output), (Flow::Input, &mut self.input)] {
                if slot.is_none() {
                    *slot = read(instance.pid, direction).map(|device| Preference { owner: instance.clone(), device });
                }
            }
            if self.input.is_some() && self.output.is_some() {
                break;
            }
        }
    }
}

/// One group per app and endpoint. Call separately for render and capture.
pub fn group(rows: Vec<Session>) -> Vec<Session> {
    let mut out: Vec<Session> = vec![];
    for mut row in rows {
        match out.iter_mut().find(|s| s.exe == row.exe && s.target.endpoint == row.target.endpoint) {
            Some(s) => {
                s.mixed |= s.muted != row.muted || (s.volume - row.volume).abs() > 0.001;
                s.muted &= row.muted;
                s.volume = s.volume.max(row.volume);
                s.playing |= row.playing;
                s.target.instances.append(&mut row.target.instances);
            }
            None => out.push(row),
        }
    }
    for row in &mut out {
        row.target.instances.sort();
    }
    out.sort_by_key(|s| (s.exe.is_empty(), !s.playing, s.exe.to_lowercase(), s.target.endpoint.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(endpoint: &str, id: &str, pid: u32, volume: f32) -> Session {
        Session { exe: "player".into(), target: Target { endpoint: endpoint.into(), instances: vec![Instance { id: id.into(), pid }] }, volume, ..Default::default() }
    }

    #[test]
    fn routing_never_guesses_a_process_or_merges_devices() {
        let a = row("a", "A", 1, 0.3);
        let b = row("a", "B", 2, 0.7);
        let c = row("b", "C", 2, 0.4);
        let grouped = group(vec![a.clone(), b.clone(), c.clone()]);
        assert_eq!(grouped, group(vec![c, b, a]));
        assert_eq!(grouped.len(), 2);
        assert!(grouped[0].mixed);
        let mut app = grouped[0].clone();
        app.resolve(|pid, f| (pid == 2).then(|| if f == Flow::Input { "mic".into() } else { String::new() }));
        assert_eq!(app.input.as_ref().unwrap().owner.pid, 2);
        assert_eq!(app.input.unwrap().device, "mic");
        assert_eq!(app.output.unwrap().device, "");
        assert_ne!(grouped[1].target, row("b", "D", 2, 0.4).target);
    }
}
