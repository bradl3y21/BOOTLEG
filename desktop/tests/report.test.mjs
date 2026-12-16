import assert from 'node:assert/strict'
import test from 'node:test'
import { buildAiPrompt, parseSessionReport } from '../src/report.ts'

const sampleLog = [
  '2026-12-16T02:16:03.105195Z  INFO bootleg_gpu::overlay::advisor: performance advisor: configuration estimate config_fit=fits est_gb=8.50 budget_gb=13.78 arch=blackwell',
  '2026-12-16T02:25:45.220000Z  INFO bootleg_gpu::dlssfg: frame generation by DLSS available: at most 3 generated to each frame of the title (4x)',
  '2026-12-16T02:25:46.103290Z  INFO bootleg_gpu::host: 27.9 fps, 35.8 ms/frame (3.9 ms preparing: copies 0.0 ms 0.3 MB), 8738 draws/frame; dropped per frame: 0',
  '\u001b[2m2026-12-16T02:25:51.000000Z\u001b[0m  INFO bootleg_gpu::dlssfg: DLSS frame generation: running status=0x0 presented_each=3 most_generated=5 hudless=true',
  '2026-12-16T02:26:00.000000Z  WARN bootleg_gpu::host: hitch: frame interval 82.0 ms',
  '2026-12-16T02:26:06.000000Z  INFO bootleg_gpu::host: 24.3 fps, 41.2 ms/frame (6.8 ms preparing: copies 0.0 ms 0.3 MB), 14054 draws/frame; dropped per frame: 0',
  '2026-12-16T02:26:55.000000Z  INFO bootleg_gpu::cardmem: card memory summary pools=Textures 3091, Streamed 1760 ram_mb=12827 committed_mb=27267 card_mb=11869 budget_mb=14275 target_mb=13383 min_headroom_mb=2113 over_target_samples=0 at_budget_samples=0 refused=0 level=0',
  '2026-12-16T02:26:56.000000Z ERROR boom',
  '',
].join('\r\n')

test('session report parses FPS, memory, config fit, frame generation, hitches and errors', () => {
  const report = parseSessionReport(sampleLog)
  assert.equal(report.sampleCount, 2)
  assert.equal(report.samples[0].draws, 8738)
  assert.equal(report.samples[1].prep, 6.8)
  assert.equal(Number(report.avgFps.toFixed(1)), 26.1)
  assert.equal(report.minFps, 24.3)
  assert.equal(report.maxFps, 27.9)
  assert.equal(Number(report.avgPrep.toFixed(2)), 5.35)
  assert.equal(report.maxDraws, 14054)
  assert.equal(report.memory.cardMb, 11869)
  assert.equal(report.memory.budgetMb, 14275)
  assert.equal(report.memory.level, 0)
  assert.equal(report.memory.minHeadroomMb, 2113)
  assert.deepEqual(report.configFit, { verdict: 'fits', estimatedGb: 8.5, budgetGb: 13.78, arch: 'blackwell' })
  assert.match(report.frameGeneration, /running/)
  assert.equal(report.hitches, 1)
  assert.equal(report.warnings, 1)
  assert.equal(report.errors, 1)
})

test('AI prompt carries hardware, settings and the newest session summary', () => {
  const report = parseSessionReport(sampleLog)
  const prompt = buildAiPrompt({
    hardware: { gpu: 'NVIDIA GeForce RTX 5080', vramBytes: 16 * 2 ** 30, logicalCores: 24, os: 'Windows 11' },
    settings: { frame_rate: '60', upscaler: 'dlss', neural_rendering: 'on', color_filter: 'default' },
    dataDir: 'C:\\Users\\me\\Project-Bootleg\\data',
    logsDir: 'C:\\Users\\me\\Project-Bootleg\\logs',
    report,
  })
  assert.match(prompt, /RTX 5080 \(16\.0 GB VRAM\)/)
  assert.match(prompt, /frame_rate = 60/)
  assert.match(prompt, /neural_rendering = on/)
  assert.doesNotMatch(prompt, /color_filter = default/)
  assert.match(prompt, /average 26\.1 fps/)
  assert.match(prompt, /card 11869 MB of budget 14275 MB/)
  assert.match(prompt, /back up settings\.ini/)
})

test('empty logs produce an empty report and a usable prompt', () => {
  const report = parseSessionReport('nothing useful yet\n')
  assert.equal(report.sampleCount, 0)
  const prompt = buildAiPrompt({ settings: {}, report })
  assert.match(prompt, /No FPS samples found yet/)
})
