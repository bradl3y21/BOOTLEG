//! Opt-in VISE bundle manager: fetch a verified GitHub release, install or
//! update VISE beside bootleg.exe, preserve user configs/content, back up
//! conflicts, and remove only files still matching the install manifest.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::{config::Config, mods, settings};

const RELEASE_API: &str = "https://api.github.com/repos/letilav0/VISE/releases/latest";
const MAX_CHECKSUMS: u64 = 1024 * 1024;
const MAX_BUNDLE: u64 = 64 * 1024 * 1024;
const MAX_EXTRACTED: u64 = 512 * 1024 * 1024;
const MAX_ARCHIVE_FILES: usize = 5000;
const MANIFEST_FILE: &str = ".vise-install-manifest.json";
const MANIFEST_SCHEMA: &str = "vise.installer_manifest.v1";
const PROXY: &str = "xinput1_4.dll";
const PROXY_OFF: &str = "xinput1_4.dll.off";
const PROXY_DISABLED: &str = "xinput1_4.dll.disabled";
const PROXY_BAK: &str = "xinput1_4.dll.pre-vise.bak";

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViseInstallInfo {
    pub installed: bool,
    pub version: Option<String>,
    pub target_build: Option<String>,
    pub managed: bool,
    pub proxy_disabled: bool,
    pub backup_present: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViseInstallResult {
    pub action: String,
    pub version: String,
    pub written: usize,
    pub unchanged: usize,
    pub preserved: usize,
    pub removed: usize,
    pub kept: usize,
    pub backup_dir: Option<PathBuf>,
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct BundleManifest {
    schema: String,
    version: String,
    platform: String,
    entry_proxy: String,
    core_library: String,
    #[serde(default)]
    preserved_user_files: Vec<String>,
    #[serde(default)]
    bundled_plugins: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct InstallManifest {
    schema: String,
    version: String,
    installed_files: Vec<String>,
    file_hashes: BTreeMap<String, String>,
    created_files: Vec<String>,
    proxy_file: String,
    proxy_backup: Option<String>,
    installed_by: String,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn client() -> Result<Client> {
    Client::builder()
        .user_agent("BOOTLEG-Launcher")
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(180))
        .build()
        .context("Creating the VISE download client")
}

fn read_manifest(root: &Path) -> Option<InstallManifest> {
    let bytes = fs::read(root.join(MANIFEST_FILE)).ok()?;
    let manifest: InstallManifest = serde_json::from_slice(&bytes).ok()?;
    (manifest.schema == MANIFEST_SCHEMA).then_some(manifest)
}

pub fn local_info(config: &Config) -> ViseInstallInfo {
    let Ok(root) = mods::runner(config) else {
        return ViseInstallInfo::default();
    };
    let installed = root.join("vise_core.dll").is_file();
    let (version, target_build) = fs::read(root.join("vise-bundle.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .map(|bundle| {
            (
                bundle["version"].as_str().map(str::to_owned),
                bundle["target_build"].as_str().map(str::to_owned),
            )
        })
        .unwrap_or((None, None));
    let managed = read_manifest(&root).is_some();
    let proxy_disabled = !root.join(PROXY).is_file()
        && (root.join(PROXY_OFF).is_file() || root.join(PROXY_DISABLED).is_file());
    let backup_present = has_proxy_backup(&root);
    ViseInstallInfo {
        installed,
        version,
        target_build,
        managed,
        proxy_disabled,
        backup_present,
    }
}

fn has_proxy_backup(root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(root) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.starts_with(&format!("{PROXY_BAK}"))
    })
}

fn safe_rel(rel: &str) -> Result<Vec<String>> {
    ensure!(!rel.is_empty(), "Empty archive path");
    ensure!(
        !rel.starts_with(['/', '\\']) && !rel.contains(':'),
        "Unsafe archive path: {rel}"
    );
    let mut parts = Vec::new();
    for part in rel.split(['/', '\\']) {
        ensure!(
            !part.is_empty() && part != "." && part != "..",
            "Unsafe archive path: {rel}"
        );
        ensure!(mods::safe_name(part), "Unsafe archive path: {rel}");
        parts.push(part.to_owned());
    }
    Ok(parts)
}

fn join_safe(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut path = root.to_owned();
    for part in safe_rel(rel)? {
        path.push(part);
    }
    Ok(path)
}

fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= MAX_BUNDLE * 2, "File is too large: {}", path.display());
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn parse_checksums(text: &str) -> Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next().context("Missing checksum hash")?;
        let path = parts.next().context("Missing checksum path")?;
        ensure!(
            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid checksum on line {}",
            index + 1
        );
        let path = path.trim_start_matches('*').replace('\\', "/");
        let parts = safe_rel(&path)?;
        let key = parts.join("/");
        out.insert(key, hash.to_ascii_lowercase());
    }
    ensure!(!out.is_empty(), "Checksum file is empty");
    Ok(out)
}

