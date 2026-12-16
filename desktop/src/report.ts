export interface SessionSample {
  at: string
  fps: number
  ms: number
  prep: number | null
  draws: number
}

export interface MemorySummary {
  cardMb: number | null
  budgetMb: number | null
  targetMb: number | null
  minHeadroomMb: number | null
  level: number | null
  overTargetSamples: number | null
  atBudgetSamples: number | null
  refused: number | null
  ramMb: number | null
  committedMb: number | null
}

export interface SessionReport {
  samples: SessionSample[]
  sampleCount: number
  avgFps: number | null
  minFps: number | null
  maxFps: number | null
  avgPrep: number | null
  maxPrep: number | null
  avgDraws: number | null
  maxDraws: number | null
  memory: MemorySummary | null
  configFit: { verdict: string; estimatedGb: number; budgetGb: number; arch: string } | null
  frameGeneration: string
  hitches: number
  warnings: number
  errors: number
}

const ANSI = /\u001b\[[0-9;]*m/g

function numberOrNull(value: string | undefined): number | null {
  if (value == null) return null
  const n = Number(value)
  return Number.isFinite(n) ? n : null
}

function average(values: number[]): number | null {
  return values.length ? values.reduce((a, b) => a + b, 0) / values.length : null
}

/** Parse the layer's `play.log` into the latest session's useful statistics. */
export function parseSessionReport(log: string): SessionReport {
  const clean = log.replace(ANSI, '')
  const samples: SessionSample[] = []
  let memory: MemorySummary | null = null
  let configFit: SessionReport['configFit'] = null
  let frameGeneration = ''
  let hitches = 0
  let warnings = 0
  let errors = 0
  for (const line of clean.split(/\r?\n/)) {
    if (/\bWARN\b/.test(line)) warnings++
    if (/\bERROR\b/.test(line)) errors++
    if (/hitch: frame interval/i.test(line)) hitches++
    if (line.includes('card memory summary')) {
      const fields = new Map<string, string>()
      for (const match of line.matchAll(/([A-Za-z_][A-Za-z0-9_]*)=(-?[0-9.]+)/g)) fields.set(match[1], match[2])
      memory = {
        cardMb: numberOrNull(fields.get('card_mb')),
        budgetMb: numberOrNull(fields.get('budget_mb')),
        targetMb: numberOrNull(fields.get('target_mb')),
        minHeadroomMb: numberOrNull(fields.get('min_headroom_mb')),
        level: numberOrNull(fields.get('level')),
        overTargetSamples: numberOrNull(fields.get('over_target_samples')),
        atBudgetSamples: numberOrNull(fields.get('at_budget_samples')),
        refused: numberOrNull(fields.get('refused')),
        ramMb: numberOrNull(fields.get('ram_mb')),
        committedMb: numberOrNull(fields.get('committed_mb')),
      }
      continue
    }
    if (line.includes('performance advisor: configuration estimate')) {
      const match = /config_fit=(\w+)\s+est_gb=([0-9.]+)\s+budget_gb=([0-9.]+)\s+arch=(\w+)/.exec(line)
      if (match) configFit = { verdict: match[1], estimatedGb: Number(match[2]), budgetGb: Number(match[3]), arch: match[4] }
      continue
    }
    if (line.includes('DLSS frame generation: paused')) {
      frameGeneration = 'DLSS Frame Generation paused'
      continue
    }
    if (line.includes('DLSS frame generation: running')) {
      const status = /status=(0x[0-9a-f]+)/i.exec(line)?.[1] ?? ''
      const presented = /presented_each=(\d+)/.exec(line)?.[1]
      const most = /most_generated=(\d+)/.exec(line)?.[1]
      frameGeneration = `DLSS Frame Generation running${presented ? ` (presented_each=${presented}` : ''}${most ? `, most_generated=${most}` : ''}${presented || most ? ')' : ''}${status ? `, status=${status}` : ''}`
      continue
    }
    if (!frameGeneration && line.includes('frame generation by DLSS available')) {
      const match = /frame generation by DLSS available: at most (\d+) generated.*?\((\d+)x\)/.exec(line)
      if (match) frameGeneration = `DLSS Frame Generation available up to ${match[2]}x`
      continue
    }
    const fps = /(\d+(?:\.\d+)?) fps,\s*(\d+(?:\.\d+)?) ms\/frame(?:.*?\((\d+(?:\.\d+)?) ms preparing)?.*?(\d+) draws\/frame/.exec(line)
    if (fps && line.includes(' ms/frame ')) {
      samples.push({
        at: /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})/.exec(line)?.[1] ?? '',
        fps: Number(fps[1]),
        ms: Number(fps[2]),
        prep: numberOrNull(fps[3]),
        draws: Number(fps[4]),
      })
    }
  }
  const fps = samples.map(s => s.fps)
  const preps = samples.map(s => s.prep).filter((v): v is number => v != null)
  const draws = samples.map(s => s.draws)
  return {
    samples,
    sampleCount: samples.length,
    avgFps: average(fps),
    minFps: fps.length ? Math.min(...fps) : null,
    maxFps: fps.length ? Math.max(...fps) : null,
    avgPrep: average(preps),
    maxPrep: preps.length ? Math.max(...preps) : null,
    avgDraws: average(draws),
    maxDraws: draws.length ? Math.max(...draws) : null,
    memory,
    configFit,
    frameGeneration,
    hitches,
    warnings,
    errors,
  }
}

export interface AiPromptInput {
  hardware?: {
    gpu?: string | null
    vendorId?: number | null
    vramBytes?: number | null
    logicalCores?: number
    os?: string
  } | null
  settings: Record<string, string>
  dataDir?: string
  logsDir?: string
  gameDir?: string
  report: SessionReport
}

function fixed(value: number | null, digits = 1): string {
  return value == null ? 'n/a' : value.toFixed(digits)
}

/** Build a copy-paste prompt for an AI assistant with this machine's context. */
export function buildAiPrompt(input: AiPromptInput): string {
  const h = input.hardware
  const vramGb = h?.vramBytes ? (h.vramBytes / 2 ** 30).toFixed(1) : null
  const settings = Object.entries(input.settings)
    .filter(([, value]) => value && value !== 'default')
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([key, value]) => `- ${key} = ${value}`)
  const r = input.report
  const m = r.memory
  const lines = [
    'Help me tune my BOOTLEG setup. BOOTLEG is an independent VODKA fork for playing GTA VI on PC.',
    'Do not modify the game folder or any official VODKA install.',
    '',
    `Hardware: ${h?.gpu ?? 'unknown GPU'}${vramGb ? ` (${vramGb} GB VRAM)` : ''}, ${h?.logicalCores ?? '?'} logical CPU cores, ${h?.os ?? 'unknown OS'}`,
    ...(input.gameDir ? [`Game folder: ${input.gameDir}`] : []),
    ...(input.dataDir ? [`BOOTLEG data folder: ${input.dataDir}`] : []),
    ...(input.logsDir ? [`Logs folder: ${input.logsDir}`] : []),
    '',
    'Current non-default settings:',
    ...(settings.length ? settings : ['- every option at default']),
    '',
    'Latest play.log summary:',
    r.sampleCount
      ? `- FPS samples: ${r.sampleCount}; average ${fixed(r.avgFps)} fps, low ${fixed(r.minFps)}, high ${fixed(r.maxFps)}; average frame ${fixed(r.avgFps ? 1000 / r.avgFps : null)} ms`
      : '- No FPS samples found yet.',
    r.sampleCount
      ? `- CPU preparation: average ${fixed(r.avgPrep)} ms, peak ${fixed(r.maxPrep)} ms; draws/frame average ${fixed(r.avgDraws, 0)}, peak ${r.maxDraws ?? 'n/a'}`
      : '',
    m
      ? `- Card memory (last 30 s summary): card ${m.cardMb ?? '?'} MB of budget ${m.budgetMb ?? '?'} MB (target ${m.targetMb ?? '?'} MB); min headroom ${m.minHeadroomMb ?? '?'} MB; pressure level ${m.level ?? '?'}; over-target samples ${m.overTargetSamples ?? '?'}, at-budget samples ${m.atBudgetSamples ?? '?'}, refused ${m.refused ?? '?'}`
      : '- No card-memory summary found.',
    r.configFit
      ? `- Config fit: ${r.configFit.verdict} (estimated ${r.configFit.estimatedGb} GB of ${r.configFit.budgetGb} GB usable, arch=${r.configFit.arch})`
      : '',
    r.frameGeneration ? `- Frame generation: ${r.frameGeneration}` : '- Frame generation: not reported',
    `- Hitches logged: ${r.hitches}; warnings: ${r.warnings}; errors: ${r.errors}`,
    '',
    'Before changing anything, read my settings.ini and the full play.log, back up settings.ini with a timestamped name, and explain what the log shows.',
    'Then make one small, reversible change at a time (or a short set of changes) using only documented BOOTLEG/VODKA settings keys; prefer the launcher/F10 UI for live options, never enable features my GPU/runtime cannot support, and tell me how to undo every change.',
  ]
  return lines.filter(line => line !== '' || true).join('\n').replace(/\n{3,}/g, '\n\n').trim() + '\n'
}
