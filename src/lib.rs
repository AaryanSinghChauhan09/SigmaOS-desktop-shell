// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-desktop-shell: desktop shell component model.
//!
//! Real implementation: shells, events, validation, deterministic storage.
//! Replaces the placeholder stub.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub subject: String,
    pub detail: String,
    pub timestamp: u64,
}

#[derive(Debug)]
pub enum DesktopShellError {
    EmptyShellName,
    DuplicateShell(String),
    EmptyEventSubject,
    Io(std::io::Error),
    CorruptLine(usize),
}

impl fmt::Display for DesktopShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyShellName => write!(f, "shell name must not be empty"),
            Self::DuplicateShell(id) => write!(f, "duplicate shell {:?}", id),
            Self::EmptyEventSubject => write!(f, "event subject must not be empty"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::CorruptLine(n) => write!(f, "corrupt store line {n}"),
        }
    }
}

impl std::error::Error for DesktopShellError {}

pub struct DesktopShell {
    pub name: String,
    shells: BTreeMap<String, Shell>,
    events: BTreeMap<String, Event>,
}

impl DesktopShell {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            shells: BTreeMap::new(),
            events: BTreeMap::new(),
        }
    }

    pub fn add_shell(&mut self, item: Shell) -> Result<(), DesktopShellError> {
        if item.name.trim().is_empty() {
            return Err(DesktopShellError::EmptyShellName);
        }
        let id = item.id.clone();
        if self.shells.contains_key(&id) {
            return Err(DesktopShellError::DuplicateShell(id.clone()));
        }
        self.shells.insert(id, item);
        Ok(())
    }

    pub fn shell_count(&self) -> usize {
        self.shells.len()
    }

    pub fn get_shell(&self, id: &str) -> Option<&Shell> {
        self.shells.get(id)
    }

    pub fn add_event(&mut self, event: Event) -> Result<(), DesktopShellError> {
        if event.subject.trim().is_empty() {
            return Err(DesktopShellError::EmptyEventSubject);
        }
        self.events.insert(event.id.clone(), event);
        Ok(())
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn get_event(&self, id: &str) -> Option<&Event> {
        self.events.get(id)
    }
    /// Iterate all items in deterministic (id-sorted) order.
    pub fn shells(&self) -> impl Iterator<Item = &Shell> {
        self.shells.values()
    }

    /// Iterate all events in deterministic (id-sorted) order.
    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.events.values()
    }

    /// Persist items and events to `path` in a tab-separated text format.
    /// Field tabs/newlines are flattened to spaces on write.
    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        let flat = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let mut out = String::new();
        for it in self.shells.values() {
            out.push_str(&format!(
                "M\t{}\t{}\t{}\t{}\n",
                flat(&it.id),
                flat(&it.name),
                flat(&it.kind),
                flat(&it.detail)
            ));
        }
        for e in self.events.values() {
            out.push_str(&format!(
                "E\t{}\t{}\t{}\t{}\n",
                flat(&e.id),
                flat(&e.subject),
                flat(&e.detail),
                e.timestamp
            ));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, out)
    }

    /// Load items and events previously written by `save_to`.
    /// Missing files yield an empty store; malformed lines are rejected.
    pub fn load_from(path: &std::path::Path) -> Result<Self, DesktopShellError> {
        let mut store = Self::new("default");
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(store),
            Err(e) => return Err(DesktopShellError::Io(e)),
        };
        for (lineno, line) in text.lines().enumerate() {
            let bad = || DesktopShellError::CorruptLine(lineno + 1);
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["M", id, name, kind, detail] => {
                    store
                        .add_shell(Shell {
                            id: (*id).into(),
                            name: (*name).into(),
                            kind: (*kind).into(),
                            detail: (*detail).into(),
                        })
                        .map_err(|_| bad())?;
                }
                ["E", id, subject, detail, ts] => {
                    let timestamp = ts.parse::<u64>().map_err(|_| bad())?;
                    store
                        .add_event(Event {
                            id: (*id).into(),
                            subject: (*subject).into(),
                            detail: (*detail).into(),
                            timestamp,
                        })
                        .map_err(|_| bad())?;
                }
                _ => return Err(bad()),
            }
        }
        Ok(store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_shell(id: &str, name: &str) -> Shell {
        Shell {
            id: id.into(),
            name: name.into(),
            kind: "default".into(),
            detail: String::new(),
        }
    }

    #[test]
    fn test_create() {
        let m = DesktopShell::new("DesktopShell");
        assert_eq!(m.name, "DesktopShell");
        assert_eq!(m.shell_count(), 0);
        assert_eq!(m.event_count(), 0);
    }

    #[test]
    fn test_add_shell() {
        let mut m = DesktopShell::new("DesktopShell");
        m.add_shell(sample_shell("a1", "Alpha")).unwrap();
        assert_eq!(m.shell_count(), 1);
        assert!(m.get_shell("a1").is_some());
    }

    #[test]
    fn test_empty_name_rejected() {
        let mut m = DesktopShell::new("DesktopShell");
        assert!(m.add_shell(sample_shell("x", "   ")).is_err());
    }

    #[test]
    fn test_duplicate_rejected() {
        let mut m = DesktopShell::new("DesktopShell");
        m.add_shell(sample_shell("x", "One")).unwrap();
        assert!(m.add_shell(sample_shell("x", "Two")).is_err());
    }

    #[test]
    fn test_event_validation() {
        let mut m = DesktopShell::new("DesktopShell");
        let bad = Event {
            id: "e1".into(),
            subject: "".into(),
            detail: String::new(),
            timestamp: 0,
        };
        assert!(m.add_event(bad).is_err());
        let good = Event {
            id: "e1".into(),
            subject: "boot".into(),
            detail: String::new(),
            timestamp: 1,
        };
        m.add_event(good).unwrap();
        assert_eq!(m.event_count(), 1);
    }
}
