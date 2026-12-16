import { icons } from '../components/icons'
import { t } from '../i18n'
import { esc, renderSwitch } from '../components/controls'

type ModFile = { name: string; enabled: boolean; conflict: boolean }
type NativeMod = ModFile & { path: string; folder: string; shadowed: boolean; viaViceHook: boolean }
type Vise = {
  enabled: boolean; canToggle: boolean; pluginsDir: string; scriptsDir: string
  watch: boolean; plugins: ModFile[]; scripts: ModFile[]
}
export type ModHealthIssue = { severity: string; text: string }
export type ModLog = { name: string; path: string; lines: string[]; errorLines: number }
export type ModSetSummary = {
  name: string; created: number; disableNativeMods: boolean; viseEnabled: boolean | null
  native: number; plugins: number; scripts: number
}
export type LaunchGuard = {
  running: boolean; safeMode: boolean; autoSafe: boolean; consecutiveFailures: number
  lastExitOk: boolean | null; lastExitCode: number | null
  lastStarted: number | null; lastFinished: number | null
}
export type ViseInstallInfo = {
  installed: boolean; version: string | null; targetBuild: string | null
  managed: boolean; proxyDisabled: boolean; backupPresent: boolean
}
export type ModInstallEntry = {
  path: string; destination: string; group: string; action: string; reason: string; size: number
}
export type ModInstallPreview = {
  source: string; sourceKind: string; entries: ModInstallEntry[]
  installCount: number; replaceCount: number; skippedCount: number; warnings: string[]
}
export interface ModList {
  folders: { path: string; exists: boolean; default: boolean; fromEnv: boolean }[]
  mods: NativeMod[]
  noMods: boolean
  warnings: string[]
  vise: Vise | null
  viseInstall?: ViseInstallInfo
  health?: { issues: ModHealthIssue[] }
  logs?: ModLog[]
  modSets?: ModSetSummary[]
  guard?: LaunchGuard
}

export interface ModsOptions {
  conveniences?: boolean
  preview?: ModInstallPreview
}

// Each row is bound to the exact file shown. A rescan or reordering never
// retargets a click to another file at the same position.
export type ModChange =
  | { kind: 'native' | 'vise' }
  | { kind: 'file'; path: string }
  | { kind: 'plugin' | 'script'; name: string }

