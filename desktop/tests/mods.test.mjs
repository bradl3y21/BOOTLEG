import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { LAUNCHER_LANGUAGES, setLanguage, t } from '../src/i18n.ts'
import { needsMfgUnlocker, rtxGeneration, runtimePlan, vendor } from '../src/runtime/runtimePlan.ts'

registerHooks({
  resolve(specifier, context, next) {
    return next(/^\.{1,2}\//.test(specifier) && !/\.[a-z]+$/i.test(specifier) ? specifier + '.ts' : specifier, context)
  },
})
const { renderMods } = await import('../src/views/mods.ts')

function fixture() {
  return {
    folders: [{ path: 'mods', default: true }, { path: 'other', fromEnv: true }],
    mods: [
      { name: '<x>&.asi', enabled: true, path: 'mods/<x>&.asi', folder: 'mods', shadowed: true },
      { name: 'a.dll', enabled: true, path: 'other/a.dll', folder: 'other', conflict: true },
    ],
    warnings: ['<script>bad()</script>'],
    noMods: true,
    vise: { enabled: true, canToggle: false, pluginsDir: 'plugins', scriptsDir: 'scripts', watch: false,
      plugins: [{ name: 'vise-luau.asi', enabled: false }], scripts: [{ name: 'one.luau', enabled: true }] },
  }
}
const inputs = html => html.match(/<input[^>]*>/g) ?? []

test('Mods safely renders every language and keeps file actions tied to their original paths', async () => {
  globalThis.document = { documentElement: {} }
  for (const [language] of LAUNCHER_LANGUAGES.slice(1)) {
    await setLanguage(language)
    const html = renderMods(fixture(), 'other', false, false)
    assert.ok(html.includes(t('Native mods')))
    assert.ok(html.includes(t('Inactive')))
    assert.ok(html.includes(t('Live reload is off.')))
    assert.ok(html.includes('BOOTLEG_NO_MODS=1'))
    assert.doesNotMatch(html, /<x>|<script>/)
    assert.match(html, /&lt;x&gt;&amp;\.asi/)
    const switches = inputs(html)
    assert.equal(switches.length, 7)
    assert.deepEqual(switches.map(s => s.includes(' disabled')), [false, true, false, true, true, false, false])
    assert.ok(switches.some(s => s.includes('data-mod-conveniences')))
    const key = switches[2].match(/data-mod="([^"]+)"/)[1]
    assert.deepEqual(JSON.parse(decodeURIComponent(key)), { kind: 'file', path: 'mods/<x>&.asi' })
    assert.doesNotMatch(html, /<strong>VISE manager|<strong>Mod sets|<strong>Mod health|Choose ZIP|Save current/)
    const advanced = renderMods({ ...fixture(), viseInstall: { installed: false, version: null, targetBuild: null, managed: false, proxyDisabled: false, backupPresent: false }, health: { issues: [] }, logs: [], modSets: [] }, 'other', false, false, { conveniences: true })
    assert.match(advanced, /VISE manager/)
    assert.match(advanced, /Install mods from a ZIP or folder/)
    assert.match(advanced, /Mod sets/)
    assert.match(advanced, /Mod health &amp; diagnostics/)
    assert.match(advanced, /Install VISE/)
  }
  await setLanguage('en')
})

test('busy state prevents changes but leaves browsing and refresh available', () => {
  const list = fixture()
  const html = renderMods(list, 'other', false, true)
  assert.ok(inputs(html).every(input => input.includes(' disabled')))
  for (const kind of ['default', 'extra', 'plugins', 'scripts']) assert.ok(html.includes('id="mods-open-' + kind + '"'))
  assert.match(html, /data-action="mods-clear" disabled/)
  assert.match(html, /data-action="mods-browse" disabled/)
  assert.match(html, /data-action="mods-refresh">/)
  assert.match(renderMods({ ...list, vise: null, mods: [] }, '', false, false), /No native mods found/)
})

test('advanced conveniences render escaped previews, mod sets, health issues and logs', () => {
  const list = {
    ...fixture(),
    mods: [],
    warnings: [],
    vise: null,
    viseInstall: { installed: true, version: '0.6.2', targetBuild: '1.0.2.1', managed: true, proxyDisabled: false, backupPresent: true },
    health: { issues: [{ severity: 'warning', text: '<img src=x onerror=alert(1)>' }] },
    logs: [{ name: 'vise.log', path: 'C:/runner/vise.log', lines: ['<script>bad()</script>', 'plugin loaded'], errorLines: 1 }],
    modSets: [{ name: '" onmouseover="x', created: 1, disableNativeMods: false, viseEnabled: true, native: 2, plugins: 1, scripts: 3 }],
    guard: { running: false, safeMode: false, autoSafe: false, consecutiveFailures: 1, lastExitOk: false, lastExitCode: 1 },
  }
  const preview = {
    source: 'C:/mods/<x>.zip', sourceKind: 'archive',
    entries: [
      { path: '<b>.asi', destination: 'mods/<b>.asi', group: 'mods', action: 'replace', reason: 'Existing <file> is backed up.', size: 10 },
      { path: 'xinput1_4.dll', destination: '', group: 'blocked', action: 'blocked', reason: 'Loader file <blocked>.', size: 2 },
      { path: 'readme.md', destination: '', group: 'skip', action: 'skip', reason: 'Docs.', size: 1 },
    ],
    installCount: 0, replaceCount: 1, skippedCount: 2, warnings: ['<bad>'],
  }
  const html = renderMods(list, '', false, false, { conveniences: true, preview })
  assert.doesNotMatch(html, /<img|<script|<b>|<bad>|onmouseover="x"/)
  assert.match(html, /&lt;img src=x onerror=alert\(1\)&gt;/)
  assert.match(html, /&lt;script&gt;bad\(\)&lt;\/script&gt;/)
  assert.match(html, /Install 1 files/)
  assert.match(html, /Update VISE/)
  assert.match(html, /Repair VISE/)
  assert.match(html, /Uninstall VISE/)
  assert.match(html, /0\.6\.2/)
  assert.match(html, /Mod sets/)
  assert.match(html, /data-action="mod-set-apply" data-name="&quot; onmouseover=&quot;x"/)
  assert.match(html, /The last launch did not exit cleanly/)
  assert.match(renderMods(list, '', false, false, {}), /Safe Mode/)
})

