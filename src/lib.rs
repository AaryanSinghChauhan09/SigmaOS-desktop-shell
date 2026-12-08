#![forbid(unsafe_code)]
//! SigmaOS-desktop-shell — desktop shell inventory & validation.
//!
//! Parses .desktop files (shell panels, autostart), detects the
//! active shell/compositor from env + running processes, and
//! validates shell component wiring (waybar/hyprland/niri configs).

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct DesktopEntry {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub try_exec: Option<String>,
    pub categories: Vec<String>,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    pub autostart: bool,
    pub hidden: bool,
    pub path: String,
}

/// Parse a .desktop file (INI with [Desktop Entry]).
pub fn parse_desktop(text: &str, path: &str) -> Option<DesktopEntry> {
    let mut in_entry = false;
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            fields.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if fields.is_empty() {
        return None;
    }
    let id = Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    Some(DesktopEntry {
        id,
        name: fields.get("Name").cloned().unwrap_or_default(),
        exec: fields.get("Exec").cloned().unwrap_or_default(),
        try_exec: fields.get("TryExec").cloned(),
        categories: fields
            .get("Categories")
            .map(|c| {
                c.split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        only_show_in: fields
            .get("OnlyShowIn")
            .map(|c| {
                c.split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        not_show_in: fields
            .get("NotShowIn")
            .map(|c| {
                c.split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        autostart: path.contains("autostart"),
        hidden: fields.get("Hidden").map(|v| v == "true").unwrap_or(false),
        path: path.to_string(),
    })
}

/// Scan a .desktop dir → entries.
pub fn scan_desktop_dir(dir: &Path) -> Vec<DesktopEntry> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().map(|x| x == "desktop").unwrap_or(false) {
            if let Ok(t) = std::fs::read_to_string(&p) {
                if let Some(d) = parse_desktop(&t, &p.to_string_lossy()) {
                    out.push(d);
                }
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Shell component kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Compositor,   // hyprland, niri, sway, labwc
    Panel,        // waybar, polybar
    Launcher,     // rofi, walker, fuzzel, bemenu
    Notification, // dunst, mako, swaync
    Wallpaper,    // swww, hyprpaper, swaybg
    Idle,         // hypridle, swayidle
    Other,
}

/// Known shell components and the binary that provides them.
pub const COMPONENTS: &[(&str, ShellKind, &str)] = &[
    ("hyprland", ShellKind::Compositor, "Hyprland"),
    ("niri", ShellKind::Compositor, "niri"),
    ("sway", ShellKind::Compositor, "Sway"),
    ("labwc", ShellKind::Compositor, "labwc"),
    ("waybar", ShellKind::Panel, "waybar"),
    ("polybar", ShellKind::Panel, "polybar"),
    ("rofi", ShellKind::Launcher, "rofi"),
    ("walker", ShellKind::Launcher, "walker"),
    ("fuzzel", ShellKind::Launcher, "fuzzel"),
    ("bemenu", ShellKind::Launcher, "bemenu"),
    ("dunst", ShellKind::Notification, "dunst"),
    ("mako", ShellKind::Notification, "mako"),
    ("swaync", ShellKind::Notification, "swaync"),
    ("swww", ShellKind::Wallpaper, "swww"),
    ("hyprpaper", ShellKind::Wallpaper, "hyprpaper"),
    ("swaybg", ShellKind::Wallpaper, "swaybg"),
    ("hypridle", ShellKind::Idle, "hypridle"),
    ("swayidle", ShellKind::Idle, "swayidle"),
];

/// Detect which components are running (via pgrep).
pub fn running_components() -> Vec<(&'static str, ShellKind, &'static str)> {
    COMPONENTS
        .iter()
        .filter(|(_, _, bin)| {
            std::process::Command::new("pgrep")
                .args(["-x", bin])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        })
        .map(|(name, kind, bin)| (*name, *kind, *bin))
        .collect()
}

/// Detect the active compositor from env vars.
pub fn active_compositor() -> Option<(&'static str, ShellKind)> {
    let env = |k: &str| std::env::var(k).ok();
    if env("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return Some(("hyprland", ShellKind::Compositor));
    }
    if env("SWAYSOCK").is_some() {
        return Some(("sway", ShellKind::Compositor));
    }
    if env("NIRI_SOCKET").is_some() || env("NIRI_CONFIG").is_some() {
        return Some(("niri", ShellKind::Compositor));
    }
    if env("WAYLAND_DISPLAY").is_some() && env("XDG_CURRENT_DESKTOP").as_deref() == Some("niri") {
        return Some(("niri", ShellKind::Compositor));
    }
    None
}

/// Validate shell wiring: compositor running? panel? launcher?
pub fn audit() -> Vec<String> {
    let mut out = Vec::new();
    let running = running_components();
    let names: std::collections::BTreeSet<&str> = running.iter().map(|(n, _, _)| *n).collect();
    if let Some((comp, _)) = active_compositor() {
        if !names.contains(comp) {
            out.push(format!("compositor env says {comp} but process not found"));
        }
    } else if std::env::var("WAYLAND_DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE").ok().as_deref() == Some("wayland")
    {
        out.push("Wayland session but no known compositor detected".into());
    }
    if names.is_empty() {
        out.push("no shell components running".into());
    }
    out
}

/// Desktop entries visible in current desktop session.
pub fn visible_in<'a>(entries: &'a [DesktopEntry], desktop: &str) -> Vec<&'a DesktopEntry> {
    entries
        .iter()
        .filter(|e| {
            !e.hidden
                && (e.only_show_in.is_empty() || e.only_show_in.iter().any(|d| d == desktop))
                && !e.not_show_in.iter().any(|d| d == desktop)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_desktop_entry() {
        let t = "[Desktop Entry]\nType=Application\nName=Foo Bar\nExec=foo --bar\nCategories=Utility;Editor;\nOnlyShowIn=GNOME;KDE;\n";
        let d = parse_desktop(t, "/usr/share/applications/foo.desktop").unwrap();
        assert_eq!(d.name, "Foo Bar");
        assert_eq!(d.exec, "foo --bar");
        assert_eq!(d.categories, vec!["Utility", "Editor"]);
        assert_eq!(d.only_show_in, vec!["GNOME", "KDE"]);
    }

    #[test]
    fn autostart_detection() {
        let t = "[Desktop Entry]\nType=Application\nName=X\nExec=x\n";
        let d = parse_desktop(t, "/etc/xdg/autostart/x.desktop").unwrap();
        assert!(d.autostart);
    }

    #[test]
    fn hidden_excluded() {
        let t = "[Desktop Entry]\nType=Application\nName=X\nExec=x\nHidden=true\n";
        let d = parse_desktop(t, "/x.desktop").unwrap();
        assert!(d.hidden);
    }

    #[test]
    fn visible_filter() {
        let t1 = "[Desktop Entry]\nType=Application\nName=A\nExec=a\nOnlyShowIn=GNOME;\n";
        let t2 = "[Desktop Entry]\nType=Application\nName=B\nExec=b\nNotShowIn=GNOME;\n";
        let mut es = vec![
            parse_desktop(t1, "/a.desktop").unwrap(),
            parse_desktop(t2, "/b.desktop").unwrap(),
        ];
        es.push(parse_desktop("[Desktop Entry]\nName=C\nExec=c\n", "/c.desktop").unwrap());
        let vis = visible_in(&es, "GNOME");
        assert_eq!(vis.len(), 2); // A (only-show GNOME) + C (no restriction); B excluded
        assert!(vis.iter().any(|e| e.name == "A"));
        assert!(vis.iter().any(|e| e.name == "C"));
    }

    #[test]
    fn scan_real_dir() {
        let d = std::path::Path::new("/usr/share/applications");
        if d.exists() {
            let es = scan_desktop_dir(d);
            assert!(!es.is_empty());
        }
    }
}