export function renderMods(list: ModList | undefined, extra: string, nativeOff: boolean, busy: boolean, options: ModsOptions = {}) {
  const refresh = `<button class="btn sm" id="mods-refresh" data-action="mods-refresh">${icons.refresh}${esc(t('Refresh'))}</button>`
  if (!list) return `<div class="mod-head">${refresh}</div>`
  const conveniences = !!options.conveniences
  function folder(kind: string, path: string, title: string) {
    return `<div class="mod-folder">
      <div><strong>${esc(title)}</strong><bdi class="mod-path" dir="ltr">${esc(path)}</bdi></div>
      <button class="btn sm" data-action="mods-open" data-folder="${kind}" id="mods-open-${kind}">${icons.folder}${esc(t('Open folder'))}</button>
    </div>`
  }
  function row(label: string, change: ModChange, checked: boolean, note = '', locked = false) {
    const key = encodeURIComponent(JSON.stringify(change))
    return `<label class="mod-row"><span><bdi>${esc(label)}</bdi>${note ? `<small>${esc(note)}</small>` : ''}</span>
      ${renderSwitch('mod', key, label, checked, busy || locked)}</label>`
  }
  const disabled = nativeOff || list.noMods
  const paused = t('Inactive')
  const conflict = t('File conflict')
  const native = list.folders.map(dir => {
    const kind = dir.default ? 'default' : 'extra'
    const title = dir.fromEnv ? 'BOOTLEG_MODS_DIR' : dir.default ? t('Mods folder') : t('Extra mods folder')
    const files = list.mods.filter(file => file.folder === dir.path)
    return folder(kind, dir.path, title) + files.map(file => {
      const note = file.conflict ? conflict : file.shadowed ? t('Duplicate name') : disabled ? paused : file.viaViceHook ? 'ViceHook' : ''
      return row(file.name, { kind: 'file', path: file.path }, file.enabled, note, file.conflict)
    }).join('')
  }).join('')
  const vise = list.vise
  function group(kind: 'plugin' | 'script', path: string, files: ModFile[]) {
    const title = kind === 'plugin' ? t('Plugins') : t('Scripts')
    const inactive = !vise?.enabled || (kind === 'script' &&
      !vise.plugins.some(file => file.enabled && file.name.toLowerCase() === 'vise-luau.asi'))
    return folder(kind + 's', path, title) + files.map(file =>
      row(file.name, { kind, name: file.name }, file.enabled, file.conflict ? conflict : inactive ? paused : '', file.conflict),
    ).join('')
  }
  const visePanel = vise ? `
    <section class="card">
      ${row('VISE', { kind: 'vise' }, vise.enabled, vise.canToggle ? '' : t('Check the VISE installation.'), !vise.canToggle)}
      ${group('plugin', vise.pluginsDir, vise.plugins)}
      ${group('script', vise.scriptsDir, vise.scripts)}
      ${vise.scripts.length ? `<p class="setting-desc">${esc(t('Scripts require vise-luau.asi.'))} ${vise.watch ? '' : esc(t('Live reload is off.'))}</p>` : ''}
    </section>` : ''

  const conveniencesSwitch = `<label class="mod-row"><span><bdi>${esc(t('Advanced mod conveniences'))}</bdi>
    <small>${esc(t('Optional VISE manager, local mod import, mod sets and diagnostics. Off by default; nothing installs or changes without asking.'))}</small></span>
    <span class="switch"><input type="checkbox" role="switch" id="mods-conveniences" data-mod-conveniences="1"
      aria-label="${esc(t('Advanced mod conveniences'))}"${conveniences ? ' checked' : ''}${busy ? ' disabled' : ''}>
      <span class="switch-track" aria-hidden="true"></span></span></label>`

  const guard = list.guard
  const guardNote = guard && guard.consecutiveFailures > 0 && guard.lastExitOk === false
    ? `<p class="callout" role="status">${esc(t('The last launch did not exit cleanly. Safe Mode starts without mods for one launch and leaves your files unchanged.'))}</p>`
    : ''
  const safeModeCard = `<section class="card">
    <div class="mod-head"><div><strong>${esc(t('Safe Mode'))}</strong>
      <p class="setting-desc">${esc(t('Starts the game with native mods and VISE temporarily disabled for this launch. Files and settings are left unchanged.'))}</p></div>
      <button class="btn sm" id="mods-safe-mode" data-action="mods-safe-mode"${busy ? ' disabled' : ''}>${icons.play}${esc(t('Play in Safe Mode'))}</button>
    </div>${guardNote}
  </section>`

  const install = list.viseInstall
  const viseManager = !conveniences ? '' : `<section class="card">
    <div class="mod-head"><div><strong>${esc(t('VISE manager'))}</strong>
      <p class="setting-desc">${esc(t('Downloads the latest VISE runner bundle from letilav0/VISE, verifies SHA-256 checksums, and preserves your configs, plugins, scripts and mods. Offline actions are never required until you click.'))}</p></div></div>
    <p class="setting-desc">${install?.installed
      ? esc(install.version
        ? t('VISE {0} is installed next to bootleg.exe.', install.version)
        : t('VISE is installed next to bootleg.exe.'))
      : esc(t('VISE is not installed next to bootleg.exe.'))}
      ${install?.installed && !install.managed ? ` ${esc(t('This copy was not installed by BOOTLEG; use its own uninstaller if needed.'))}` : ''}
      ${install?.proxyDisabled ? ` ${esc(t('VISE is currently disabled and updates keep it disabled.'))}` : ''}
      ${install?.backupPresent ? ` ${esc(t('A pre-VISE xinput1_4.dll backup is present.'))}` : ''}</p>
    <div class="mod-buttons">
      ${install?.installed
        ? `<button class="btn sm" data-action="vise-install" data-repair="false"${busy ? ' disabled' : ''}>${icons.download}${esc(t('Update VISE'))}</button>
           <button class="btn sm" data-action="vise-install" data-repair="true"${busy ? ' disabled' : ''}>${esc(t('Repair VISE'))}</button>`
        : `<button class="btn sm" data-action="vise-install" data-repair="false"${busy ? ' disabled' : ''}>${icons.download}${esc(t('Install VISE'))}</button>`}
      ${install?.managed ? `<button class="btn sm" data-action="vise-uninstall"${busy ? ' disabled' : ''}>${esc(t('Uninstall VISE'))}</button>` : ''}
    </div>
  </section>`

  const preview = options.preview
  const shownEntries = preview?.entries.filter(entry => entry.action !== 'skip') ?? []
  const previewLimit = 120
  const previewRows = shownEntries.slice(0, previewLimit).map(entry => {
    const actionLabel = entry.action === 'install' ? t('Install')
      : entry.action === 'replace' ? t('Replace (backed up)')
        : entry.action === 'same' ? t('Already identical')
          : entry.action === 'blocked' ? t('Blocked')
            : t('Skipped')
    const destination = entry.action === 'blocked' ? entry.reason : entry.destination
    return `<div class="mod-preview-row"><span><bdi class="mod-path" dir="ltr">${esc(entry.path)}</bdi>
      <small><bdi class="mod-path" dir="ltr">${esc(destination)}</bdi>${entry.action !== 'blocked' && entry.reason ? ` — ${esc(entry.reason)}` : ''}</small></span>
      <span class="mod-badge mod-badge-${esc(entry.action)}">${esc(actionLabel)}</span></div>`
  }).join('')
  const previewPanel = !conveniences ? '' : `<section class="card">
    <div class="mod-head"><div><strong>${esc(t('Install mods from a ZIP or folder'))}</strong>
      <p class="setting-desc">${esc(t('Preview every destination before writing. Existing files are backed up in mod-backups, path traversal is rejected, and nothing is ever run automatically.'))}</p></div>
      <div class="mod-buttons">
        <button class="btn sm" data-action="mods-pick-install" data-source="archive"${busy ? ' disabled' : ''}>${icons.upload}${esc(t('Choose ZIP'))}</button>
        <button class="btn sm" data-action="mods-pick-install" data-source="folder"${busy ? ' disabled' : ''}>${esc(t('Choose folder'))}</button>
      </div>
    </div>
    ${preview ? `<div class="mod-preview">
      <p class="setting-desc"><bdi class="mod-path" dir="ltr">${esc(preview.source)}</bdi></p>
      <p class="setting-desc">${esc(t('{0} new, {1} replaced, {2} skipped or blocked.', preview.installCount, preview.replaceCount, preview.skippedCount))}</p>
      <div class="mod-preview-list">${previewRows || `<p class="setting-desc">${esc(t('Nothing to install from this source.'))}</p>`}</div>
      ${shownEntries.length > previewLimit ? `<p class="setting-desc">${esc(t('Showing the first {0} of {1} items.', previewLimit, shownEntries.length))}</p>` : ''}
      ${preview.warnings.length ? `<details class="mod-warning"><summary>${esc(t('Review warnings'))}</summary>${preview.warnings.map(warning => `<bdi class="mod-path">${esc(warning)}</bdi>`).join('')}</details>` : ''}
      <div class="mod-buttons">
        <button class="btn sm primary" id="mods-confirm-install" data-action="mods-confirm-install"${busy || preview.installCount + preview.replaceCount === 0 ? ' disabled' : ''}>${esc(t('Install {0} files', preview.installCount + preview.replaceCount))}</button>
        <button class="btn sm" data-action="mods-cancel-install"${busy ? ' disabled' : ''}>${esc(t('Cancel'))}</button>
      </div>
    </div>` : ''}
  </section>`

  const modSets = list.modSets ?? []
  const modSetsPanel = !conveniences ? '' : `<section class="card">
    <div class="mod-head"><div><strong>${esc(t('Mod sets'))}</strong>
      <p class="setting-desc">${esc(t('Save which native mods, VISE plugins and scripts are enabled, then restore that setup later.'))}</p></div></div>
    <div class="mod-set-form">
      <input type="text" id="mod-set-name" class="mod-set-input" maxlength="64" placeholder="${esc(t('Mod set name'))}" aria-label="${esc(t('Mod set name'))}"${busy ? ' disabled' : ''}>
      <button class="btn sm" data-action="mod-set-save"${busy ? ' disabled' : ''}>${esc(t('Save current'))}</button>
    </div>
    ${modSets.length ? modSets.map(set => `<div class="mod-set-row">
      <div><strong><bdi>${esc(set.name)}</bdi></strong>
        <small class="mod-path">${esc(t('{0} native mods, {1} plugins, {2} scripts', set.native, set.plugins, set.scripts))}${set.disableNativeMods ? ` · ${esc(t('Native mods off'))}` : ''}${set.viseEnabled === false ? ` · ${esc(t('VISE off'))}` : ''}</small></div>
      <div class="mod-buttons">
        <button class="btn sm" data-action="mod-set-apply" data-name="${esc(set.name)}"${busy ? ' disabled' : ''}>${esc(t('Apply'))}</button>
        <button class="btn sm" data-action="mod-set-delete" data-name="${esc(set.name)}"${busy ? ' disabled' : ''}>${esc(t('Delete'))}</button>
      </div>
    </div>`).join('') : `<p class="setting-desc">${esc(t('No saved mod sets yet.'))}</p>`}
  </section>`

  const issues = list.health?.issues ?? []
  const logs = list.logs ?? []
  const healthPanel = !conveniences ? '' : `<section class="card">
    <div class="mod-head"><div><strong>${esc(t('Mod health & diagnostics'))}</strong>
      <p class="setting-desc">${esc(t('Read-only checks for duplicate loaders, missing script hosts, shadowed files and recent mod logs.'))}</p></div>
      <button class="btn sm" data-action="mods-copy-diagnostics"${busy ? ' disabled' : ''}>${icons.copy}${esc(t('Copy mod diagnostics'))}</button>
    </div>
    ${issues.length
      ? issues.map(issue => `<p class="mod-issue mod-issue-${esc(issue.severity)}"><span>${esc(issue.severity === 'warning' ? t('Warning') : t('Info'))}</span> <bdi>${esc(issue.text)}</bdi></p>`).join('')
      : `<p class="setting-desc">${esc(t('No mod conflicts or missing hosts found.'))}</p>`}
    ${logs.length ? logs.map(log => `<details class="mod-log">
      <summary><strong>${esc(log.name)}</strong> <span class="mod-path">${esc(t('{0} lines, {1} warnings/errors', log.lines.length, log.errorLines))}</span></summary>
      <bdi class="mod-path" dir="ltr">${esc(log.path)}</bdi>
      <pre>${esc(log.lines.length ? log.lines.join('\n') : t('No matching lines.'))}</pre>
    </details>`).join('') : `<p class="setting-desc">${esc(t('No mod logs found yet. Play with mods, then refresh.'))}</p>`}
  </section>`

  return `<div class="mods-page">
    <div class="mod-head"><p class="setting-desc">${esc(t('Only add mods you trust. Copy .dll or .asi files directly into the mods folder.'))}</p>${refresh}</div>
    ${busy ? `<p class="callout" role="status">${esc(t('Stop the current operation before changing mods.'))}</p>` : ''}
    ${list.warnings.length ? `<details class="mod-warning"><summary>${esc(t('Check your mod folders.'))}</summary>
      ${list.warnings.map(warning => `<bdi class="mod-path">${esc(warning)}</bdi>`).join('')}</details>` : ''}
    <section class="card">${conveniencesSwitch}</section>
    ${safeModeCard}
    <section class="card">
      ${row(t('Native mods'), { kind: 'native' }, !disabled, list.noMods ? 'BOOTLEG_NO_MODS=1' : '', list.noMods)}
      ${native || `<p class="setting-desc">${esc(t('Select the game folder and bootleg.exe.'))}</p>`}
      ${list.mods.length === 0 ? `<p class="setting-desc">${esc(t('No native mods found.'))}</p>` : ''}
      <div class="mod-head">
        <div><strong>${esc(t('Extra mods folder'))}</strong>
          <p class="setting-desc">${esc(t('Optional. Mods here load first.'))}</p>
          ${extra && !list.folders.some(f => f.path === extra) ? `<bdi class="mod-path" dir="ltr">${esc(extra)}</bdi>` : ''}
        </div>
        <div class="mod-buttons">
          ${extra ? `<button id="mods-clear" class="btn sm" data-action="mods-clear" ${busy ? 'disabled' : ''}>${esc(t('Clear'))}</button>` : ''}
          <button id="mods-browse" class="btn sm" data-action="mods-browse" ${busy ? 'disabled' : ''}>${esc(t('Browse'))}</button>
        </div>
      </div>
    </section>
    ${visePanel}
    ${viseManager}
    ${previewPanel}
    ${modSetsPanel}
    ${healthPanel}
    <div class="mod-head"><p class="setting-desc">${esc(t('Check the console for mods that failed to load.'))}</p>
      <button class="btn sm" data-tab="Console">${esc(t('Console'))}</button></div>
  </div>`
}