fn bundle_version_from_asset(name: &str) -> Option<String> {
    let version = name
        .strip_prefix("VISE-Runner-Bundle-")?
        .strip_suffix("-windows-x64.zip")?;
    let valid = !version.is_empty()
        && version.split('.').count() >= 2
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    valid.then(|| version.to_owned())
}

fn download(client: &Client, url: &str, limit: u64, title: &str) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .with_context(|| format!("Downloading {title}"))?
        .error_for_status()
        .with_context(|| format!("Downloading {title}"))?;
    if let Some(length) = response.content_length() {
        ensure!(length <= limit, "{title} exceeds the download size limit");
    }
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("Downloading {title}"))?;
    ensure!(bytes.len() as u64 <= limit, "{title} exceeds the download size limit");
    Ok(bytes)
}

fn fetch_release(client: &Client) -> Result<(String, String, String)> {
    let bytes = download(client, RELEASE_API, 2 * 1024 * 1024, "VISE release metadata")?;
    let release: Release = serde_json::from_slice(&bytes).context("Reading VISE release metadata")?;
    let tag_version = release.tag_name.trim_start_matches(['v', 'V']).to_owned();
    let checksums = release
        .assets
        .iter()
        .find(|asset| asset.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .context("The latest VISE release has no SHA256SUMS.txt")?;
    let bundle = release
        .assets
        .iter()
        .find_map(|asset| {
            bundle_version_from_asset(&asset.name).map(|version| (asset, version))
        })
        .context("The latest VISE release has no Windows runner bundle")?;
    ensure!(
        tag_version.is_empty() || bundle.1 == tag_version,
        "VISE release tag {} does not match bundle {}",
        release.tag_name,
        bundle.0.name
    );
    Ok((
        bundle.1,
        bundle.0.browser_download_url.clone(),
        checksums.browser_download_url.clone(),
    ))
}

struct Bundle {
    _temp: tempfile::TempDir,
    root: PathBuf,
    version: String,
    manifest: BundleManifest,
    checksums: HashMap<String, String>,
}

fn extract_bundle(zip_bytes: &[u8], expected_version: &str) -> Result<Bundle> {
    let temp = tempfile::tempdir().context("Creating a temporary VISE folder")?;
    let mut archive = ZipArchive::new(io::Cursor::new(zip_bytes)).context("Opening the VISE bundle")?;
    ensure!(
        archive.len() <= MAX_ARCHIVE_FILES,
        "The VISE bundle contains too many files"
    );
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index)?;
        if file.is_dir() {
            continue;
        }
        let raw = file.name().replace('\\', "/");
        let parts = safe_rel(&raw)?;
        if let Some(mode) = file.unix_mode()
            && mode & 0o170000 == 0o120000
        {
            bail!("The VISE bundle contains a symbolic link");
        }
        let size = file.size();
        ensure!(size <= MAX_BUNDLE, "A VISE bundle file is too large");
        total = total.saturating_add(size);
        ensure!(total <= MAX_EXTRACTED, "The VISE bundle is too large to extract");
        let mut bytes = Vec::with_capacity(size as usize);
        file.read_to_end(&mut bytes)?;
        entries.push((parts.join("/"), bytes));
    }
    ensure!(!entries.is_empty(), "The VISE bundle is empty");
    let mut prefix: Option<String> = None;
    for (path, _) in &entries {
        let (first, rest) = path.split_once('/').context("VISE bundle has no top-level folder")?;
        ensure!(!rest.is_empty(), "Unexpected file at VISE bundle root: {path}");
        match &prefix {
            None => prefix = Some(first.to_owned()),
            Some(expected) => ensure!(expected == first, "VISE bundle has multiple top-level folders"),
        }
    }
    let prefix = prefix.unwrap();
    let root = temp.path().join("bundle");
    fs::create_dir_all(&root)?;
    let mut seen = HashSet::new();
    for (path, bytes) in entries {
        let stripped = path.strip_prefix(&(prefix.clone() + "/")).unwrap_or(&path);
        ensure!(seen.insert(stripped.to_ascii_lowercase()), "Duplicate entry in VISE bundle: {stripped}");
        let dest = join_safe(&root, stripped)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, bytes)?;
    }

    let checksums_path = root.join("SHA256SUMS.txt");
    let checksums_text = fs::read_to_string(&checksums_path).context("VISE bundle is missing SHA256SUMS.txt")?;
    let checksums = parse_checksums(&checksums_text)?;
    for (rel, expected) in &checksums {
        let path = join_safe(&root, rel)?;
        let actual = sha256_file(&path).with_context(|| format!("Verifying {rel}"))?;
        ensure!(actual.eq_ignore_ascii_case(expected), "SHA-256 mismatch for {rel}");
    }
    // Reject unlisted payload files; SHA256SUMS.txt itself is the only exception.
    for entry in walk_files(&root)? {
        let rel = relative_slash(&root, &entry)?;
        if rel == "SHA256SUMS.txt" || rel == "Install-VISE.cmd" || rel == "Install-VISE.sh" {
            continue;
        }
        ensure!(checksums.contains_key(&rel), "Unlisted file in VISE bundle: {rel}");
    }
    let manifest_bytes = fs::read(root.join("vise-bundle.json")).context("VISE bundle is missing vise-bundle.json")?;
    let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes).context("Reading vise-bundle.json")?;
    ensure!(manifest.schema == "vise.bundle_manifest.v1", "Unexpected VISE bundle schema");
    ensure!(manifest.platform == "windows-x64", "VISE bundle is not for Windows x64");
    ensure!(manifest.entry_proxy == PROXY, "Unexpected VISE entry proxy");
    ensure!(manifest.core_library == "vise_core.dll", "Unexpected VISE core library");
    ensure!(
        manifest.version == expected_version,
        "VISE bundle version {} does not match release {}",
        manifest.version,
        expected_version
    );
    ensure!(checksums.contains_key("vise-bundle.json"), "VISE bundle manifest is not checksummed");
    Ok(Bundle {
        _temp: temp,
        root,
        version: manifest.version.clone(),
        manifest,
        checksums,
    })
}