const packages = ['agility', 'sdl', 'dlss', 'dlss-int8', 'dlss-rr', 'streamline', 'mfg', 'fsr', 'xess']
  .map(id => ({ id, status: 'Verified' }))
const settings = { upscaler: 'default', generator: 'default', generation: 'off', int8: false, rr: 'off', unlocker: false }
test('only recommend packages needed by the selected GPU and features', () => {
  const plan = (vendorId, overrides) => runtimePlan(packages, { vendorId }, { ...settings, ...overrides }).recommended.map(p => p.id)
  assert.deepEqual(plan(0x1002), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan(0x1002, { upscaler: 'dlss', generator: 'dlss', generation: '2x', unlocker: true }), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan(0x8086, { upscaler: 'xess' }), ['agility', 'sdl', 'xess'])
  assert.deepEqual(plan(0x10de, { upscaler: 'off' }), ['agility', 'sdl'])
  assert.deepEqual(plan(0x10de, { rr: 'on', int8: true, generation: '3x', unlocker: true }),
    ['agility', 'sdl', 'dlss', 'dlss-int8', 'dlss-rr', 'streamline', 'mfg'])
  assert.equal(vendor({ vendorId: 0x1002, gpu: 'NVIDIA' }), 'amd')
  assert.equal(vendor({ gpu: 'Intel Arc' }), 'intel')
  assert.equal(vendor(), 'unknown')
})

test('RTX 20/30/40 cards require the built-in MFG-Unlocker for DLSS frame generation', () => {
  const rtx = gpu => ({ vendorId: 0x10de, gpu })
  assert.equal(rtxGeneration(rtx('NVIDIA GeForce RTX 3060 Ti')), 30)
  assert.equal(rtxGeneration(rtx('NVIDIA GeForce RTX 3070 Ti')), 30)
  assert.equal(rtxGeneration(rtx('NVIDIA GeForce RTX 4070 SUPER')), 40)
  assert.equal(rtxGeneration(rtx('NVIDIA GeForce RTX 2060')), 20)
  assert.equal(rtxGeneration(rtx('NVIDIA GeForce RTX 5080')), 50)
  assert.equal(rtxGeneration({ vendorId: 0x10de, gpu: 'NVIDIA GeForce GTX 1660' }), null)
  assert.equal(rtxGeneration({ vendorId: 0x1002, gpu: 'NVIDIA GeForce RTX 3060' }), null)
  for (const model of ['RTX 2060', 'RTX 3050', 'RTX 3060 Ti', 'RTX 3080', 'RTX 4060', 'RTX 4090']) {
    assert.equal(needsMfgUnlocker(rtx('NVIDIA GeForce ' + model)), true, model)
  }
  assert.equal(needsMfgUnlocker(rtx('NVIDIA GeForce RTX 5080')), false)
  assert.equal(needsMfgUnlocker({ vendorId: 0x1002, gpu: 'Radeon RX 7800 XT' }), false)
  assert.deepEqual(
    runtimePlan(packages, rtx('NVIDIA GeForce RTX 3060 Ti'),
      { upscaler: 'dlss', generator: 'dlss', generation: '2x', int8: false, rr: 'off', unlocker: true }).recommended.map(p => p.id),
    ['agility', 'sdl', 'dlss', 'streamline', 'mfg'],
  )
})

test('neural rendering recommends the matching RTX generation runtime', () => {
  const withNr = ['agility', 'sdl', 'dlss', 'dlss-rr', 'dlss-int8', 'streamline', 'mfg', 'fsr', 'xess', 'dlss-nr', 'dlss-nr-compat']
    .map(id => ({ id, status: 'Verified' }))
  const plan = (gpu, neuralRendering, upscaler = 'dlss') =>
    runtimePlan(withNr, { vendorId: 0x10de, gpu }, {
      upscaler, generator: 'dlss', generation: 'off', int8: false, rr: 'off', unlocker: true, neuralRendering,
    }).recommended.map(p => p.id)
  assert.deepEqual(plan('NVIDIA GeForce RTX 3070 Ti', 'on'), ['agility', 'sdl', 'dlss', 'dlss-nr-compat'])
  assert.deepEqual(plan('NVIDIA GeForce RTX 4070', 'on'), ['agility', 'sdl', 'dlss', 'dlss-nr-compat'])
  assert.deepEqual(plan('NVIDIA GeForce RTX 5080', 'on'), ['agility', 'sdl', 'dlss', 'dlss-nr'])
  assert.deepEqual(plan('NVIDIA GeForce RTX 3060 Ti', 'off'), ['agility', 'sdl', 'dlss'])
  assert.deepEqual(plan('NVIDIA GeForce RTX 3060 Ti', 'on', 'off'), ['agility', 'sdl'])
})
test('an installed package with a mismatched hash still needs repair', () => {
  const altered = packages.map(p => ({ ...p, status: p.id === 'fsr' ? 'Installed' : p.id === 'mfg' ? 'Missing' : p.status }))
  const plan = runtimePlan(altered, { vendorId: 0x1002 }, settings)
  assert.deepEqual(plan.pending.map(p => p.id), ['fsr'])
  assert.equal(plan.verified, 2)
})
