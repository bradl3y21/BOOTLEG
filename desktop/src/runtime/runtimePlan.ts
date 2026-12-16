import type { Hardware, Package } from '../types'

export function vendor(gpu?: Hardware): 'nvidia' | 'amd' | 'intel' | 'unknown' {
  switch (gpu?.vendorId) {
    case 0x10de: return 'nvidia'
    case 0x1002: return 'amd'
    case 0x8086: return 'intel'
  }
  const name = gpu?.gpu ?? ''
  if (/nvidia|geforce|rtx|gtx/i.test(name)) return 'nvidia'
  if (/amd|radeon/i.test(name)) return 'amd'
  if (/intel|\barc\b/i.test(name)) return 'intel'
  return 'unknown'
}

interface Selection {
  upscaler: string
  generator: string
  generation: string
  rr: string
  int8: boolean
  unlocker: boolean
  neuralRendering?: string
}

/** NVIDIA RTX generation (20, 30, 40, 50) from the adapter name, when it can be read. */
export function rtxGeneration(gpu?: Hardware): 20 | 30 | 40 | 50 | null {
  if (vendor(gpu) !== 'nvidia') return null
  const match = /\bRTX\s*(?:TITAN\s*)?(\d{3,4})\b/i.exec(gpu?.gpu ?? '')
  if (!match) return null
  const model = Number(match[1])
  if (model >= 5000) return 50
  if (model >= 4000) return 40
  if (model >= 3000) return 30
  if (model >= 2000) return 20
  return null
}

/** RTX 20/30/40 cards need the MFG-Unlocker package for DLSS Frame Generation. */
export function needsMfgUnlocker(gpu?: Hardware): boolean {
  return [20, 30, 40].includes(rtxGeneration(gpu) ?? 0)
}

export function runtimePlan(packages: Package[], gpu: Hardware | undefined, selected: Selection) {
  const target = vendor(gpu)
  const rtx = target === 'nvidia'
  const automatic = rtx ? 'dlss' : 'fsr'
  const provider = (value: string) =>
    value === 'default' || (!rtx && value === 'dlss') ? automatic : value
  const up = provider(selected.upscaler)
  const fg = provider(selected.generator)
  const wanted = new Set(['agility', 'sdl'])
  if (up !== 'off') wanted.add(up)
  if (up === 'dlss') {
    if (selected.rr === 'on') wanted.add('dlss-rr')
    if (selected.int8) wanted.add('dlss-int8')
  }
  if (rtx && up !== 'off' && selected.neuralRendering === 'on') {
    const generation = rtxGeneration(gpu)
    if (generation === 50) wanted.add('dlss-nr')
    else if (generation === 20 || generation === 30 || generation === 40) wanted.add('dlss-nr-compat')
  }
  if (!['default', 'off'].includes(selected.generation)) {
    wanted.add(fg)
    if (fg === 'dlss') {
      wanted.add('streamline')
      if (selected.unlocker) wanted.add('mfg')
    }
  }
  const recommended = packages.filter(pkg => wanted.has(pkg.id))
  const optional = packages.filter(pkg => !wanted.has(pkg.id))
  const pending = recommended.filter(pkg => pkg.status !== 'Verified')
  return { recommended, optional, pending, verified: recommended.length - pending.length }
}