fn walk_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let meta = fs::symlink_metadata(entry.path())?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(meta.file_attributes() & 0x400 == 0, "Linked path in VISE bundle");
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                files.push(entry.path());
            } else {
                bail!("Unsupported file in VISE bundle: {}", entry.path().display());
            }
        }
    }
    files.sort();
    Ok(files)
}

fn relative_slash(root: &Path, path: &Path) -> Result<String> {
    let rel = path.strip_prefix(root).context("Path outside bundle")?;
    let mut parts = Vec::new();
    for part in rel.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            _ => bail!("Unsafe relative path"),
        }
    }
    Ok(parts.join("/"))
}

fn is_vise_proxy(bytes: &[u8]) -> bool {
    let bootstrap = b"vise_core_bootstrap\0";
    let flag: Vec<u8> = "VISE_XINPUT_NO_BOOTSTRAP\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.starts_with(b"MZ")
        && bytes.windows(bootstrap.len()).any(|s| s == bootstrap)
        && bytes.windows(flag.len()).any(|s| s == flag)
}

fn between(rel: &str, prefix: &str) -> bool {
    rel.eq_ignore_ascii_case(prefix)
        || rel
            .to_ascii_lowercase()
            .starts_with(&format!("{}/", prefix.to_ascii_lowercase()))
}

fn is_preserved(rel: &str, preserved: &[String]) -> bool {
    let lower = rel.to_ascii_lowercase();
    preserved.iter().any(|path| {
        let path = path.replace('\\', "/");
        let path = path.to_ascii_lowercase();
        if path.ends_with('/') {
            lower.starts_with(&path)
        } else {
            lower == path
        }
    })
}

/// Older CLI/manage manifests can remain beside the runner after an earlier
/// install. Their hashes count as VISE-owned for upgrades, and they are removed
/// once BOOTLEG writes a fresh installer manifest so proxy verification sees one
/// consistent record.
fn read_old_manifest_hashes(root: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for (file, schema) in [
        (".vise-manage-manifest.json", "vise.manage-manifest.v1"),
        (".vise-stage-manifest.json", "vise.stage-manifest.v1"),
        (".vise-install-manifest.json", MANIFEST_SCHEMA),
    ] {
        let Ok(bytes) = fs::read(root.join(file)) else {
            continue;
        };
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if json["schema"] != schema {
            continue;
        }
        if let Some(files) = json["files"].as_array() {
            for entry in files {
                if let (Some(path), Some(hash)) = (
                    entry["path"].as_str(),
                    entry["sha256"].as_str(),
                ) {
                    out.insert(path.to_ascii_lowercase(), hash.to_ascii_lowercase());
                }
            }
        }
        if let Some(hashes) = json["file_hashes"].as_object() {
            for (path, hash) in hashes {
                if let Some(hash) = hash.as_str() {
                    out.insert(path.to_ascii_lowercase(), hash.to_ascii_lowercase());
                }
            }
        }
    }
    out
}

