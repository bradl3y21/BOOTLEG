//! Local mod archive/folder import with a safe preview and backups.
//! Nothing is downloaded or executed; paths are validated, existing files are
//! backed up before replacement, and path traversal/linked entries are rejected.

use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::{config::Config, mods};

const MAX_FILES: usize = 4000;
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DEPTH: usize = 10;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInstallEntry {
    pub path: String,
    pub destination: String,
    pub group: String,
    pub action: String,
    pub reason: String,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInstallPreview {
    pub source: PathBuf,
    pub source_kind: String,
    pub entries: Vec<ModInstallEntry>,
    pub install_count: usize,
    pub replace_count: usize,
    pub skipped_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInstallResult {
    pub installed: usize,
    pub replaced: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub backup_dir: Option<PathBuf>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
enum SourceKind {
    Zip(PathBuf),
    Folder,
}

#[derive(Clone, Debug)]
struct SourceEntry {
    parts: Vec<String>,
    size: u64,
    raw_zip_name: Option<String>,
    actual: PathBuf,
}

#[derive(Clone, Debug)]
struct PlanEntry {
    public: ModInstallEntry,
    target: PathBuf,
    source_entry: SourceEntry,
    root_group: String,
}

struct Plan {
    preview: ModInstallPreview,
    entries: Vec<PlanEntry>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn hash_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(windows)]
fn is_reparse(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

fn validate_parts(parts: &[String]) -> Result<()> {
    ensure!(!parts.is_empty() && parts.len() <= MAX_DEPTH, "Unsafe mod path");
    for part in parts {
        ensure!(
            mods::safe_name(part) && part != "." && part != "..",
            "Unsafe mod path"
        );
    }
    Ok(())
}

fn strip_common_root(mut entries: Vec<(Vec<String>, u64, Option<String>, PathBuf)>) -> Vec<(Vec<String>, u64, Option<String>, PathBuf)> {
    let first = entries
        .first()
        .and_then(|entry| (entry.0.len() > 1).then(|| entry.0[0].clone()));
    let Some(first) = first else {
        return entries;
    };
    if matches!(
        first.to_ascii_lowercase().as_str(),
        "mods" | "plugins" | "scripts" | "stream" | "profiles" | "tools" | "docs" | "licenses"
    ) {
        return entries;
    }
    if entries
        .iter()
        .all(|entry| entry.0.len() > 1 && entry.0[0].eq_ignore_ascii_case(&first))
    {
        for entry in &mut entries {
            entry.0.remove(0);
        }
    }
    entries
}

fn list_zip(path: &Path) -> Result<(Vec<SourceEntry>, Vec<String>)> {
    let file = fs::File::open(path).with_context(|| format!("Opening {}", path.display()))?;
    let mut archive = ZipArchive::new(file).context("Opening the mod ZIP archive")?;
    ensure!(archive.len() <= MAX_FILES, "The archive contains too many files");
    let mut entries: Vec<(Vec<String>, u64, Option<String>, PathBuf)> = Vec::new();
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let file = archive.by_index(index)?;
        if file.is_dir() {
            continue;
        }
        let raw = file.name().to_owned();
        let normalized = raw.replace('\\', "/");
        ensure!(
            !normalized.starts_with('/') && !normalized.contains(':'),
            "Unsafe path in archive: {raw}"
        );
        let mut parts = Vec::new();
        for part in normalized.split('/') {
            ensure!(!part.is_empty() && part != "." && part != "..", "Unsafe path in archive: {raw}");
            ensure!(mods::safe_name(part), "Unsafe path in archive: {raw}");
            parts.push(part.to_owned());
        }
        validate_parts(&parts)?;
        if let Some(mode) = file.unix_mode()
            && mode & 0o170000 == 0o120000
        {
            bail!("The archive contains a symbolic link: {raw}");
        }
        let size = file.size();
        ensure!(size <= MAX_FILE_BYTES, "A file in the archive is too large: {raw}");
        total = total.saturating_add(size);
        ensure!(total <= MAX_TOTAL_BYTES, "The archive is too large to install");
        let key = parts.join("/").to_ascii_lowercase();
        ensure!(seen.insert(key), "The archive contains duplicate paths: {raw}");
        entries.push((parts, size, Some(raw), PathBuf::new()));
    }
    ensure!(!entries.is_empty(), "The archive has no files");
    let entries = strip_common_root(entries);
    Ok((
        entries
            .into_iter()
            .map(|(parts, size, raw_zip_name, actual)| SourceEntry {
                parts,
                size,
                raw_zip_name,
                actual,
            })
            .collect(),
        Vec::new(),
    ))
}

fn walk_folder(root: &Path, dir: &Path, entries: &mut Vec<SourceEntry>, total: &mut u64) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        ensure!(!is_reparse(&meta), "Linked paths cannot be imported: {}", entry.path().display());
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Invalid file name in mod folder"))?;
        ensure!(mods::safe_name(&name), "Unsafe file name in mod folder: {name}");
        if meta.is_dir() {
            walk_folder(root, &entry.path(), entries, total)?;
        } else if meta.is_file() {
            let path = entry.path();
            let rel = path.strip_prefix(root).context("Path outside mod folder")?;
            let mut parts = Vec::new();
            for part in rel.components() {
                match part {
                    std::path::Component::Normal(value) => {
                        parts.push(value.to_string_lossy().into_owned())
                    }
                    _ => bail!("Unsafe path in mod folder"),
                }
            }
            validate_parts(&parts)?;
            ensure!(entries.len() < MAX_FILES, "The folder contains too many files");
            let size = meta.len();
            ensure!(size <= MAX_FILE_BYTES, "A file in the folder is too large: {name}");
            *total = total.saturating_add(size);
            ensure!(*total <= MAX_TOTAL_BYTES, "The folder is too large to install");
            entries.push(SourceEntry {
                parts,
                size,
                raw_zip_name: None,
                actual: entry.path(),
            });
        }
    }
    Ok(())
}

fn list_folder(path: &Path) -> Result<Vec<SourceEntry>> {
    let mut entries = Vec::new();
    let mut total = 0u64;
    walk_folder(path, path, &mut entries, &mut total)?;
    ensure!(!entries.is_empty(), "The folder has no files");
    let stripped = strip_common_root(
        entries
            .into_iter()
            .map(|entry| (entry.parts, entry.size, None, entry.actual))
            .collect(),
    );
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (parts, size, _, actual) in stripped {
        ensure!(
            seen.insert(parts.join("/").to_ascii_lowercase()),
            "The folder contains duplicate paths"
        );
        out.push(SourceEntry {
            parts,
            size,
            raw_zip_name: None,
            actual,
        });
    }
    Ok(out)
}

fn read_entry(kind: &SourceKind, entry: &SourceEntry) -> Result<Vec<u8>> {
    match kind {
        SourceKind::Zip(path) => {
            let raw = entry.raw_zip_name.as_deref().context("Missing ZIP entry name")?;
            let file = fs::File::open(path)?;
            let mut archive = ZipArchive::new(file).context("Opening the mod ZIP archive")?;
            let mut file = archive.by_name(raw)?;
            ensure!(file.size() <= MAX_FILE_BYTES, "A file in the archive is too large");
            let mut bytes = Vec::with_capacity(file.size() as usize);
            file.read_to_end(&mut bytes)?;
            Ok(bytes)
        }
        SourceKind::Folder => {
            let meta = fs::symlink_metadata(&entry.actual)?;
            ensure!(meta.is_file() && !is_reparse(&meta), "Unsafe mod folder file");
            ensure!(meta.len() <= MAX_FILE_BYTES, "A file in the folder is too large");
            Ok(fs::read(&entry.actual)?)
        }
    }
}

fn blocked_extension(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".exe", ".com", ".cmd", ".bat", ".ps1", ".vbs", ".scr", ".lnk"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

enum Classified {
    Destination {
        group: &'static str,
        root: PathBuf,
        rel: Vec<String>,
        reason: String,
    },
    Skip(String),
    Blocked(String),
}

fn classify(
    parts: &[String],
    mods_root: &Path,
    plugins_dir: &Path,
    scripts_dir: &Path,
) -> Classified {
    let first = parts[0].to_ascii_lowercase();
    let rest = &parts[1..];
    let lower = |value: &str| value.to_ascii_lowercase();
    let check_payload = |rel: &[String]| -> std::result::Result<(), String> {
        let last = rel.last().map(|s| lower(s)).unwrap_or_default();
        if mods::runtime_file(&last) || blocked_extension(&last) {
            return Err(format!("{last} is a loader/runtime or executable file and is not installed as a mod."));
        }
        Ok(())
    };
    match first.as_str() {
        "mods" | "stream" => {
            if first == "stream" {
                if rest.is_empty() {
                    return Classified::Skip("Empty folder entry".into());
                }
                let mut rel = vec!["stream".to_owned()];
                rel.extend(rest.iter().cloned());
                if let Err(reason) = check_payload(&rel) {
                    return Classified::Blocked(reason);
                }
                return Classified::Destination {
                    group: "mods",
                    root: mods_root.to_owned(),
                    rel,
                    reason: "VISE / native mods folder".into(),
                };
            }
            if rest.is_empty() {
                return Classified::Skip("Empty folder entry".into());
            }
            if let Err(reason) = check_payload(rest) {
                return Classified::Blocked(reason);
            }
            Classified::Destination {
                group: "mods",
                root: mods_root.to_owned(),
                rel: rest.to_vec(),
                reason: "Native / VISE VFS mods folder".into(),
            }
        }
        "plugins" | "scripts" => {
            if rest.is_empty() {
                return Classified::Skip("Empty folder entry".into());
            }
            if let Err(reason) = check_payload(rest) {
                return Classified::Blocked(reason);
            }
            let (group, root) = if first == "plugins" {
                ("plugins", plugins_dir.to_owned())
            } else {
                ("scripts", scripts_dir.to_owned())
            };
            Classified::Destination {
                group,
                root,
                rel: rest.to_vec(),
                reason: if group == "plugins" {
                    "VISE plugins folder".into()
                } else {
                    "VISE Luau scripts folder".into()
                },
            }
        }
        "profiles" | "tools" | "docs" | "licenses" => Classified::Skip(
            "VISE bundle/documentation folder is not installed by the mod importer.".into(),
        ),
        "install-vise.cmd" | "install-vise.sh" | "sha256sums.txt" | "vise-bundle.json"
        | "xinput1_4.dll" | "vise_core.dll" | "vise.ini" => Classified::Blocked(
            "Loader files are managed by Install VISE, not the mod importer.".into(),
        ),
        _ if rest.is_empty() => {
            let name = &parts[0];
            let lower_name = lower(name);
            let (active_base, _) = mods::loaded_name(lower_name.as_str());
            if mods::runtime_file(active_base) || blocked_extension(active_base) {
                return Classified::Blocked(format!(
                    "Loader/runtime or executable file blocked: {name}"
                ));
            }
            if mods::native_kind(name).is_some() {
                Classified::Destination {
                    group: "mods",
                    root: mods_root.to_owned(),
                    rel: vec![name.clone()],
                    reason: "Native mod".into(),
                }
            } else if mods::ext_is(name, "luau") {
                Classified::Destination {
                    group: "scripts",
                    root: scripts_dir.to_owned(),
                    rel: vec![name.clone()],
                    reason: "VISE Luau script".into(),
                }
            } else if lower_name.ends_with(".md")
                || lower_name.ends_with(".txt")
                || lower_name.starts_with("readme")
                || lower_name.starts_with("license")
                || lower_name.starts_with("changelog")
            {
                Classified::Skip("Documentation is not installed.".into())
            } else {
                Classified::Skip("Unrecognized file type (skipped).".into())
            }
        }
        _ => Classified::Skip("Unrecognized folder layout (skipped).".into()),
    }
}

fn is_vise_bundle(entries: &[SourceEntry]) -> bool {
    let has = |want: &str| {
        entries
            .iter()
            .any(|entry| entry.parts.len() == 1 && entry.parts[0].eq_ignore_ascii_case(want))
    };
    has("vise-bundle.json") && has("vise_core.dll") && has("xinput1_4.dll")
}

fn plan(config: &Config, source: &Path) -> Result<Plan> {
    let runner = mods::runner(config)?.to_owned();
    let source = source.to_owned();
    ensure!(source.is_absolute(), "Choose an absolute mod source path");
    let meta = fs::symlink_metadata(&source).with_context(|| format!("Opening {}", source.display()))?;
    ensure!(!is_reparse(&meta), "Linked sources cannot be imported");
    let (kind, entries) = if meta.is_dir() {
        if source == runner {
            bail!("Choose a mod folder or ZIP archive, not the runner folder");
        }
        (SourceKind::Folder, list_folder(&source)?)
    } else if meta.is_file() {
        let ext = source.extension().and_then(|e| e.to_str()).unwrap_or_default();
        ensure!(ext.eq_ignore_ascii_case("zip"), "Choose a .zip archive or a mod folder");
        (SourceKind::Zip(source.clone()), list_zip(&source)?.0)
    } else {
        bail!("Choose a .zip archive or a mod folder");
    };
    ensure!(!is_vise_bundle(&entries), "This is a VISE release bundle. Use Install or update VISE instead.");
    let mods_root = runner.join("mods");
    let (plugins_dir, scripts_dir) = mods::vise_install_dirs(config)?;
    let mut preview = ModInstallPreview {
        source: source.clone(),
        source_kind: if matches!(kind, SourceKind::Zip(_)) { "archive".into() } else { "folder".into() },
        entries: Vec::new(),
        install_count: 0,
        replace_count: 0,
        skipped_count: 0,
        warnings: Vec::new(),
    };
    let mut planned = Vec::new();
    let mut seen_destinations = HashSet::new();
    for entry in entries {
        let path = entry.parts.join("/");
        let classified = classify(&entry.parts, &mods_root, &plugins_dir, &scripts_dir);
        let (group, _root, rel, action, reason, target) = match classified {
            Classified::Destination { group, root, rel, reason } => {
                let target = rel.iter().fold(root.clone(), |mut p, part| {
                    p.push(part);
                    p
                });
                ensure!(
                    seen_destinations.insert(target.to_string_lossy().to_ascii_lowercase()),
                    "Multiple files map to the same destination: {}",
                    target.display()
                );
                // Preview hashing also proves the file can be read.
                let bytes = read_entry(&kind, &entry)?;
                let source_hash = hash_bytes(&bytes);
                let existing = mods::metadata(&target)?;
                let (action, why) = match existing {
                    Some(meta) if !meta.is_file() => {
                        ("blocked".to_owned(), "Destination is not a regular file.".to_owned())
                    }
                    Some(_) => {
                        let existing_hash = hash_bytes(&fs::read(&target)?);
                        if existing_hash.eq_ignore_ascii_case(&source_hash) {
                            ("same".into(), "Already installed with identical content.".into())
                        } else {
                            ("replace".into(), format!("Will back up and replace the existing file. {reason}"))
                        }
                    }
                    None => ("install".into(), reason.clone()),
                };
                (group, root, rel, action, why, Some(target))
            }
            Classified::Skip(reason) => ("skip", PathBuf::new(), Vec::new(), "skip".into(), reason, None),
            Classified::Blocked(reason) => ("blocked", PathBuf::new(), Vec::new(), "blocked".into(), reason, None),
        };
        if action == "skip" || action == "blocked" {
            preview.skipped_count += 1;
        } else if action == "replace" {
            preview.replace_count += 1;
        } else if action == "install" {
            preview.install_count += 1;
        }
        let destination = if target.is_some() {
            format!("{group}/{}", rel.join("/"))
        } else {
            String::new()
        };
        if action == "blocked" {
            preview.warnings.push(format!("{path}: {reason}"));
        }
        let public = ModInstallEntry {
            path,
            destination: destination.clone(),
            group: group.to_string(),
            action: action.clone(),
            reason: reason.clone(),
            size: entry.size,
        };
        preview.entries.push(public.clone());
        if let Some(target) = target {
            // Keep only actionable entries in the plan.
            if action == "install" || action == "replace" {
                planned.push(PlanEntry {
                    public,
                    target,
                    source_entry: entry,
                    root_group: group.to_string(),
                });
            }
        }
    }
    if planned.iter().any(|entry| entry.root_group == "plugins" || entry.root_group == "scripts")
        && mods::vise_root(config).ok().flatten().is_none()
    {
        preview.warnings.push(
            "VISE is not installed yet. Plugin and script files will stay in the runner folders until VISE is installed."
                .into(),
        );
    }
    Ok(Plan { preview, entries: planned })
}

pub fn preview(config: &Config, source: &Path) -> Result<ModInstallPreview> {
    Ok(plan(config, source)?.preview)
}

fn backup_dir(base: &Path) -> PathBuf {
    let stem = format!("mod-install-{}", now());
    let mut candidate = base.join("mod-backups").join(&stem);
    let mut suffix = 1u32;
    while candidate.exists() {
        candidate = base.join("mod-backups").join(format!("{stem}-{suffix}"));
        suffix += 1;
    }
    candidate
}

pub fn install(config: &Config, base: &Path, source: &Path) -> Result<ModInstallResult> {
    let plan = plan(config, source)?;
    let kind = match &plan.preview.source_kind[..] {
        "archive" => SourceKind::Zip(plan.preview.source.clone()),
        _ => SourceKind::Folder,
    };
    let needs_backup = plan.entries.iter().any(|entry| mods::metadata(&entry.target).ok().flatten().is_some());
    let backup_root = needs_backup.then(|| backup_dir(base));
    let mut installed = 0usize;
    let mut replaced = 0usize;
    let mut completed: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut backup_used = None;
    let result = (|| -> Result<()> {
        for entry in &plan.entries {
            let bytes = read_entry(&kind, &entry.source_entry)?;
            if let Some(parent) = entry.target.parent() {
                mods::create_dir(parent)?;
            }
            let existed_meta = mods::metadata(&entry.target)?;
            let existed = existed_meta.is_some();
            let backup_copy = if existed {
                ensure!(
                    existed_meta.as_ref().is_some_and(fs::Metadata::is_file),
                    "{} is not a regular file",
                    entry.target.display()
                );
                let root = backup_root.as_ref().context("Missing backup folder")?;
                let rel = entry
                    .public
                    .destination
                    .split_once('/')
                    .map(|(_, rest)| rest)
                    .unwrap_or(&entry.public.path);
                let backup = root.join(&entry.root_group).join(rel);
                if let Some(parent) = backup.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&entry.target, &backup)?;
                backup_used = Some(root.clone());
                Some(backup)
            } else {
                None
            };
            let mut temp = tempfile::NamedTempFile::new_in(entry.target.parent().unwrap())?;
            temp.write_all(&bytes)?;
            temp.as_file().sync_all()?;
            if entry.target.exists() {
                fs::remove_file(&entry.target)
                    .with_context(|| format!("Replacing {}", entry.target.display()))?;
            }
            temp.persist(&entry.target)
                .with_context(|| format!("Installing {}", entry.target.display()))?;
            completed.push((entry.target.clone(), backup_copy));
            if existed {
                replaced += 1;
            } else {
                installed += 1;
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        for (dest, backup) in completed.into_iter().rev() {
            let _ = fs::remove_file(&dest);
            if let Some(backup) = backup {
                let _ = fs::copy(backup, &dest);
            }
        }
        return Err(error);
    }
    Ok(ModInstallResult {
        installed,
        replaced,
        unchanged: plan.preview.entries.iter().filter(|e| e.action == "same").count(),
        skipped: plan.preview.skipped_count,
        backup_dir: backup_used,
        warnings: plan.preview.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf, Config) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("launcher");
        let root = temp.path().join("runner");
        let game = temp.path().join("game");
        let mut config = Config::default();
        config.paths.bootleg_exe = root.join("bootleg.exe");
        config.paths.game_dir = game;
        for dir in [&base, &root, &config.paths.game_dir] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(&config.paths.bootleg_exe, []).unwrap();
        (temp, base, config)
    }

    fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
        let file = fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn preview_classifies_layouts_and_install_backs_up_existing_files() -> Result<()> {
        let (temp, base, config) = fixture();
        let root = config.paths.bootleg_exe.parent().unwrap().to_owned();
        fs::create_dir_all(root.join("mods"))?;
        fs::write(root.join("mods/existing.asi"), b"old")?;
        let zip = temp.path().join("mod.zip");
        write_zip(
            &zip,
            &[
                ("MyMod/existing.asi", b"new"),
                ("MyMod/readme.md", b"readme"),
                ("MyMod/plugins/helper.asi", b"helper"),
                ("MyMod/scripts/example.luau", b"script"),
                ("MyMod/mods/stream/data.bin", b"data"),
                ("MyMod/xinput1_4.dll", b"MZ"),
            ],
        );
        let preview = preview(&config, &zip)?;
        assert_eq!(preview.install_count, 3);
        assert_eq!(preview.replace_count, 1);
        let existing = preview.entries.iter().find(|e| e.path == "existing.asi").unwrap();
        assert_eq!(existing.action, "replace");
        assert_eq!(existing.destination, "mods/existing.asi");
        let blocked = preview.entries.iter().find(|e| e.path == "xinput1_4.dll").unwrap();
        assert_eq!(blocked.action, "blocked");
        let readme = preview.entries.iter().find(|e| e.path == "readme.md").unwrap();
        assert_eq!(readme.action, "skip");

        let result = install(&config, &base, &zip)?;
        assert_eq!(result.installed, 3);
        assert_eq!(result.replaced, 1);
        assert!(result.backup_dir.as_ref().is_some_and(|p| p.exists()));
        assert_eq!(fs::read(root.join("mods/existing.asi"))?, b"new");
        assert_eq!(fs::read(root.join("plugins/helper.asi"))?, b"helper");
        assert_eq!(fs::read(root.join("scripts/example.luau"))?, b"script");
        assert_eq!(fs::read(root.join("mods/stream/data.bin"))?, b"data");
        assert!(!root.join("xinput1_4.dll").exists());
        Ok(())
    }

    #[test]
    fn folder_import_rejects_traversal_and_vise_bundles() -> Result<()> {
        let (temp, _base, config) = fixture();
        let folder = temp.path().join("mod");
        fs::create_dir(&folder)?;
        fs::write(folder.join("a.asi"), b"a")?;
        let folder_preview = preview(&config, &folder)?;
        assert_eq!(folder_preview.install_count, 1);

        let bundle = temp.path().join("bundle");
        fs::create_dir(&bundle)?;
        fs::write(bundle.join("vise-bundle.json"), b"{}")?;
        fs::write(bundle.join("vise_core.dll"), b"core")?;
        fs::write(bundle.join("xinput1_4.dll"), b"MZ")?;
        assert!(preview(&config, &bundle).unwrap_err().to_string().contains("VISE release bundle"));

        assert!(super::classify(
            &["..".into(), "evil.dll".into()],
            &config.paths.bootleg_exe.parent().unwrap().join("mods"),
            &config.paths.bootleg_exe.parent().unwrap().join("plugins"),
            &config.paths.bootleg_exe.parent().unwrap().join("scripts"),
        ).is_skip_or_blocked());
        Ok(())
    }

    trait ClassifiedTest {
        fn is_skip_or_blocked(&self) -> bool;
    }
    impl ClassifiedTest for Classified {
        fn is_skip_or_blocked(&self) -> bool {
            matches!(self, Classified::Skip(_) | Classified::Blocked(_))
        }
    }
}
