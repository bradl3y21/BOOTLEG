//! Read-only mod health checks and log snippets for the launcher's Mods page.

use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{config::Config, mods};

const LOG_TAIL_BYTES: u64 = 192 * 1024;
const MAX_LOG_LINES: usize = 120;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModIssue {
    pub severity: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModHealth {
    pub issues: Vec<ModIssue>,
}

impl Default for ModHealth {
    fn default() -> Self {
        Self { issues: Vec::new() }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModLog {
    pub name: String,
    pub path: PathBuf,
    pub lines: Vec<String>,
    pub error_lines: usize,
}

fn issue(health: &mut ModHealth, severity: &str, text: impl Into<String>) {
    health.issues.push(ModIssue {
        severity: severity.into(),
        text: text.into(),
    });
}

fn short_list(names: &[String], limit: usize) -> String {
    if names.len() <= limit {
        return names.join(", ");
    }
    format!("{}, +{} more", names[..limit].join(", "), names.len() - limit)
}

pub fn health(config: &Config, state: &mods::ModList) -> ModHealth {
    let mut out = ModHealth::default();
    for warning in &state.warnings {
        issue(&mut out, "warning", warning.clone());
    }

    let conflicts: Vec<String> = state
        .mods
        .iter()
        .filter(|entry| entry.conflict)
        .map(|entry| entry.name.clone())
        .collect();
    if !conflicts.is_empty() {
        issue(
            &mut out,
            "warning",
            format!(
                "Multiple copies in the same mods folder (toggle unavailable): {}",
                short_list(&conflicts, 8)
            ),
        );
    }
    let shadowed: Vec<String> = state
        .mods
        .iter()
        .filter(|entry| entry.shadowed)
        .map(|entry| format!("{} ({})", entry.name, entry.folder.display()))
        .collect();
    if !shadowed.is_empty() {
        issue(
            &mut out,
            "warning",
            format!(
                "Shadowed by an earlier mods folder and will not load: {}",
                short_list(&shadowed, 8)
            ),
        );
    }
    let vicehooks: Vec<&mods::ModEntry> = state
        .mods
        .iter()
        .filter(|entry| entry.name.eq_ignore_ascii_case("vicehook.dll"))
        .collect();
    if vicehooks.len() > 1 || vicehooks.iter().any(|entry| entry.conflict || entry.shadowed) {
        issue(
            &mut out,
            "warning",
            "More than one ViceHook.dll is present. Only the first active copy in the load order is used.",
        );
    }
    let asis: Vec<String> = state
        .mods
        .iter()
        .filter(|entry| entry.kind.eq_ignore_ascii_case("asi") && entry.enabled && !entry.shadowed)
        .map(|entry| entry.name.clone())
        .collect();
    if !asis.is_empty() && !vicehooks.iter().any(|entry| entry.enabled && !entry.shadowed) {
        issue(
            &mut out,
            "info",
            format!(
                "{} .asi mod(s) will load through BOOTLEG's native mod loader (no active ViceHook.dll).",
                asis.len()
            ),
        );
    }

    if let Some(vise) = &state.vise {
        if !vise.enabled {
            issue(
                &mut out,
                "info",
                "VISE is off (xinput1_4.dll is disabled or parked). Its plugins and scripts will not load.",
            );
        }
        let luau_enabled = vise.plugins.iter().any(|item| {
            item.enabled
                && !item.conflict
                && item.name.eq_ignore_ascii_case("vise-luau.asi")
        });
        let enabled_scripts = vise
            .scripts
            .iter()
            .filter(|item| item.enabled && !item.conflict)
            .count();
        if enabled_scripts > 0 && !luau_enabled {
            issue(
                &mut out,
                "warning",
                format!(
                    "{enabled_scripts} Luau script(s) are enabled, but vise-luau.asi is not enabled. Scripts will not run."
                ),
            );
        }
        let plugin_conflicts: Vec<String> = vise
            .plugins
            .iter()
            .filter(|item| item.conflict)
            .map(|item| item.name.clone())
            .collect();
        if !plugin_conflicts.is_empty() {
            issue(
                &mut out,
                "warning",
                format!(
                    "Duplicate VISE plugin copies: {}",
                    short_list(&plugin_conflicts, 8)
                ),
            );
        }
        let script_conflicts: Vec<String> = vise
            .scripts
            .iter()
            .filter(|item| item.conflict)
            .map(|item| item.name.clone())
            .collect();
        if !script_conflicts.is_empty() {
            issue(
                &mut out,
                "warning",
                format!(
                    "Duplicate VISE script copies: {}",
                    short_list(&script_conflicts, 8)
                ),
            );
        }
    }

    if state.no_mods {
        issue(
            &mut out,
            "info",
            "BOOTLEG_NO_MODS=1 is set in the environment. Native mods are paused for this launcher session.",
        );
    } else if config.launch.disable_native_mods {
        issue(
            &mut out,
            "info",
            "Native mods are switched off in the launcher. VISE remains independent.",
        );
    }
    out
}

fn last_lines(path: &Path, filter: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(LOG_TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(LOG_TAIL_BYTES + 1).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| filter(line))
        .map(|line| line.trim_end().chars().take(500).collect())
        .collect();
    if lines.len() > MAX_LOG_LINES {
        lines.drain(..lines.len() - MAX_LOG_LINES);
    }
    Some(lines)
}

fn error_count(lines: &[String]) -> usize {
    lines
        .iter()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            lower.contains("error")
                || lower.contains("failed")
                || lower.contains("did not load")
                || lower.contains("panic")
                || lower.contains("warn")
        })
        .count()
}

fn mod_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("mod ")
        || lower.contains("mods:")
        || lower.contains("mod:")
        || lower.contains("mod loaded")
        || lower.contains("did not load")
        || lower.contains("vise")
        || lower.contains("vicehook")
        || lower.contains("shvi")
        || lower.contains("plugin")
        || lower.contains("script")
        || lower.contains("left to")
}

fn push_log(out: &mut Vec<ModLog>, name: &str, path: PathBuf, filter: impl Fn(&str) -> bool, skip_empty: bool) {
    let Some(lines) = last_lines(&path, filter) else {
        return;
    };
    if skip_empty && lines.is_empty() {
        return;
    }
    out.push(ModLog {
        name: name.into(),
        path,
        error_lines: error_count(&lines),
        lines,
    });
}

/// Logs are read-only tail snippets. Missing files are simply omitted.
pub fn logs(config: &Config, base: Option<&Path>) -> Vec<ModLog> {
    let mut out = Vec::new();
    let root = mods::runner(config).ok().map(Path::to_owned);
    if let Some(root) = &root {
        for (file, title) in [
            ("vise.log", "vise.log"),
            ("ViceHook.log", "ViceHook.log"),
            ("shvi.log", "shvi.log"),
            ("vicerpf_mods.log", "vicerpf_mods.log"),
        ] {
            let candidates = [
                root.join(file),
                root.join("mods").join(file),
                root.join("plugins").join(file),
            ];
            for path in candidates {
                if path.is_file() {
                    push_log(&mut out, title, path, |_| true, false);
                    break;
                }
            }
        }
    }
    if let Some(base) = base {
        let logs = base.join("logs");
        push_log(
            &mut out,
            "play.log",
            logs.join("play.log"),
            mod_line,
            true,
        );
        push_log(
            &mut out,
            "play.log.err",
            logs.join("play.log.err"),
            |_| true,
            false,
        );
    }
    out
}
