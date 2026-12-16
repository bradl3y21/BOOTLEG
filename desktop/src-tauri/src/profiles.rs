//! Shareable BOOTLEG tuning profiles (`settings.ini` snapshots) with backup and undo.
use std::{fs, path::Path};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::settings::{self, Values};

pub const FORMAT: &str = "bootleg-profile-v1";
const MAX_PROFILE_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub format: String,
    pub name: String,
    pub created_at: String,
    #[serde(default)]
    pub hardware: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub settings: Values,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Undo {
    format: String,
    restored: String,
    created_at: String,
    settings: Values,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub name: String,
    pub hardware: String,
    pub target: String,
    pub note: String,
    pub created_at: String,
    pub values: Values,
    pub changed: usize,
    pub total: usize,
}

fn read_profile(path: &Path) -> Result<Profile> {
    let metadata = fs::metadata(path).with_context(|| format!("Reading {}", path.display()))?;
    ensure!(metadata.len() <= MAX_PROFILE_BYTES, "Profile file is too large");
    let bytes = fs::read(path).with_context(|| format!("Reading {}", path.display()))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let mut profile: Profile =
        serde_json::from_slice(bytes).with_context(|| format!("Parsing {}", path.display()))?;
    ensure!(
        profile.format == FORMAT,
        "Unsupported profile format (expected {FORMAT})"
    );
    if profile.name.trim().is_empty() {
        profile.name = "BOOTLEG profile".into();
    }
    Ok(profile)
}

fn undo_path(data_dir: &Path) -> Result<std::path::PathBuf> {
    let root = crate::config::data_dir(data_dir)?;
    Ok(root.join("profiles").join("undo.json"))
}

fn exact_changes(profile: &Values) -> Values {
    let mut changes = Values::new();
    for def in settings::SETTINGS
        .iter()
        .filter(|def| !def.at_launch() && !def.ini_only())
    {
        changes.insert(
            def.key.to_owned(),
            profile.get(def.key).cloned().unwrap_or_else(|| settings::DEFAULT.to_owned()),
        );
    }
    changes
}

fn apply_values(data_dir: &Path, values: &Values) -> Result<(Values, usize)> {
    let root = crate::config::data_dir(data_dir)?;
    let before = settings::load(&root)?;
    let normalized = settings::normalize_values(values)?;
    let after = settings::save(&root, &exact_changes(&normalized))?;
    let mut keys: std::collections::BTreeSet<&String> = before.keys().collect();
    keys.extend(after.keys());
    let changed = keys
        .into_iter()
        .filter(|key| before.get(*key) != after.get(*key))
        .count();
    Ok((after, changed))
}

pub fn export(
    data_dir: &Path,
    path: &Path,
    name: &str,
    hardware: &str,
    target: &str,
    note: &str,
    created_at: &str,
) -> Result<()> {
    let root = crate::config::data_dir(data_dir)?;
    let settings = settings::load(&root)?;
    let profile = Profile {
        format: FORMAT.into(),
        name: if name.trim().is_empty() { "BOOTLEG profile".into() } else { name.trim().to_owned() },
        created_at: created_at.to_owned(),
        hardware: hardware.trim().to_owned(),
        target: target.trim().to_owned(),
        note: note.trim().to_owned(),
        settings,
    };
    let mut bytes = serde_json::to_vec_pretty(&profile)?;
    bytes.push(b'\n');
    ensure!(path.is_absolute(), "Choose an absolute profile path");
    settings::atomic_write(path, &bytes)
}

pub fn apply(data_dir: &Path, path: &Path) -> Result<Applied> {
    let profile = read_profile(path)?;
    let root = crate::config::data_dir(data_dir)?;
    let normalized = settings::normalize_values(&profile.settings)?;
    let undo = Undo {
        format: format!("{FORMAT}-undo"),
        restored: profile.name.clone(),
        created_at: profile.created_at.clone(),
        settings: settings::load(&root)?,
    };
    let undo_file = undo_path(data_dir)?;
    if let Some(parent) = undo_file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut bytes = serde_json::to_vec_pretty(&undo)?;
    bytes.push(b'\n');
    settings::atomic_write(&undo_file, &bytes)?;

    let (values, changed) = apply_values(data_dir, &normalized)?;
    Ok(Applied {
        name: profile.name,
        hardware: profile.hardware,
        target: profile.target,
        note: profile.note,
        created_at: profile.created_at,
        values,
        changed,
        total: normalized.len(),
    })
}

