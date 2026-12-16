// Approximate graphics memory fit for the launcher. Advice only; it never
// changes launch behaviour or the player's FPS cap by itself.

export type VramVerdict = 'fits' | 'tight' | 'over'

export interface VramTrim {
  key: string
  value: string
  launch?: boolean
}

export interface VramFit {
  verdict: VramVerdict
  estimatedGb: number
  budgetGb: number
  totalGb: number
  segments: { id: string; label: string; gb: number }[]
  reasons: string[]
  trims: VramTrim[]
}

const TIGHT_MARGIN = 0.55

function outputCost(output: string): number {
  if (!/^\d+x\d+$/.test(output)) return 0
  const [w, h] = output.split('x').map(Number)
  if (w > 65535 || h > 65535) return 0
  const pixels = w * h
  return pixels <= 3_686_400
    ? Math.round(Math.max(0, pixels - 2_073_600) * 50 / 1_612_800) / 100
    : (50 + Math.round((pixels - 3_686_400) * 60 / 4_608_000)) / 100
}

function nativeAllowed(consoleProfile: string, resolution: string, upscaler: string): boolean {
  if (consoleProfile === 'series-s' || upscaler === 'fsr') return false
  const output = resolution === 'default' ? '3840x2160' : resolution
  return !['1280x720', '1280x800', '1664x936', '1680x1050', '1920x1080', '1920x1200', '2560x1440'].includes(output)
}

function measure(
  hardware: { vendorId?: number | null; vramBytes?: number | null; gpu?: string | null } | undefined,
  launch: { console: string; resolution: string; dlssPreset: string; dlssInt8: string },
  value: (key: string) => string,
) {
  const x = launch.console === 'series-x'
  const output = launch.resolution === 'default' ? (x ? '3840x2160' : '1920x1080') : launch.resolution
  const gpuName = (hardware?.gpu ?? '').toLowerCase()
  const nvidia = hardware?.vendorId === 0x10de || /nvidia|geforce|rtx/.test(gpuName)
  const up = value('upscaler')
  const dlss = nvidia && (up === 'dlss' || up === 'default')
  const rr = dlss && value('ray_reconstruction') === 'on'
  const modeRaw = value('upscaler_mode')
  const mode = modeRaw === 'default' || modeRaw === 'auto'
    ? (x ? 'quality' : 'quality')
    : modeRaw === 'native' && !nativeAllowed(launch.console, launch.resolution, up)
      ? 'quality'
      : modeRaw
  const fg = value('frame_generation') === '2x' ? 0.45
    : value('frame_generation') === '3x' ? 0.60
      : value('frame_generation') === '4x' ? 0.75 : 0
  const segments: VramFit['segments'] = []
  let estimate = 0
  const add = (id: string, label: string, gb: number) => {
    if (gb <= 0) return
    estimate += gb
    segments.push({ id, label, gb: Math.round(gb * 100) / 100 })
  }
  add('console', x ? 'Series X' : 'Series S', x ? 5.70 : 5.40)
  add('resolution', 'Resolution', outputCost(output))
  if (rr) add('ray_reconstruction', 'Ray Reconstruction', 0.90)
  if (nvidia && up !== 'off' && value('neural_rendering') === 'on') {
    add('neural_rendering', 'Neural Rendering (DLSS 5)', 0.80)
  }
  add('frame_generation', 'Frame generation', fg)
  if (nvidia && up !== 'off' && value('frame_warp') === 'on'
    && (fg === 0 || ['default', 'dlss'].includes(value('frame_generator')))) {
    add('frame_warp', 'Reflex 2 Frame Warp', 0.25)
  }
  if (dlss) {
    add('upscaler_mode', 'Upscaler mode',
      mode === 'quality' ? 0.15 : mode === 'ultra quality' ? 0.30 : mode === 'native' ? 0.45 : 0)
  }
  const total = Math.round((hardware?.vramBytes ?? 0) / (2 ** 30) * 100) / 100
  const budget = Math.round(total * 88) / 100
  const over = budget > 0 && estimate >= budget
  const tight = budget > 0 && estimate + TIGHT_MARGIN >= budget
  const int8 = ['m-int8', 'm-perf'].includes(launch.dlssInt8) || ['l-int8', 'l-perf'].includes(launch.dlssInt8)
  const preset = int8 ? 'M/L' : launch.dlssPreset
  const compute = budget > 0 && dlss && !rr && ['M', 'L'].includes(preset)
  const reasons: string[] = []
  if (over) reasons.push('Estimated VRAM use meets or exceeds the usable budget.')
  else if (tight) reasons.push('Less than 0.55 GB of VRAM headroom.')
  if (compute) reasons.push('DLSS preset M/L can need extra VRAM for compute.')
  return {
    verdict: (over ? 'over' : tight || compute ? 'tight' : 'fits') as VramVerdict,
    estimatedGb: Math.round(estimate * 100) / 100,
    budgetGb: budget,
    totalGb: total,
    segments,
    reasons,
  }
}

export function evaluateVramFit(
  hardware: { vendorId?: number | null; vramBytes?: number | null; gpu?: string | null } | undefined,
  launch: { console: string; resolution: string; dlssPreset: string; dlssInt8: string },
  value: (key: string) => string,
): VramFit {
  const currentLaunch = { ...launch }
  const currentValues: Record<string, string> = {
    upscaler: value('upscaler'),
    upscaler_mode: value('upscaler_mode'),
    ray_reconstruction: value('ray_reconstruction'),
    neural_rendering: value('neural_rendering'),
    frame_generation: value('frame_generation'),
    frame_generator: value('frame_generator'),
    frame_warp: value('frame_warp'),
  }
  const valueOf = (key: string) => currentValues[key] ?? 'default'
  const fit = measure(hardware, currentLaunch, valueOf)
  const trims: VramTrim[] = []
  const actions: { key: string; value: string; launch?: boolean }[] = [
    { key: 'neural_rendering', value: 'off' },
    { key: 'ray_reconstruction', value: 'off' },
    { key: 'frame_warp', value: 'off' },
    { key: 'frame_generation', value: 'off' },
    { key: 'upscaler_mode', value: 'performance' },
    { key: 'console', value: 'series-s', launch: true },
  ]
  let verdict = fit.verdict
  for (const action of actions) {
    if (verdict === 'fits') break
    const current = action.launch ? String(currentLaunch[action.key as 'console']) : valueOf(action.key)
    if (current === action.value) continue
    if (action.launch) (currentLaunch as Record<string, string>)[action.key] = action.value
    else currentValues[action.key] = action.value
    trims.push(action)
    verdict = measure(hardware, currentLaunch, valueOf).verdict
  }
  return { ...fit, trims }
}