fn remove_old_manifests(root: &Path) {
    for file in [".vise-manage-manifest.json", ".vise-stage-manifest.json"] {
        let path = root.join(file);
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
}

fn backup_dir_for(base: &Path, kind: &str) -> PathBuf {
    let stem = format!("{kind}-{}", now());
    let mut candidate = base.join("mod-backups").join(&stem);
    let mut suffix = 1u32;
    while candidate.exists() {
        candidate = base.join("mod-backups").join(format!("{stem}-{suffix}"));
        suffix += 1;
    }
    candidate
}

struct PlannedWrite {
    rel: String,
    dest: PathBuf,
    source: PathBuf,
    hash: String,
    existed: bool,
    created: bool,
}

pub fn install_latest(config: &Config, base: &Path, repair: bool) -> Result<ViseInstallResult> {
    let root = mods::runner(config)?.to_owned();
    let previous = read_manifest(&root);
    let already_installed = root.join("vise_core.dll").is_file();
    let client = client()?;
    let (version, bundle_url, checksums_url) = fetch_release(&client)?;
    let checksums_bytes = download(&client, &checksums_url, MAX_CHECKSUMS, "VISE checksums")?;
    let external = parse_checksums(&String::from_utf8_lossy(&checksums_bytes))?;
    let bundle_name = format!("VISE-Runner-Bundle-{version}-windows-x64.zip");
    let expected_zip = external
        .get(&bundle_name)
        .with_context(|| format!("VISE release checksums do not list {bundle_name}"))?;
    let zip_bytes = download(&client, &bundle_url, MAX_BUNDLE, &bundle_name)?;
    let actual_zip = sha256_bytes(&zip_bytes);
    ensure!(
        actual_zip.eq_ignore_ascii_case(expected_zip),
        "VISE bundle SHA-256 mismatch"
    );
    let bundle = extract_bundle(&zip_bytes, &version)?;
    let result = install_bundle(&root, base, &bundle, previous.as_ref())?;
    let action = if repair && already_installed {
        "repaired"
    } else if already_installed {
        "updated"
    } else {
        "installed"
    };
    Ok(ViseInstallResult {
        action: action.into(),
        version,
        ..result
    })
}

fn proxy_destination(root: &Path) -> Result<&'static str> {
    let mut found = None;
    for name in [PROXY, PROXY_OFF, PROXY_DISABLED] {
        if mods::metadata(&root.join(name))?.is_some() {
            ensure!(
                found.is_none(),
                "Multiple xinput1_4 proxies are present. Resolve the conflict first."
            );
            found = Some(name);
        }
    }
    Ok(found.unwrap_or(PROXY))
}

fn unique_sidecar(root: &Path, base_name: &str) -> Result<String> {
    for suffix in 0..1000 {
        let name = if suffix == 0 {
            base_name.to_owned()
        } else {
            format!("{base_name}-{}", suffix + 1)
        };
        let path = root.join(&name);
        if mods::metadata(&path)?.is_none() {
            return Ok(name);
        }
    }
    bail!("Too many existing VISE backup files")
}

