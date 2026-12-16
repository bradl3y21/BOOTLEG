//! Local save snapshots (Save Vault): timestamped copies of the active
//! `saves` tree under `<data>\7952987A\vault`, with restore, delete and a
//! rolling auto-backup taken before each play session that changes saves.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::save_import::{
    TITLE, copy_tree, install_staged_saves, plain_dir, story_slots, validate_staged_saves,
};

const FORMAT: &str = "bootleg-save-vault-v1";
const AUTO_KEEP: usize = 5;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    format: String,
    id: String,
    created: u64,
    slots: u64,
    files: u64,
    bytes: u64,
    auto: bool,
    note: String,
    fingerprint: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub created: u64,
    pub slots: u64,
    pub files: u64,
    pub bytes: u64,
    pub auto: bool,
    pub note: String,
}

impl From<Meta> for Snapshot {
    fn from(meta: Meta) -> Self {
        Snapshot {
            id: meta.id,
            created: meta.created,
            slots: meta.slots,
            files: meta.files,
            bytes: meta.bytes,
            auto: meta.auto,
            note: meta.note,
        }
    }
}

fn title_dir(data_dir: &Path) -> Result<PathBuf> {
    Ok(crate::config::data_dir(data_dir)?.join(TITLE))
}

fn vault_dir(data_dir: &Path) -> Result<PathBuf> {
    let vault = title_dir(data_dir)?.join("vault");
    fs::create_dir_all(&vault).with_context(|| format!("Creating {}", vault.display()))?;
    ensure!(
        plain_dir(&vault),
        "The save vault must be a regular directory: {}",
        vault.display()
    );
    Ok(vault)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn walk_files(root: &Path, mut visit: impl FnMut(&Path, &fs::Metadata) -> Result<()>) -> Result<()> {
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let metadata = entry.metadata()?;
            ensure!(
                !metadata.file_type().is_symlink(),
                "Saves contain a link or special file: {}",
                entry.path().display()
            );
            if metadata.is_dir() {
                pending.push(entry.path());
            } else if metadata.is_file() {
                visit(&entry.path(), &metadata)?;
            }
        }
    }
    Ok(())
}

fn tree_stats(root: &Path) -> Result<(u64, u64, String)> {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut hash = Sha256::new();
    let mut rows = Vec::new();
    walk_files(root, |path, metadata| {
        files += 1;
        bytes += metadata.len();
        let relative = path.strip_prefix(root).unwrap_or(path);
        let modified = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        rows.push((relative.to_string_lossy().into_owned(), metadata.len(), modified));
        Ok(())
    })?;
    rows.sort_unstable();
    for (relative, len, modified) in rows {
        hash.update(relative.as_bytes());
        hash.update(len.to_le_bytes());
        hash.update(modified.to_le_bytes());
    }
    Ok((files, bytes, format!("{:x}", hash.finalize())))
}

fn read_meta(dir: &Path) -> Option<Meta> {
    let bytes = fs::read(dir.join("meta.json")).ok()?;
    let meta: Meta = serde_json::from_slice(&bytes).ok()?;
    (meta.format == FORMAT && Path::new(&meta.id).file_name()?.to_str()? == meta.id).then_some(meta)
}

fn all_meta(data_dir: &Path) -> Result<Vec<Meta>> {
    let vault = vault_dir(data_dir)?;
    let mut list = Vec::new();
    for entry in fs::read_dir(&vault)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        if !plain_dir(&entry.path()) {
            continue;
        }
        if let Some(meta) = read_meta(&entry.path()) {
            list.push(meta);
        }
    }
    list.sort_unstable_by(|a, b| b.created.cmp(&a.created).then_with(|| b.id.cmp(&a.id)));
    Ok(list)
}

fn now_parts() -> (u64, u32) {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (duration.as_secs(), duration.subsec_nanos())
}

