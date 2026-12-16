//! Named mod sets: save the enabled/disabled state of native mods, VISE plugins
//! and Luau scripts, then restore it with one click. Stored beside the launcher.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{config::Config, mods, settings};

const SETS_FILE: &str = "mod-sets.json";
const MAX_SETS: usize = 50;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileState {
    pub folder: PathBuf,
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ItemState {
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    sets: Vec<ModSet>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModSet {
    pub name: String,
    pub created: u64,
    pub disable_native_mods: bool,
    pub vise_enabled: Option<bool>,
    pub native: Vec<FileState>,
    pub plugins: Vec<ItemState>,
    pub scripts: Vec<ItemState>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModSetSummary {
    pub name: String,
    pub created: u64,
    pub disable_native_mods: bool,
    pub vise_enabled: Option<bool>,
    pub native: usize,
    pub plugins: usize,
    pub scripts: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedModSet {
    pub name: String,
    pub disable_native_mods: bool,
    pub applied: usize,
    pub already: usize,
    pub missing: Vec<String>,
    pub warnings: Vec<String>,
}

fn store_path(base: &Path) -> PathBuf {
    base.join(SETS_FILE)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn load_store(base: &Path) -> Result<Store> {
    match fs::read(store_path(base)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).context("Reading mod sets")?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(error) => Err(error).context("Opening mod sets"),
    }
}

fn save_store(base: &Path, store: &Store) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(store)?;
    bytes.push(b'\n');
    settings::atomic_write(&store_path(base), &bytes)
}

fn summary(set: &ModSet) -> ModSetSummary {
    ModSetSummary {
        name: set.name.clone(),
        created: set.created,
        disable_native_mods: set.disable_native_mods,
        vise_enabled: set.vise_enabled,
        native: set.native.len(),
        plugins: set.plugins.len(),
        scripts: set.scripts.len(),
    }
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(!name.is_empty(), "Enter a mod set name");
    ensure!(name.chars().count() <= 64, "Mod set names are limited to 64 characters");
    ensure!(
        !name.chars().any(char::is_control),
        "Mod set names cannot contain control characters"
    );
    Ok(name.to_owned())
}

pub fn list(base: &Path) -> Vec<ModSetSummary> {
    load_store(base)
        .map(|store| store.sets.iter().map(summary).collect())
        .unwrap_or_default()
}

pub fn save(base: &Path, config: &Config, name: &str) -> Result<ModSetSummary> {
    let name = clean_name(name)?;
    let mut store = load_store(base)?;
    let state = mods::list(config);
    let set = ModSet {
        name: name.clone(),
        created: now(),
        disable_native_mods: config.launch.disable_native_mods,
        vise_enabled: state.vise.as_ref().map(|vise| vise.enabled),
        native: state
            .mods
            .iter()
            .map(|entry| FileState {
                folder: entry.folder.clone(),
                name: entry.name.clone(),
                enabled: entry.enabled,
            })
            .collect(),
        plugins: state
            .vise
            .as_ref()
            .map(|vise| {
                vise.plugins
                    .iter()
                    .map(|item| ItemState {
                        name: item.name.clone(),
                        enabled: item.enabled,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        scripts: state
            .vise
            .as_ref()
            .map(|vise| {
                vise.scripts
                    .iter()
                    .map(|item| ItemState {
                        name: item.name.clone(),
                        enabled: item.enabled,
                    })
                    .collect()
            })
            .unwrap_or_default(),
    };
    if let Some(existing) = store
        .sets
        .iter_mut()
        .find(|existing| existing.name.eq_ignore_ascii_case(&name))
    {
        *existing = set;
    } else {
        ensure!(store.sets.len() < MAX_SETS, "Mod set limit reached ({MAX_SETS})");
        store.sets.push(set);
    }
    let saved = store
        .sets
        .iter()
        .find(|existing| existing.name.eq_ignore_ascii_case(&name))
        .map(summary)
        .context("Saved mod set disappeared")?;
    save_store(base, &store)?;
    Ok(saved)
}

pub fn remove(base: &Path, name: &str) -> Result<Vec<ModSetSummary>> {
    let mut store = load_store(base)?;
    let before = store.sets.len();
    store
        .sets
        .retain(|set| !set.name.eq_ignore_ascii_case(name.trim()));
    ensure!(store.sets.len() != before, "Mod set not found");
    save_store(base, &store)?;
    Ok(store.sets.iter().map(summary).collect())
}

pub fn apply(base: &Path, config: &Config, name: &str) -> Result<AppliedModSet> {
    let store = load_store(base)?;
    let set = store
        .sets
        .iter()
        .find(|set| set.name.eq_ignore_ascii_case(name.trim()))
        .context("Mod set not found")?;
    let mut result = AppliedModSet {
        name: set.name.clone(),
        disable_native_mods: set.disable_native_mods,
        applied: 0,
        already: 0,
        missing: Vec::new(),
        warnings: Vec::new(),
    };

    if let Some(wanted) = set.vise_enabled {
        let current = mods::list(config);
        match current.vise {
            Some(vise) if vise.enabled != wanted => {
                if vise.can_toggle {
                    if let Err(error) = mods::set_vise_enabled(config, wanted) {
                        result.warnings.push(format!("VISE: {error:#}"));
                    } else {
                        result.applied += 1;
                    }
                } else {
                    result
                        .warnings
                        .push("VISE state cannot be changed until its proxy conflict is resolved.".into());
                }
            }
            Some(_) => result.already += 1,
            None => {
                if wanted {
                    result.missing.push("VISE".into());
                }
            }
        }
    }

    let current = mods::list(config);
    for saved in &set.native {
        let Some(live) = current.mods.iter().find(|entry| {
            entry.folder == saved.folder && entry.name.eq_ignore_ascii_case(&saved.name)
        }) else {
            result.missing.push(saved.name.clone());
            continue;
        };
        if live.conflict {
            result.warnings.push(format!(
                "{} in {} has multiple copies in the same folder.",
                saved.name,
                saved.folder.display()
            ));
            continue;
        }
        if live.enabled == saved.enabled {
            result.already += 1;
        } else if let Err(error) = mods::set_enabled(config, &live.path, saved.enabled) {
            result.warnings.push(format!("{}: {error:#}", saved.name));
        } else {
            result.applied += 1;
        }
    }

    let current = mods::list(config);
    let Some(vise) = current.vise else {
        for item in set.plugins.iter().chain(&set.scripts) {
            result.missing.push(item.name.clone());
        }
        if !set.plugins.is_empty() || !set.scripts.is_empty() {
            result.warnings.push("VISE is not installed.".into());
        }
        return Ok(result);
    };
    for (kind, saved_items, live_items) in [
        ("plugin", &set.plugins, &vise.plugins),
        ("script", &set.scripts, &vise.scripts),
    ] {
        for saved in saved_items {
            let Some(live) = live_items
                .iter()
                .find(|item| item.name.eq_ignore_ascii_case(&saved.name))
            else {
                result.missing.push(saved.name.clone());
                continue;
            };
            if live.conflict {
                result.warnings.push(format!(
                    "{} has multiple copies in the VISE {kind} folder.",
                    saved.name
                ));
                continue;
            }
            if live.enabled == saved.enabled {
                result.already += 1;
            } else if let Err(error) =
                mods::set_vise_item_enabled(config, kind, &live.name, saved.enabled)
            {
                result.warnings.push(format!("{}: {error:#}", saved.name));
            } else {
                result.applied += 1;
            }
        }
    }
    Ok(result)
}

 #[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf, Config) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("launcher");
        let root = temp.path().join("runner");
        let mut config = Config::default();
        config.paths.bootleg_exe = root.join("bootleg.exe");
        config.paths.mods_dir = temp.path().join("user mods");
        config.paths.game_dir = temp.path().join("game");
        for dir in [&base, &root, &config.paths.mods_dir, &config.paths.game_dir] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(&config.paths.bootleg_exe, []).unwrap();
        // Install a minimal VISE layout.
        fs::write(root.join("vise_core.dll"), []).unwrap();
        let mut proxy = b"MZ...vise_core_bootstrap\0".to_vec();
        proxy.extend(
            "VISE_XINPUT_NO_BOOTSTRAP\0"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        fs::write(root.join("xinput1_4.dll"), proxy).unwrap();
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("mods/example.dll"), b"mod").unwrap();
        fs::create_dir_all(root.join("plugins")).unwrap();
        fs::write(root.join("plugins/one.asi"), b"plugin").unwrap();
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::write(root.join("scripts/one.luau"), b"script").unwrap();
        (temp, base, config)
    }

    #[test]
    fn saves_restores_and_deletes_mod_sets() -> Result<()> {
        let (_temp, base, mut config) = fixture();
        let saved = save(&base, &config, "  My setup  ")?;
        assert_eq!(saved.name, "My setup");
        assert_eq!(saved.native, 1);
        assert_eq!(saved.plugins, 1);
        assert_eq!(saved.scripts, 1);
        assert!(save(&base, &config, "   ").is_err());

        // Change everything after saving.
        mods::set_enabled(&config, &config.paths.bootleg_exe.parent().unwrap().join("mods/example.dll"), false)?;
        mods::set_vise_item_enabled(&config, "plugin", "one.asi", false)?;
        mods::set_vise_item_enabled(&config, "script", "one.luau", false)?;
        mods::set_vise_enabled(&config, false)?;
        config.launch.disable_native_mods = true;

        let applied = apply(&base, &config, "My setup")?;
        assert!(!applied.warnings.iter().any(|w| w.contains("VISE state")));
        assert_eq!(applied.missing.len(), 0);
        assert!(!applied.disable_native_mods);
        let state = mods::list(&config);
        assert!(state.mods[0].enabled);
        let vise = state.vise.unwrap();
        assert!(vise.enabled);
        assert!(vise.plugins[0].enabled);
        assert!(vise.scripts[0].enabled);

        // Saving the same name replaces instead of duplicating.
        config.launch.disable_native_mods = true;
        save(&base, &config, "my setup")?;
        assert_eq!(list(&base).len(), 1);
        assert!(list(&base)[0].disable_native_mods);
        remove(&base, "MY SETUP")?;
        assert!(list(&base).is_empty());
        assert!(apply(&base, &config, "missing").is_err());
        assert!(remove(&base, "missing").is_err());
        Ok(())
    }
}
