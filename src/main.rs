// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
#![deny(clippy::all)]
//! sigmaos-lightdm — LightDM INI config parser, validator, atomic editor, and session lister.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: sigmaos-lightdm <command> [args]\n\
commands:\n\
  parse <file>                                 list [section] key=value pairs\n\
  get <file> <section> <key>                   read a key (exits 1 if missing)\n\
  set <file> <section> <key> <value>           atomically set key in section\n\
  validate <file> [--allow-autologin]          validate LightDM INI syntax & defaults\n\
  sessions [dir]                               list desktop session names";

type Ini = BTreeMap<String, BTreeMap<String, String>>;

fn parse_ini(text: &str) -> Result<Ini, String> {
    let mut ini: Ini = BTreeMap::new();
    let mut section: Option<String> = None;
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                return Err(format!(
                    "line {}: unclosed section header '{line}'",
                    idx + 1
                ));
            };
            let name = name.trim();
            if name.is_empty() {
                return Err(format!("line {}: empty section name", idx + 1));
            }
            section = Some(name.to_string());
            ini.entry(name.to_string()).or_default();
            continue;
        }
        let Some(ref sec) = section else {
            return Err(format!(
                "line {}: key outside section header '{line}'",
                idx + 1
            ));
        };
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!(
                "line {}: expected key=value, got '{line}'",
                idx + 1
            ));
        };
        let key = k.trim();
        if key.is_empty() {
            return Err(format!("line {}: empty key", idx + 1));
        }
        ini.entry(sec.clone())
            .or_default()
            .insert(key.to_string(), v.trim().to_string());
    }
    Ok(ini)
}

fn render_ini(ini: &Ini) -> String {
    let mut out = String::new();
    for (sec, kvs) in ini {
        out.push_str(&format!("[{sec}]\n"));
        for (k, v) in kvs {
            out.push_str(&format!("{k}={v}\n"));
        }
        out.push('\n');
    }
    out
}

fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let tmp = parent.join(format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("lightdm.conf"),
        std::process::id()
    ));
    fs::write(&tmp, content).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename to {}: {e}", path.display()))?;
    Ok(())
}

fn validate_ini(ini: &Ini, allow_autologin: bool) -> Result<(), String> {
    if !allow_autologin {
        for (sec, kvs) in ini {
            if let Some(u) = kvs.get("autologin-user") {
                if !u.is_empty() {
                    return Err(format!(
                        "[{sec}] sets autologin-user={u} (pass --allow-autologin to permit)"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    match args[0].as_str() {
        "-h" | "--help" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        "parse" => {
            let Some(file) = args.get(1) else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            let text = match fs::read_to_string(file) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {file}: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match parse_ini(&text) {
                Ok(ini) => {
                    print!("{}", render_ini(&ini));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "get" => {
            if args.len() != 4 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let text = match fs::read_to_string(&args[1]) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {}: {e}", args[1]);
                    return ExitCode::FAILURE;
                }
            };
            match parse_ini(&text) {
                Ok(ini) => match ini.get(&args[2]).and_then(|s| s.get(&args[3])) {
                    Some(v) => {
                        println!("{v}");
                        ExitCode::SUCCESS
                    }
                    None => ExitCode::FAILURE,
                },
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "set" => {
            if args.len() != 5 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let path = Path::new(&args[1]);
            let text = if path.exists() {
                match fs::read_to_string(path) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("sigmaos-lightdm: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                String::new()
            };
            let mut ini = match parse_ini(&text) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {e}");
                    return ExitCode::FAILURE;
                }
            };
            ini.entry(args[2].clone())
                .or_default()
                .insert(args[3].clone(), args[4].clone());
            match atomic_write(path, &render_ini(&ini)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "validate" => {
            let Some(file) = args.get(1) else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            let allow_autologin = args.iter().any(|a| a == "--allow-autologin");
            let text = match fs::read_to_string(file) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {file}: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match parse_ini(&text).and_then(|i| validate_ini(&i, allow_autologin)) {
                Ok(()) => {
                    println!("valid: {file}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("sigmaos-lightdm: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "sessions" => {
            let dirs: Vec<&str> = match args.get(1) {
                Some(d) => vec![d.as_str()],
                None => vec!["/usr/share/xsessions", "/usr/share/wayland-sessions"],
            };
            let mut sessions = Vec::new();
            for d in dirs {
                if let Ok(rd) = fs::read_dir(d) {
                    for entry in rd.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if let Some(stem) = name.strip_suffix(".desktop") {
                            sessions.push(stem.to_string());
                        }
                    }
                }
            }
            sessions.sort();
            sessions.dedup();
            for s in sessions {
                println!("{s}");
            }
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("sigmaos-lightdm: unknown command: {other}");
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