fn install_bundle(
    root: &Path,
    base: &Path,
    bundle: &Bundle,
    previous: Option<&InstallManifest>,
) -> Result<ViseInstallResult> {
    mods::check_dir(root)?;
    let proxy_file = proxy_destination(root)?;
    let preserved: Vec<String> = bundle
        .manifest
        .preserved_user_files
        .iter()
        .map(|path| path.replace('\\', "/"))
        .collect();
    let bundled_plugins: HashSet<String> = bundle
        .manifest
        .bundled_plugins
        .iter()
        .map(|path| path.replace('\\', "/").to_ascii_lowercase())
        .collect();
    let mut previous_hashes: HashMap<String, String> = read_old_manifest_hashes(root);
    if let Some(manifest) = previous {
        for (key, hash) in &manifest.file_hashes {
            previous_hashes.insert(key.to_ascii_lowercase(), hash.to_ascii_lowercase());
        }
    }
    let previous_created: HashSet<String> = previous
        .map(|manifest| {
            manifest
                .created_files
                .iter()
                .map(|k| k.to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();

    let mut writes = Vec::new();
    let mut unchanged = 0usize;
    let mut preserved_count = 0usize;
    let mut warnings = Vec::new();
    let mut manifest = InstallManifest {
        schema: MANIFEST_SCHEMA.into(),
        version: bundle.version.clone(),
        proxy_file: proxy_file.into(),
        proxy_backup: previous
            .and_then(|manifest| manifest.proxy_backup.clone())
            .or_else(|| root.join(PROXY_BAK).is_file().then(|| PROXY_BAK.to_owned())),
        installed_by: "bootleg".into(),
        ..InstallManifest::default()
    };

    let mut files: Vec<(&String, &String)> = bundle
        .checksums
        .iter()
        .filter(|(rel, _)| {
            let lower = rel.to_ascii_lowercase();
            !matches!(
                lower.as_str(),
                "sha256sums.txt" | "install-vise.cmd" | "install-vise.sh"
            )
        })
        .collect();
    files.sort_by(|a, b| a.0.cmp(b.0));

    for (rel, hash) in files {
        let actual_rel = if rel.eq_ignore_ascii_case(PROXY) {
            proxy_file
        } else {
            rel.as_str()
        };
        let dest = join_safe(root, actual_rel)?;
        let source = join_safe(&bundle.root, rel)?;
        let existing = mods::metadata(&dest)?;
        let is_preserved = is_preserved(rel, &preserved);
        let in_mods = between(rel, "mods");
        let in_scripts = between(rel, "scripts");
        let in_plugins = between(rel, "plugins");
        let shadow_user = in_mods || in_scripts || is_preserved;
        if let Some(meta) = &existing {
            ensure!(meta.is_file(), "{} is not a regular file", dest.display());
            let old_hash = sha256_file(&dest)?;
            if old_hash.eq_ignore_ascii_case(hash) {
                unchanged += 1;
                if !is_preserved || previous_created.contains(&rel.to_ascii_lowercase()) {
                    manifest.installed_files.push(actual_rel.to_owned());
                    manifest.file_hashes.insert(actual_rel.to_owned(), hash.to_ascii_lowercase());
                }
                if previous_created.contains(&rel.to_ascii_lowercase()) {
                    manifest.created_files.push(actual_rel.to_owned());
                }
                continue;
            }
            // Runtime files and bundled plugins are replaced; user content and
            // unmodified-looking scripts are preserved.
            let previously_owned = previous_hashes
                .get(&rel.to_ascii_lowercase())
                .is_some_and(|old| old.eq_ignore_ascii_case(&old_hash));
            if is_preserved || (shadow_user && (in_mods || !previously_owned)) {
                preserved_count += 1;
                if in_scripts && !in_mods {
                    warnings.push(format!("Kept existing script {rel}"));
                }
                continue;
            }
            if rel.eq_ignore_ascii_case(PROXY)
                || (in_plugins && bundled_plugins.contains(&rel.to_ascii_lowercase()))
                || rel.eq_ignore_ascii_case("vise_core.dll")
            {
                let bytes = fs::read(&dest)?;
                if rel.eq_ignore_ascii_case(PROXY) && !is_vise_proxy(&bytes) {
                    let name = unique_sidecar(root, PROXY_BAK)?;
                    fs::copy(&dest, root.join(&name))?;
                    warnings.push(format!(
                        "Existing {PROXY} was not a VISE proxy. Backed it up to {name}."
                    ));
                    manifest.proxy_backup = Some(name);
                }
            }
            writes.push(PlannedWrite {
                rel: actual_rel.to_owned(),
                dest,
                source,
                hash: hash.to_ascii_lowercase(),
                existed: true,
                created: previous_created.contains(&rel.to_ascii_lowercase()),
            });
        } else {
            writes.push(PlannedWrite {
                rel: actual_rel.to_owned(),
                dest,
                source,
                hash: hash.to_ascii_lowercase(),
                existed: false,
                created: true,
            });
        }
    }

    // Commit writes with rollback on failure.
    let backup_root = if writes.iter().any(|w| w.existed) {
        let dir = backup_dir_for(base, "vise-install");
        Some(dir)
    } else {
        None
    };
    let mut completed: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut backup_dir_used: Option<PathBuf> = None;
    let write_result = (|| -> Result<()> {
        for write in &writes {
            ensure!(
                mods::metadata(&write.dest)?.is_none_or(|meta| meta.is_file()),
                "{} is not a regular file",
                write.dest.display()
            );
            if let Some(parent) = write.dest.parent() {
                mods::create_dir(parent)?;
            }
            let backup_copy = if write.existed {
                let backup_root = backup_root.as_ref().unwrap();
                let backup = backup_root.join(&write.rel);
                if let Some(parent) = backup.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&write.dest, &backup)?;
                backup_dir_used = Some(backup_root.clone());
                Some(backup)
            } else {
                None
            };
            let bytes = fs::read(&write.source).with_context(|| format!("Reading {}", write.source.display()))?;
            let mut temp = tempfile::NamedTempFile::new_in(write.dest.parent().unwrap())?;
            temp.write_all(&bytes)?;
            temp.as_file().sync_all()?;
            if write.dest.exists() {
                fs::remove_file(&write.dest)
                    .with_context(|| format!("Replacing {}", write.dest.display()))?;
            }
            temp.persist(&write.dest)
                .with_context(|| format!("Installing {}", write.dest.display()))?;
            completed.push((write.dest.clone(), backup_copy));
            if write.existed || write.created {
                manifest.installed_files.push(write.rel.clone());
                manifest.file_hashes.insert(write.rel.clone(), write.hash.clone());
            }
            if write.created {
                manifest.created_files.push(write.rel.clone());
            }
        }
        manifest.installed_files.sort();
        manifest.installed_files.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        manifest.created_files.sort();
        manifest.created_files.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        if !manifest.proxy_file.eq_ignore_ascii_case(PROXY) {
            manifest.installed_files.push(PROXY.to_owned());
        }
        let mut bytes = serde_json::to_vec_pretty(&manifest)?;
        bytes.push(b'\n');
        settings::atomic_write(&root.join(MANIFEST_FILE), &bytes)?;
        remove_old_manifests(root);
        Ok(())
    })();
    if let Err(error) = write_result {
        for (dest, backup) in completed.into_iter().rev() {
            let _ = fs::remove_file(&dest);
            if let Some(backup) = backup {
                let _ = fs::copy(backup, &dest);
            }
        }
        return Err(error);
    }
    let _ = &previous_created;
    Ok(ViseInstallResult {
        action: String::new(),
        version: bundle.version.clone(),
        written: writes.len(),
        unchanged,
        preserved: preserved_count,
        removed: 0,
        kept: 0,
        backup_dir: backup_dir_used,
        warnings,
    })
}

pub fn uninstall(config: &Config, _base: &Path) -> Result<ViseInstallResult> {
    let root = mods::runner(config)?.to_owned();
    let manifest = read_manifest(&root).context(
        "VISE was not installed by BOOTLEG's manager. Remove it with the official VISE uninstaller.",
    )?;
    let preserved: HashSet<String> = ["vise.ini", "plugins/vise-menu-settings.json", "plugins/vise-mnk.ini"]
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let created: HashSet<String> = manifest
        .created_files
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let mut warnings = Vec::new();
    let mut removed = 0usize;
    let mut kept = 0usize;
    let mut removed_proxy = false;
    let mut dirs: HashSet<PathBuf> = HashSet::new();

    for rel in &manifest.installed_files {
        if rel.eq_ignore_ascii_case(PROXY) && !manifest.proxy_file.is_empty() && !manifest.proxy_file.eq_ignore_ascii_case(PROXY) {
            continue;
        }
        let actual = if rel.eq_ignore_ascii_case(PROXY) && !manifest.proxy_file.is_empty() {
            manifest.proxy_file.as_str()
        } else {
            rel.as_str()
        };
        let Ok(dest) = join_safe(&root, actual) else {
            warnings.push(format!("Skipped unsafe manifest path {actual}"));
            continue;
        };
        if between(actual, "mods") || actual.to_ascii_lowercase().starts_with("scripts/.data/") {
            continue;
        }
        let Some(meta) = mods::metadata(&dest)? else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(expected) = manifest
            .file_hashes
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(actual))
            .map(|(_, v)| v.clone())
        else {
            kept += 1;
            warnings.push(format!("Kept {actual}: the install manifest has no hash for it."));
            continue;
        };
        let current = sha256_file(&dest)?;
        if !current.eq_ignore_ascii_case(&expected) {
            kept += 1;
            warnings.push(format!("Kept modified file {actual}"));
            continue;
        }
        let lower = actual.to_ascii_lowercase();
        if preserved.contains(&lower) && !created.contains(&lower) {
            kept += 1;
            continue;
        }
        if let Some(parent) = dest.parent() {
            let mut cursor = parent.to_owned();
            while cursor != root && cursor.starts_with(&root) {
                dirs.insert(cursor.clone());
                cursor = match cursor.parent() {
                    Some(parent) => parent.to_owned(),
                    None => break,
                };
            }
        }
        fs::remove_file(&dest).with_context(|| format!("Removing {}", dest.display()))?;
        if actual.eq_ignore_ascii_case(&manifest.proxy_file) || actual.eq_ignore_ascii_case(PROXY) {
            removed_proxy = true;
        }
        removed += 1;
    }

    // Remove the manifest itself before restoring any pre-VISE proxy backup.
    let manifest_path = root.join(MANIFEST_FILE);
    if manifest_path.is_file() {
        fs::remove_file(&manifest_path)?;
    }
    remove_old_manifests(&root);
    if let Some(backup_name) = &manifest.proxy_backup {
        let backup = root.join(backup_name);
        if backup.is_file() {
            let live = root.join(PROXY);
            let live_is_foreign = live.is_file()
                && !is_vise_proxy(&fs::read(&live).unwrap_or_default());
            if removed_proxy || !live.exists() || !live_is_foreign {
                if live.is_file() {
                    let _ = fs::remove_file(&live);
                }
                fs::rename(&backup, &live).with_context(|| {
                    format!("Restoring pre-VISE proxy from {backup_name}")
                })?;
                warnings.push(format!("Restored the previous {PROXY} from {backup_name}."));
            } else {
                warnings.push(format!(
                    "Kept {PROXY} because it changed after VISE was installed; backup remains at {backup_name}."
                ));
            }
        }
    }

    // Prune only empty subdirectories inside VISE content folders.
    let mut sorted_dirs: Vec<PathBuf> = dirs.into_iter().collect();
    sorted_dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for dir in sorted_dirs {
        if dir != root && dir.exists() && fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_none()) {
            let _ = fs::remove_dir(&dir);
        }
    }
    let _ = removed_proxy;
    Ok(ViseInstallResult {
        action: "uninstalled".into(),
        version: manifest.version,
        written: 0,
        unchanged: 0,
        preserved: 0,
        removed,
        kept,
        backup_dir: None,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_bundle(root: &Path, version: &str) -> Result<()> {
        let files: &[(&str, &[u8])] = &[
            ("xinput1_4.dll", b"MZ...vise_core_bootstrap\0VISEXINPUT"),
            ("vise_core.dll", b"core"),
            ("vise.ini", b"[vise]\n"),
            ("plugins/vise-menu.asi", b"menu"),
            ("scripts/one.luau", b"one"),
            ("scripts/lib/helper.luau", b"helper"),
            ("mods/README.txt", b"readme"),
        ];
        let mut checksums = String::new();
        for (rel, bytes) in files {
            let dest = join_safe(root, rel)?;
            fs::create_dir_all(dest.parent().unwrap())?;
            fs::write(&dest, bytes)?;
            checksums.push_str(&format!("{}  {}\n", sha256_bytes(bytes), rel));
        }
        let proxy = &files[0].1;
        let manifest = serde_json::json!({
            "schema": "vise.bundle_manifest.v1",
            "version": version,
            "platform": "windows-x64",
            "target_build": "1.0.2.1",
            "abi": "1.1",
            "entry_proxy": PROXY,
            "core_library": "vise_core.dll",
            "bundled_plugins": ["plugins/vise-menu.asi"],
            "preserved_user_files": ["vise.ini"]
        });
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
        fs::write(root.join("vise-bundle.json"), &manifest_bytes)?;
        checksums.push_str(&format!("{}  vise-bundle.json\n", sha256_bytes(&manifest_bytes)));
        fs::write(root.join("SHA256SUMS.txt"), checksums)?;
        let _ = proxy;
        Ok(())
    }

    fn test_bundle(version: &str) -> Result<(tempfile::TempDir, Vec<u8>)> {
        test_bundle_with(version, |_| Ok(()))
    }

    fn test_bundle_with(
        version: &str,
        mutate: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<(tempfile::TempDir, Vec<u8>)> {
        let temp = tempfile::tempdir()?;
        let top_name = format!("VISE-Runner-Bundle-{version}-windows-x64");
        let top = temp.path().join(&top_name);
        fs::create_dir(&top)?;
        fake_bundle(&top, version)?;
        mutate(&top)?;
        let zip_path = temp.path().join("bundle.zip");
        let file = fs::File::create(&zip_path)?;
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for path in walk_files(&top)? {
            let rel = format!("{top_name}/{}", relative_slash(&top, &path)?);
            writer.start_file(rel, options)?;
            writer.write_all(&fs::read(&path)?)?;
        }
        writer.finish()?;
        Ok((temp, fs::read(zip_path)?))
    }

    #[test]
    fn bundle_version_names_must_match_windows_runner_pattern() {
        assert_eq!(
            bundle_version_from_asset("VISE-Runner-Bundle-0.6.2-windows-x64.zip").as_deref(),
            Some("0.6.2")
        );
        assert!(bundle_version_from_asset("VISE-Developer-SDK-0.6.2-windows-x64.zip").is_none());
        assert!(bundle_version_from_asset("VISE-Runner-Bundle-0.6.2-linux-x64.tar.gz").is_none());
    }

    #[test]
    fn verified_bundle_extracts_and_rejects_tampering() -> Result<()> {
        let (_temp, zip) = test_bundle("0.6.2")?;
        let bundle = extract_bundle(&zip, "0.6.2")?;
        assert_eq!(bundle.version, "0.6.2");
        assert!(bundle.root.join("vise_core.dll").is_file());
        assert!(extract_bundle(&zip, "0.6.3").is_err());
        let (_temp2, tampered) = test_bundle_with("0.6.2", |top| {
            fs::write(top.join("scripts/lib/helper.luau"), b"tampered")?;
            Ok(())
        })?;
        assert!(extract_bundle(&tampered, "0.6.2").is_err());
        Ok(())
    }

    #[test]
    fn install_update_preserves_user_files_and_uninstall_removes_only_owned_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let base = temp.path().join("launcher");
        let runner = temp.path().join("runner");
        let game = temp.path().join("game");
        for dir in [&base, &runner, &game] {
            fs::create_dir_all(dir)?;
        }
        let mut config = Config::default();
        config.paths.bootleg_exe = runner.join("bootleg.exe");
        config.paths.game_dir = game;
        fs::write(&config.paths.bootleg_exe, [])?;
        // Pre-existing foreign proxy and user content.
        fs::write(runner.join(PROXY), b"MZ foreign xinput1_4")?;
        fs::create_dir_all(runner.join("scripts"))?;
        fs::write(runner.join("scripts/one.luau"), b"my own script")?;
        fs::write(runner.join("scripts/user.luau"), b"user")?;
        fs::create_dir_all(runner.join("plugins"))?;
        fs::write(runner.join("plugins/custom.asi"), b"third party")?;

        let (_src1, zip1) = test_bundle("0.6.2")?;
        let b1 = extract_bundle(&zip1, "0.6.2")?;
        let first = install_bundle(&runner, &base, &b1, None)?;
        assert_eq!(first.written, 7);
        assert_eq!(first.preserved, 1);
        assert!(runner.join("xinput1_4.dll.pre-vise.bak").is_file());
        assert_eq!(fs::read(runner.join("scripts/one.luau"))?, b"my own script");
        assert_eq!(fs::read(runner.join("plugins/custom.asi"))?, b"third party");
        assert_eq!(fs::read(runner.join("plugins/vise-menu.asi"))?, b"menu");
        assert!(local_info(&config).managed);
        assert!(read_manifest(&runner).unwrap().proxy_backup.is_some());

        // Change user config and update to a new version: config preserved, owned files replaced.
        fs::write(runner.join("vise.ini"), b"[vise]\ncustom=1\n")?;
        let (_src2, zip2) = test_bundle("0.6.3")?;
        let b2 = extract_bundle(&zip2, "0.6.3")?;
        let previous = read_manifest(&runner);
        let second = install_bundle(&runner, &base, &b2, previous.as_ref())?;
        assert!(second.written >= 1);
        assert_eq!(fs::read(runner.join("vise.ini"))?, b"[vise]\ncustom=1\n");
        assert_eq!(read_manifest(&runner).unwrap().version, "0.6.3");

        // Uninstall keeps user content and modified config, removes unmodified bundled files.
        let result = uninstall(&config, &base)?;
        assert!(result.removed >= 5, "{result:?}");
        assert!(!runner.join("vise_core.dll").exists());
        assert!(!runner.join(".vise-install-manifest.json").exists());
        assert_eq!(fs::read(runner.join("vise.ini"))?, b"[vise]\ncustom=1\n");
        assert_eq!(fs::read(runner.join("scripts/user.luau"))?, b"user");
        assert_eq!(fs::read(runner.join("plugins/custom.asi"))?, b"third party");
        // The pre-existing foreign proxy is restored.
        assert_eq!(fs::read(runner.join(PROXY))?, b"MZ foreign xinput1_4");
        Ok(())
    }

    #[test]
    #[ignore]
    fn real_latest_vise_release_installs_and_uninstalls() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let base = temp.path().join("launcher");
        let runner = temp.path().join("runner");
        let game = temp.path().join("game");
        for dir in [&base, &runner, &game] {
            fs::create_dir_all(dir)?;
        }
        let mut config = Config::default();
        config.paths.bootleg_exe = runner.join("bootleg.exe");
        config.paths.game_dir = game;
        fs::write(&config.paths.bootleg_exe, [])?;
        let installed = install_latest(&config, &base, false)?;
        assert_eq!(installed.action, "installed");
        assert!(installed.version.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())));
        let info = local_info(&config);
        assert!(info.installed && info.managed && info.version.as_deref() == Some(installed.version.as_str()));
        let state = mods::list(&config);
        assert!(state.vise.is_some_and(|vise| vise.can_toggle), "{:?}", state.warnings);
        let repaired = install_latest(&config, &base, true)?;
        assert_eq!(repaired.action, "repaired");
        let uninstalled = uninstall(&config, &base)?;
        assert!(uninstalled.removed > 50, "{uninstalled:?}");
        assert!(!runner.join("vise_core.dll").exists());
        Ok(())
    }

    #[test]
    #[ignore]
    fn real_vise_bundle_fixture_verifies_and_installs() -> Result<()> {
        let Ok(zip_path) = std::env::var("BOOTLEG_TEST_VISE_ZIP") else {
            return Ok(());
        };
        let version = std::env::var("BOOTLEG_TEST_VISE_VERSION").unwrap_or_else(|_| "0.6.2".into());
        let zip = fs::read(zip_path)?;
        let bundle = extract_bundle(&zip, &version)?;
        let temp = tempfile::tempdir()?;
        let base = temp.path().join("launcher");
        let runner = temp.path().join("runner");
        let game = temp.path().join("game");
        for dir in [&base, &runner, &game] {
            fs::create_dir_all(dir)?;
        }
        let mut config = Config::default();
        config.paths.bootleg_exe = runner.join("bootleg.exe");
        config.paths.game_dir = game;
        fs::write(&config.paths.bootleg_exe, [])?;
        fs::write(runner.join(PROXY), b"MZ foreign xinput1_4")?;
        let result = install_bundle(&runner, &base, &bundle, None)?;
        assert!(result.written > 50, "{result:?}");
        assert!(runner.join("xinput1_4.dll.pre-vise.bak").is_file());
        let info = local_info(&config);
        assert!(info.installed && info.managed && info.version.as_deref() == Some(version.as_str()));
        // The installed proxy must pass the launcher's own verification.
        let state = mods::list(&config);
        assert!(state.vise.is_some_and(|vise| vise.can_toggle), "{:?}", state.warnings);
        let uninstalled = uninstall(&config, &base)?;
        assert!(uninstalled.removed > 50);
        assert_eq!(fs::read(runner.join(PROXY))?, b"MZ foreign xinput1_4");
        Ok(())
    }

    #[test]
    fn install_keeps_vise_disabled_when_proxy_is_parked() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let base = temp.path().join("launcher");
        let runner = temp.path().join("runner");
        let game = temp.path().join("game");
        for dir in [&base, &runner, &game] {
            fs::create_dir_all(dir)?;
        }
        let mut config = Config::default();
        config.paths.bootleg_exe = runner.join("bootleg.exe");
        config.paths.game_dir = game;
        fs::write(&config.paths.bootleg_exe, [])?;
        fs::write(runner.join(PROXY_OFF), b"old")?;
        let (_src, zip) = test_bundle("0.6.2")?;
        let bundle = extract_bundle(&zip, "0.6.2")?;
        install_bundle(&runner, &base, &bundle, None)?;
        assert!(!runner.join(PROXY).exists());
        assert!(runner.join(PROXY_OFF).is_file());
        assert!(local_info(&config).proxy_disabled);
        Ok(())
    }
}