fn new_id(vault: &Path, auto: bool) -> String {
    let (secs, nanos) = now_parts();
    let prefix = if auto { "auto" } else { "save" };
    let base = format!("{prefix}-{secs:010}-{nanos:09}");
    let mut id = base.clone();
    let mut n = 1;
    while vault.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

fn create_snapshot(
    data_dir: &Path,
    note: &str,
    auto: bool,
    fingerprint: Option<String>,
) -> Result<Snapshot> {
    let title = title_dir(data_dir)?;
    let active = title.join("saves");
    ensure!(
        plain_dir(&active),
        "No active saves to snapshot yet: {}",
        active.display()
    );
    ensure!(
        story_slots(&active).0 > 0,
        "No story saves in {}. Play the game first.",
        active.display()
    );
    let vault = vault_dir(data_dir)?;
    let id = new_id(&vault, auto);
    let staging_name = format!(".staging-{id}");
    let staging = vault.join(&staging_name);
    let staged_saves = staging.join("saves");
    let result = (|| -> Result<Snapshot> {
        fs::create_dir(&staging)?;
        copy_tree(&active, &staged_saves).context("Copying the active saves")?;
        validate_staged_saves(&staged_saves)?;
        let slots = story_slots(&staged_saves).0 as u64;
        ensure!(slots > 0, "No story saves in {}", active.display());
        let (files, bytes, computed) = tree_stats(&staged_saves)?;
        let (created, _) = now_parts();
        let meta = Meta {
            format: FORMAT.into(),
            id: id.clone(),
            created,
            slots,
            files,
            bytes,
            auto,
            note: note.trim().chars().take(120).collect(),
            fingerprint: fingerprint.unwrap_or(computed),
        };
        let mut meta_bytes = serde_json::to_vec_pretty(&meta)?;
        meta_bytes.push(b'\n');
        fs::write(staging.join("meta.json"), meta_bytes)?;
        let final_dir = vault.join(&id);
        ensure!(!final_dir.exists(), "Snapshot id collision, please retry");
        fs::rename(&staging, &final_dir)?;
        Ok(meta.into())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

pub(crate) fn list(data_dir: &Path) -> Result<Vec<Snapshot>> {
    Ok(all_meta(data_dir)?.into_iter().map(Snapshot::from).collect())
}

pub(crate) fn snapshot(data_dir: &Path, note: &str) -> Result<Snapshot> {
    create_snapshot(data_dir, note, false, None)
}

/// Snapshot the active saves before a play session when they changed since
/// the latest snapshot, keeping only the newest [`AUTO_KEEP`] auto snapshots.
pub(crate) fn auto_backup(data_dir: &Path) -> Result<Option<Snapshot>> {
    let title = title_dir(data_dir)?;
    let active = title.join("saves");
    if !plain_dir(&active) || story_slots(&active).0 == 0 {
        return Ok(None);
    }
    let (_, _, fingerprint) = tree_stats(&active)?;
    let mut existing = all_meta(data_dir)?;
    if existing.iter().any(|meta| meta.fingerprint == fingerprint) {
        return Ok(None);
    }
    let created = create_snapshot(data_dir, "Automatic backup before play", true, Some(fingerprint.clone()))?;
    existing.push(Meta {
        format: FORMAT.into(),
        id: created.id.clone(),
        created: created.created,
        slots: created.slots,
        files: created.files,
        bytes: created.bytes,
        auto: true,
        note: created.note.clone(),
        fingerprint,
    });
    existing.sort_unstable_by(|a, b| b.created.cmp(&a.created).then_with(|| b.id.cmp(&a.id)));
    for old in existing.into_iter().filter(|m| m.auto).skip(AUTO_KEEP) {
        if let Ok(vault) = vault_dir(data_dir) {
            let _ = remove_dir(&vault.join(&old.id));
        }
    }
    Ok(Some(created))
}

fn snapshot_dir(data_dir: &Path, id: &str) -> Result<PathBuf> {
    ensure!(valid_id(id), "Invalid snapshot id");
    let vault = vault_dir(data_dir)?;
    let dir = vault.join(id);
    ensure!(plain_dir(&dir), "Snapshot not found");
    Ok(dir)
}

fn remove_dir(dir: &Path) -> Result<()> {
    if plain_dir(dir) {
        fs::remove_dir_all(dir).with_context(|| format!("Removing {}", dir.display()))?;
    }
    Ok(())
}

pub(crate) fn remove(data_dir: &Path, id: &str) -> Result<()> {
    let dir = snapshot_dir(data_dir, id)?;
    ensure!(read_meta(&dir).is_some(), "Snapshot metadata is missing or invalid");
    remove_dir(&dir)
}

pub(crate) fn restore(data_dir: &Path, id: &str) -> Result<String> {
    let snap = snapshot_dir(data_dir, id)?;
    ensure!(read_meta(&snap).is_some(), "Snapshot metadata is missing or invalid");
    let from = snap.join("saves");
    ensure!(plain_dir(&from), "Snapshot has no regular saves directory");
    let title = title_dir(data_dir)?;
    let staging = tempfile::tempdir_in(&title)?;
    let staged = staging.path().join("saves");
    let copied = copy_tree(&from, &staged).context("Copying the snapshot")?;
    validate_staged_saves(&staged)?;
    ensure!(story_slots(&staged).0 > 0, "Snapshot has no story saves");
    let backup = install_staged_saves(&staged, &title)?;
    let note = backup.map_or_else(String::new, |path| {
        format!(
            " Your previous BOOTLEG saves were kept in {}.",
            path.display()
        )
    });
    Ok(format!("Restored {copied} save files.{note}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_import::save_layout;

    fn write(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn write_version(game: &Path, name: &str, version: &str, blobs: &[&str]) {
        let dir = save_layout::container_dir(game, name).join(version);
        write(&dir.join("manifest"), &save_layout::manifest(name, "", blobs));
        write(&dir.join("blobs"), &(blobs.len() as u32).to_le_bytes());
        for (i, blob) in blobs.iter().enumerate() {
            write(&dir.join(i.to_string()), blob.as_bytes());
        }
    }

    fn fixture(story: &str) -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(TITLE)).unwrap();
        let game = temp.path().join(TITLE).join("saves/profile/title");
        write_version(&game, "SARC0001", "v1", &[story]);
        temp
    }

    #[test]
    fn snapshot_restore_and_remove_round_trip() {
        let temp = fixture("story-one");
        let data = temp.path();
        let snap = snapshot(data, "before changes").unwrap();
        assert_eq!(snap.slots, 1);
        assert!(!snap.auto);
        assert_eq!(snap.note, "before changes");

        write_version(
            &data.join(TITLE).join("saves/profile/title"),
            "SARC0001",
            "v2",
            &["story-two"],
        );
        let restored = restore(data, &snap.id).unwrap();
        assert!(restored.starts_with("Restored "), "{restored}");
        assert!(restored.contains("previous BOOTLEG saves were kept"));
        let listed = list(data).unwrap();
        assert_eq!(listed.len(), 1);
        remove(data, &snap.id).unwrap();
        assert!(list(data).unwrap().is_empty());
        assert!(restore(data, "../escape").is_err());
        assert!(remove(data, "missing").is_err());
    }

    #[test]
    fn auto_backup_deduplicates_changes_and_prunes_old_autos() {
        let temp = fixture("one");
        let data = temp.path();
        let first = auto_backup(data).unwrap().unwrap();
        assert!(first.auto);
        assert!(auto_backup(data).unwrap().is_none());

        for (i, story) in ["two", "three", "four", "five", "six", "seven"].iter().enumerate() {
            let game = data.join(TITLE).join("saves/profile/title");
            write_version(&game, "SARC0001", &format!("v{}", i + 2), &[story]);
            // Bump the save mtime so the fingerprint changes even within one second.
            let file = save_layout::container_dir(&game, "SARC0001").join(format!("v{}", i + 2)).join("manifest");
            let bytes = fs::read(&file).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(2));
            fs::write(&file, bytes).unwrap();
            auto_backup(data).unwrap().unwrap();
        }
        let snapshots = list(data).unwrap();
        let autos = snapshots.iter().filter(|s| s.auto).count();
        assert_eq!(autos, AUTO_KEEP);
        assert!(!snapshots.iter().any(|s| s.id == first.id));
    }
}