pub fn undo_info(data_dir: &Path) -> Option<String> {
    let path = undo_path(data_dir).ok()?;
    let bytes = fs::read(path).ok()?;
    let undo: Undo = serde_json::from_slice(&bytes).ok()?;
    (undo.format == format!("{FORMAT}-undo")).then_some(undo.restored)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Undone {
    pub restored: String,
    pub values: Values,
    pub changed: usize,
}

pub fn undo(data_dir: &Path) -> Result<Undone> {
    let path = undo_path(data_dir)?;
    let bytes = fs::read(&path).with_context(|| format!("Reading {}", path.display()))?;
    let undo: Undo = serde_json::from_slice(&bytes).context("Parsing profile undo backup")?;
    ensure!(
        undo.format == format!("{FORMAT}-undo"),
        "No profile backup is available"
    );
    let (values, changed) = apply_values(data_dir, &undo.settings)?;
    let _ = fs::remove_file(&path);
    Ok(Undone {
        restored: undo.restored,
        values,
        changed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("7952987A")).unwrap();
        temp
    }

    #[test]
    fn profile_export_apply_and_undo_round_trip() {
        let temp = data_dir();
        let root = temp.path();
        settings::save(
            root,
            &Values::from([
                ("frame_rate".into(), "60".into()),
                ("neural_rendering".into(), "on".into()),
                ("texture_detail".into(), "1 level down".into()),
            ]),
        )
        .unwrap();
        let path = temp.path().join("ultra.json");
        export(root, &path, "Ultra", "RTX 5080", "60 fps", "test", "2026-12-16T00:00:00Z").unwrap();
        let profile = read_profile(&path).unwrap();
        assert_eq!(profile.name, "Ultra");
        assert_eq!(profile.settings["frame_rate"], "60");
        assert_eq!(profile.settings["texture_detail"], "1 level down");

        settings::save(
            root,
            &Values::from([
                ("frame_rate".into(), "default".into()),
                ("neural_rendering".into(), "default".into()),
                ("texture_detail".into(), "default".into()),
            ]),
        )
        .unwrap();
        let applied = apply(root, &path).unwrap();
        assert_eq!(applied.name, "Ultra");
        assert_eq!(applied.values["frame_rate"], "60");
        assert_eq!(applied.values["neural_rendering"], "on");
        assert_eq!(applied.values["texture_detail"], "1 level down");
        assert!(applied.changed >= 3);
        assert_eq!(undo_info(root).as_deref(), Some("Ultra"));

        let undone = undo(root).unwrap();
        assert_eq!(undone.restored, "Ultra");
        assert!(!undone.values.contains_key("frame_rate"));
        assert!(!undone.values.contains_key("neural_rendering"));
        assert!(!undone.values.contains_key("texture_detail"));
        assert_eq!(undo_info(root), None);
    }

    #[test]
    fn profile_rejects_unknown_or_invalid_settings() {
        let temp = data_dir();
        let root = temp.path();
        let path = temp.path().join("bad.json");
        let profile = Profile {
            format: FORMAT.into(),
            name: "Bad".into(),
            created_at: String::new(),
            hardware: String::new(),
            target: String::new(),
            note: String::new(),
            settings: Values::from([("not_a_setting".into(), "on".into())]),
        };
        fs::write(&path, serde_json::to_vec(&profile).unwrap()).unwrap();
        let error = apply(root, &path).unwrap_err().to_string();
        assert!(error.contains("Unknown setting"), "{error}");
        assert_eq!(undo_info(root), None);
    }
}
