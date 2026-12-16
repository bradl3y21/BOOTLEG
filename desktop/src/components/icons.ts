/* Shared ASCII/text icons — Portside-style text-first launcher chrome. */
const icon = (glyph: string) => `<span class="ascii-icon" aria-hidden="true">${glyph}</span>`

export const brandAscii = [
  '####  ###   ###  ##### #     #####  ####',
  '#   # #   # #   #   #   #     #     #   #',
  '####  #   # #   #   #   #     ####  #   #',
  '#   # #   # #   #   #   #     #     #   #',
  '####   ###   ###    #   ##### #####  ####',
].join('\n')

export const icons = {
  mods: icon('[+]'),
  setup: icon('[!]'),
  brand: icon('[B]'),
  play: icon('[>]'),
  stop: icon('[||]'),
  shaders: icon('[*]'),
  settings: icon('[=]'),
  runtimes: icon('[::]'),
  console: icon('[>_]'),
  palette: icon('[#]'),
  search: icon('/'),
  revert: icon('[<]'),
  folder: icon('[D]'),
  copy: icon('[C]'),
  check: icon('[v]'),
  shieldCheck: icon('[OK]'),
  chevron: icon('v'),
  close: icon('[x]'),
  spark: icon('*'),
  refresh: icon('[@]'),
  download: icon('[v]'),
  upload: icon('[^]'),
  info: icon('[i]'),
  arrowRight: icon('->'),
  chat: icon('[>_]'),
  kofi: icon('[c]'),
  winMin: icon('[-]'),
  winMax: icon('[ ]'),
  winRestore: icon('[o]'),
  winClose: icon('[X]'),
}
