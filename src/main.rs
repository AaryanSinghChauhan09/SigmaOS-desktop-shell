#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-shell — desktop shell CLI.
//!
//! Usage:
//!   sigmaos-shell components      # running shell components
//!   sigmaos-shell compositor      # detected compositor
//!   sigmaos-shell audit           # wiring findings
//!   sigmaos-shell entries [dir]   # .desktop inventory
//!   sigmaos-shell visible <DE> [dir]

use desktop_shell as lib;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str).unwrap_or("components") {
        "components" | "running" => {
            let running = lib::running_components();
            if running.is_empty() {
                println!("no shell components detected");
            }
            for (name, kind, bin) in &running {
                println!(
                    "{:<12} {:<14} ({})",
                    name,
                    format!("{kind:?}").to_lowercase(),
                    bin
                );
            }
            println!("# {} component(s)", running.len());
            ExitCode::SUCCESS
        }
        "compositor" => match lib::active_compositor() {
            Some((name, kind)) => {
                println!("{name} ({kind:?})");
                ExitCode::SUCCESS
            }
            None => {
                let session =
                    std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into());
                println!("no compositor detected (session={session})");
                ExitCode::FAILURE
            }
        },
        "audit" => {
            let findings = lib::audit();
            if findings.is_empty() {
                println!("shell wiring OK");
                ExitCode::SUCCESS
            } else {
                for f in &findings {
                    println!("FINDING {f}");
                }
                ExitCode::FAILURE
            }
        }
        "entries" => {
            let dir = args
                .get(2)
                .map(Path::new)
                .unwrap_or(Path::new("/usr/share/applications"));
            let es = lib::scan_desktop_dir(dir);
            for e in &es {
                let flags = format!(
                    "{}{}",
                    if e.autostart { "A" } else { "-" },
                    if e.hidden { "H" } else { "-" }
                );
                println!("{:<22} {:<10} {}", e.id, flags, e.name);
            }
            println!(
                "# {} entr{}(s)",
                es.len(),
                if es.len() == 1 { "y" } else { "ies" }
            );
            ExitCode::SUCCESS
        }
        "visible" => {
            if args.len() < 3 {
                eprintln!("usage: sigmaos-shell visible <DesktopName> [dir]");
                return ExitCode::from(2);
            }
            let dir = args
                .get(3)
                .map(Path::new)
                .unwrap_or(Path::new("/usr/share/applications"));
            let es = lib::scan_desktop_dir(dir);
            let vis = lib::visible_in(&es, &args[2]);
            for e in &vis {
                println!("{}", e.id);
            }
            println!("# {} visible", vis.len());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-shell <components|compositor|audit|entries|visible>");
            ExitCode::from(2)
        }
    }
}
