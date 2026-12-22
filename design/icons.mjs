// Draws every selectable icon and the app icon: pnpm icons. Needs Google Chrome (Playwright drives it).
// Writes src/assets/icons (popup), src-tauri/icons (tray and app bundle) and design/app-icon.svg (README).
import { chromium } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const INK = '#181818', IVORY = '#f4f1e9', ORANGE = '#f34424'
const SEAM = 1.7, SIZE = 30, R = 0.75

// True isometric: a runs right-down, b left-down, h up; all three share one scale.
const P = (a, b, h) => [(a - b) * 0.866 * SIZE, ((a + b) / 2 - h) * SIZE]
const path = (pts) => `M${pts.map((p) => p.map((n) => +n.toFixed(2)).join(' ')).join('L')}Z`
const L = (b) => (a, h) => P(a, b, h) // plane facing left
const Rt = (a) => (u, h) => P(a, u, h) // plane facing right; u = b, so u = 1 is the front edge
const T = (h) => (a, b) => P(a, b, h) // plane facing up
const on = (plane, ...pts) => pts.map(([x, y]) => plane(x, y))
const rect = (plane, x0, x1, y0, y1) => on(plane, [x0, y0], [x1, y0], [x1, y1], [x0, y1])

// Moves every edge inwards by `by`; works for concave outlines too.
function inset(pts, by) {
  const n = pts.length
  const sign = Math.sign(pts.reduce((s, p, i) => s + p[0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * p[1], 0))
  const edges = pts.map((p, i) => {
    const q = pts[(i + 1) % n], l = Math.hypot(q[0] - p[0], q[1] - p[1])
    const u = [(q[0] - p[0]) / l, (q[1] - p[1]) / l]
    return { u, p: [p[0] - u[1] * by * sign, p[1] + u[0] * by * sign] }
  })
  return edges.map((e, i) => {
    const f = edges[(i + n - 1) % n], cross = f.u[0] * e.u[1] - f.u[1] * e.u[0]
    const t = ((e.p[0] - f.p[0]) * e.u[1] - (e.p[1] - f.p[1]) * e.u[0]) / cross
    return [f.p[0] + f.u[0] * t, f.p[1] + f.u[1] * t]
  })
}
const cut = (pts, w) => `<path d="${path(pts).slice(0, -1)}" fill="none" stroke="#000" stroke-width="${w}" stroke-linejoin="miter"/>`

// Layers go back to front: { faces: [[points, colour]], marks, cuts }. Marks are small shapes set into
// the faces, without a seam, where no later layer covers them; cuts are holes. A colour is a hex value or, for
// the macOS template, [hex, opacity]. Seams are transparent, so every background shows through.
function render(layers, box, gap = SEAM) {
  // A face is shrunk by half a seam, then rounded by a stroke in its own colour.
  const face = ([pts, colour]) => {
    const [fill, opacity] = [colour].flat()
    return `<path d="${path(inset(pts, gap / 2 + R))}" fill="${fill}" stroke="${fill}" stroke-width="${R * 2}" stroke-linejoin="round"${opacity ? ` opacity="${opacity}"` : ''}/>`
  }
  const halo = ([pts]) => `<path d="${path(pts)}" stroke="#000" stroke-width="${gap}" stroke-linejoin="round"/>`
  let body = ''
  layers.forEach((l, i) => {
    const holes = layers.slice(i + 1).flatMap((x) => x.faces.map(halo)).join('') + (l.cuts ?? '') + (l.marks ?? []).map(([pts]) => `<path d="${path(pts)}"/>`).join('')
    const faces = l.faces.map(face).join('')
    const marks = (l.marks ?? []).map(([pts, colour]) => {
      const [fill, opacity] = [colour].flat()
      return `<path d="${path(pts)}" fill="${fill}"${opacity ? ` opacity="${opacity}"` : ''}/>`
    }).join('')
    body += holes ? `<mask id="m${i}" maskUnits="userSpaceOnUse" x="-90" y="-90" width="180" height="180"><path d="M-90-90H90V90H-90Z" fill="#fff"/>${holes}</mask><g mask="url(#m${i})">${faces}</g>${marks}` : faces
  })
  const pts = layers.flatMap((l) => l.faces.flatMap((f) => inset(f[0], gap / 2)))
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1])
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const s = box / Math.max(x1 - x0, y1 - y0)
  return `<g transform="translate(${(32 - ((x0 + x1) / 2) * s).toFixed(2)} ${(32 - ((y0 + y1) / 2) * s).toFixed(2)}) scale(${s.toFixed(3)})">${body}</g>`
}

const sides = (A, B, h0, h1, o, k) => [[rect(L(B), 0, A, h0, h1), o], [rect(Rt(A), 0, B, h0, h1), k]]
const lidded = (A, B, H, lid, o, k) => [[rect(T(H), 0, A, 0, B), o], ...sides(A, B, lid, H, o, k), ...sides(A, B, 0, lid, o, k)]
const block = ([a0, a1], [b0, b1], [h0, h1], o, k, top = o) => [[rect(T(h1), a0, a1, b0, b1), top], [rect(L(b1), a0, a1, h0, h1), o], [rect(Rt(a1), b0, b1, h0, h1), k]]
const U = [0, 1]
const cube = (o, k, top) => block(U, U, U, o, k, top)

// `< >` in the lower front corner of the right side. Too fine for the tray, which goes without.
const tag = (small) => (small ? '' : cut(on(Rt(1), [0.73, 0.45], [0.86, 0.28], [0.73, 0.11]), 2.1) + cut(on(Rt(1), [0.58, 0.45], [0.45, 0.28], [0.58, 0.11]), 2.1))
// One large chevron per side, pointing away from the front edge.
const chevrons = (mid, half, w) => [L(1), Rt(1)].map((side) => cut(on(side, [0.6, mid + half], [0.39, mid], [0.6, mid - half]), w)).join('')

// A carry handle: an upright loop along a, drawn as one silhouette so it stays legible when small.
function handle(a0, a1, b0, b1, h0, h1, w, c) {
  return { faces: [[[
    P(a0, b1, h0), P(a0, b1, h1), P(a0, b0, h1), P(a1, b0, h1), P(a1, b0, h0), P(a1, b1, h0),
    P(a1 - w, b1, h0), P(a1 - w, b1, h1 - w), P(a0 + w, b1, h1 - w), P(a0 + w, b1, h0),
  ], c]] }
}

// The lid band and the front corner post form a T across both sides.
function tee(H, o, k, w = 0.24, h = H - 0.3) {
  return { faces: [
    [rect(T(H), 0, 1, 0, 1), o],
    [[P(0, 1, H), P(1, 1, H), P(1, 0, H), P(1, 0, h), P(1, 1 - w, h), P(1, 1 - w, 0), P(1, 1, 0), P(1 - w, 1, 0), P(1 - w, 1, h), P(0, 1, h)], o],
    [rect(L(1), 0, 1 - w, 0, h), k], [rect(Rt(1), 0, 1 - w, 0, h), k],
  ] }
}

// A handle that grows out of the lid as a ridge, with a grip through its slope.
function ridge(o, k, small, filled = false, cuts = '') {
  const [r0, t0, t1, r1, h] = [0.42, 0.5, 0.7, 0.8, 1.32]
  const s = (t, b) => P(t1 + (r1 - t1) * t, b, h + (1 - h) * t)
  const grip = small ? [s(0.12, 0.82), s(0.12, 0.18), s(0.95, 0.18), s(0.95, 0.82)] : [s(0.25, 0.78), s(0.25, 0.22), s(0.8, 0.22), s(0.8, 0.78)]
  const top = small
    ? [[[P(t0, 1, h), P(t0, 0, h), s(0, 0), s(1, 0), P(1, 0, 1), P(1, 1, 1), s(1, 1), s(0, 1)], o]]
    : [[rect(T(h), t0, t1, 0, 1), o], [[s(0, 1), s(0, 0), s(1, 0), P(1, 0, 1), P(1, 1, 1), s(1, 1)], o]]
  return [
    { faces: [[rect(T(1), 0, 0.9, 0, 1), o]] },
    { faces: [[[P(0, 1, 1), P(r0, 1, 1), P(t0, 1, h), P(t1, 1, h), P(r1, 1, 1), P(1, 1, 1), P(1, 1, 0), P(0, 1, 0)], o], [rect(Rt(1), 0, 1, 0, 1), k]], cuts },
    { faces: top, ...(filled ? { marks: [[grip, k]] } : { cuts: `<path d="${path(grip)}"/>` }) },
  ]
}

// Where the lid meets the body.
const LID = 0.76

// Keys match `ICONS` in src-tauri/src/tray.rs and `iconGroups` in src/lib/icons.ts. `o` is the lit
// colour, `k` the shaded one, `small` asks for the tray version.
const icons = {
  box: (o, k) => [tee(1, o, k)],
  case: (o, k, small) => [
    { faces: lidded(1.45, 0.95, 0.86, 0.58, o, k) },
    { faces: [[rect(L(0.95), 0.6, 0.85, 0.42, 0.7), k]] },
    small ? handle(0.26, 1.19, 0.42, 0.56, 0.86, 1.32, 0.19, k) : handle(0.3, 1.15, 0.42, 0.53, 0.86, 1.22, 0.14, k),
  ],
  handle: (o, k, small) => [tee(0.92, o, k), small ? handle(0.08, 0.92, 0.42, 0.58, 0.92, 1.42, 0.21, k) : handle(0.12, 0.88, 0.44, 0.56, 0.92, 1.3, 0.16, k)],
  launcher: (o, k, small) => [
    { faces: block(U, U, [0, 0.8], o, k, small ? k : o) },
    ...(small ? [] : [{ faces: [[rect(T(0.8), 0.14, 0.86, 0.14, 0.86), k]] }]),
    { faces: block([0.24, 0.76], [0.24, 0.76], [0.92, 1.44], o, k) },
  ],
  code: (o, k, small) => [{ faces: lidded(1, 1, 1, 0.78, o, k), cuts: chevrons(0.39, 0.24, small ? 4.6 : 3.8) }],
  ridge: (o, k, small) => ridge(o, k, small),
  laptop: (o, k, small) => {
    const S = (a, t) => P(a, -0.08 * t, 0.6 + 0.9 * t), w = small ? 4.4 : 3.4
    return [
      { faces: [[[S(0, 0), S(1.2, 0), S(1.2, 1), S(0, 1)], k]], cuts: cut([S(0.24, 0.84), S(0.5, 0.6), S(0.24, 0.2)], w) + cut([S(0.64, 0.24), S(1, 0.24)], w) },
      { faces: block([0, 1.2], [0, 0.9], [0, 0.6], o, k, small ? k : o) },
      ...(small ? [] : [{ faces: [[rect(T(0.6), 0.13, 1.07, 0.13, 0.77), k]] }]),
    ]
  },
  modules: (o, k) => [{ faces: [
    ...[[0, 0, o], [0.5, 0, o], [0, 0.5, o], [0.5, 0.5, k]].map(([a, b, c]) => [rect(T(1), a, a + 0.5, b, b + 0.5), c]),
    ...sides(1, 1, 0, 1, o, k),
  ] }],
  'iso-ridge': (o, k, small) => ridge(o, k, small, true, tag(small)),
  'iso-code': (o, k, small) => [{ faces: cube(o, k), cuts: chevrons(0.5, 0.3, small ? 5 : 4) }],
  'iso-nut': (o, k) => {
    // The cube's own outline, shrunk around its front corner.
    const [cx, cy] = P(1, 1, 1)
    const hex = [P(0, 0, 1), P(1, 0, 1), P(1, 0, 0), P(1, 1, 0), P(0, 1, 0), P(0, 1, 1)].map(([x, y]) => [cx + (x - cx) * 0.44, cy + (y - cy) * 0.44])
    return [{ faces: cube(o, k), cuts: `<path d="${path(hex)}"/>` }]
  },
  'iso-drawers': (o, k, small) => {
    const grip = (b, h) => [rect(L(b), 0.31, 0.69, h - 0.05, h + 0.05), k]
    const rows = [[0, 0.33], [0.33, 0.67], [0.67, 1]].map((h) => [rect(L(1), 0, 1, ...h), o])
    return [
      { faces: [[rect(T(1), 0, 1, 0, 1), o], ...rows, [rect(Rt(1), 0, 1, 0, 1), k]], marks: small ? [] : [grip(1, 0.835), grip(1, 0.5)] },
      { faces: block(U, [1, 1.42], [0, 0.33], o, k, k), marks: small ? [] : [grip(1.42, 0.165)] },
    ]
  },
  'iso-notch': (o, k) => {
    const m = 0.45
    return [{ faces: cube(o, k) }, { faces: [
      [rect(Rt(m), m, 1, m, 1), k], [rect(L(m), m, 1, m, 1), o], [rect(T(m), m, 1, m, 1), o],
    ] }]
  },
  'iso-lifted': (o, k, small) => [{ faces: cube(o, k, k), cuts: tag(small) }, { faces: block([-0.04, 1.04], [-0.04, 1.04], [1.36, 1.6], o, k) }],

  'lid-plain': (o, k, small) => [{ faces: lidded(1, 1, 1, LID, o, k), cuts: tag(small) }],
  'lid-slot': (o, k, small) => [{ faces: lidded(1, 1, 1, LID, o, k), cuts: tag(small), marks: [[small ? rect(T(1), 0.2, 0.8, 0.39, 0.61) : rect(T(1), 0.27, 0.73, 0.42, 0.58), k]] }],
  'lid-latch': (o, k, small) => [{ faces: lidded(1, 1, 1, LID, o, k), cuts: tag(small) }, { faces: [[rect(L(1), 0.36, 0.64, 0.6, 0.9), k]] }],
  'lid-overhang': (o, k, small) => [{ faces: sides(1, 1, 0, LID, o, k), cuts: tag(small) }, { faces: block([-0.08, 1.08], [-0.08, 1.08], [LID, 1.02], o, k) }],
  'lid-panel': (o, k, small) => [{ faces: lidded(1, 1, 1, LID, o, k), cuts: tag(small) }, { faces: [[small ? rect(T(1), 0.28, 0.72, 0.28, 0.72) : rect(T(1), 0.22, 0.78, 0.22, 0.78), o]] }],
  'lid-split': (o, k, small) => [{ faces: [
    ...[[0, 0.5], [0.5, 1]].flatMap((a) => [[rect(T(1), ...a, 0, 1), o], [rect(L(1), ...a, LID, 1), o]]),
    [rect(Rt(1), 0, 1, LID, 1), k], ...sides(1, 1, 0, LID, o, k),
  ], cuts: tag(small) }],
  'lid-orange': (o, k, small) => [{ faces: [[rect(T(1), 0, 1, 0, 1), o], ...sides(1, 1, LID, 1, o, o), ...sides(1, 1, 0, LID, o, k)], cuts: tag(small) }],
  'lid-cube': (o, k, small) => [{ faces: cube(o, k), cuts: tag(small) }],
  'lid-tower': (o, k, small) => [
    { faces: [...[[0, 0], [0.5, 0], [0, 0.5], [0.5, 0.5]].map(([a, b]) => [rect(T(1), a, a + 0.5, b, b + 0.5), o]), ...sides(1, 1, 0, 1, o, k)], cuts: tag(small) },
    { faces: block([0, 0.5], [0, 0.5], [1, 1.36], o, k) },
  ],
  'lid-open': (o, k, small) => {
    // Seen through the opening, the floor is the opening itself moved back by the depth.
    const t = 0.14, f = t + 0.3, e = 1 - t
    if (small) return [{ faces: cube(o, k) }, { faces: [[rect(T(1), 0.17, 0.83, 0.17, 0.83), k]] }]
    return [{ faces: cube(o, k), cuts: tag(small) }, { faces: [[on(T(1), [t, t], [e, t], [e, f], [f, f], [f, e], [t, e]), k], [rect(T(1), f, e, f, e), o]] }]
  },
  'lid-slabs': (o, k, small) => [
    { faces: sides(1, 1, 0, 0.42, o, k), cuts: small ? '' : cut(on(Rt(1), [0.76, 0.3], [0.86, 0.195], [0.76, 0.09]), 1.7) + cut(on(Rt(1), [0.64, 0.3], [0.54, 0.195], [0.64, 0.09]), 1.7) },
    { faces: sides(1, 1, 0.47, 0.71, o, k) },
    { faces: block(U, U, [0.76, 1], o, k) },
  ],
  'lid-socket': (o, k, small) => [
    { faces: cube(o, k), cuts: tag(small) },
    ...(small ? [] : [{ faces: [[rect(T(1), 0.16, 0.84, 0.16, 0.84), o]] }]),
    { faces: small ? block([0.22, 0.78], [0.22, 0.78], [1, 1.5], o, k) : block([0.3, 0.7], [0.3, 0.7], [1, 1.4], o, k) },
  ],
}

const svg = (body, viewBox = '0 0 64 64') => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}">${body}</svg>\n`
const read = (file) => readFileSync(`${root}design/icons/${file}`, 'utf8')
const write = (file, data) => writeFileSync(root + file, data)
for (const dir of ['src/assets/icons', 'src-tauri/icons/tray']) mkdirSync(root + dir, { recursive: true })

const browser = await chromium.launch({ channel: 'chrome' })
const page = await browser.newPage()
// `mono` turns the icon into a macOS template, where only alpha counts.
async function png(source, size, mono = null) {
  const url = await page.evaluate(async ([src, size, mono]) => {
    const img = new Image()
    img.src = `data:image/svg+xml,${encodeURIComponent(src)}`
    await img.decode()
    const canvas = document.createElement('canvas')
    canvas.width = canvas.height = size
    const ctx = canvas.getContext('2d')
    const pad = mono ? size / 8 : 0
    ctx.drawImage(img, pad, pad, size - 2 * pad, size - 2 * pad)
    if (mono) {
      const image = ctx.getImageData(0, 0, size, size), p = image.data
      for (let i = 0; i < p.length; i += 4) {
        const light = (0.2126 * p[i] + 0.7152 * p[i + 1] + 0.0722 * p[i + 2]) / 255
        if (mono === 'holes') p[i + 3] *= Math.min(1, Math.max(0, (0.95 - light) / 0.5))
        p[i] = p[i + 1] = p[i + 2] = 0
      }
      ctx.putImageData(image, 0, 0)
    }
    return canvas.toDataURL('image/png')
  }, [source.replace('<svg ', `<svg width="${size}" height="${size}" `), size, mono])
  return Buffer.from(url.split(',')[1], 'base64')
}
const tray = async (key, icon, template, dark) => {
  write(`src-tauri/icons/tray/${key}.png`, await png(icon, 32))
  if (dark) write(`src-tauri/icons/tray/${key}-dark.png`, await png(dark, 32))
  write(`src-tauri/icons/tray/${key}-template.png`, typeof template === 'string' ? await png(template, 44) : template)
}

for (const [key, draw] of Object.entries(icons)) {
  write(`src/assets/icons/${key}.svg`, svg(render(draw(ORANGE, INK), 60)))
  write(`src/assets/icons/${key}-dark.svg`, svg(render(draw(ORANGE, IVORY), 60)))
  // Wider seams, so they survive at 16px. The template is padded like the system's menu bar icons.
  const small = (o, k) => render(draw(o, k, true), 64, 2.6)
  await tray(key, svg(small(ORANGE, INK)), svg(small('#000', ['#000', 0.5]), '-11 -11 86 86'), svg(small(ORANGE, IVORY)))
}

// Hand-drawn icons suit every background as they are. Templates come from a file of their own, or
// from the icon: its silhouette, or its light colours turned into holes.
const SILHOUETTES = ['alt-four', 'alt-monogram', 'alt-brackets']
for (const file of readdirSync(`${root}design/icons`).filter((f) => !f.endsWith('-template.svg'))) {
  const key = file.replace('.svg', ''), source = read(file), own = `${root}design/icons/${key}-template.svg`
  write(`src/assets/icons/${file}`, source)
  const template = existsSync(own) ? await png(readFileSync(own, 'utf8'), 44) : await png(source, 44, SILHOUETTES.includes(key) ? 'silhouette' : 'holes')
  await tray(key, source, template)
}
await browser.close()

// The README shows the default icon on a tile.
write('design/app-icon.svg', `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><rect width="512" height="512" rx="114" fill="${ORANGE}"/><g transform="scale(8)">${render(icons['lid-cube'](IVORY, INK), 43)}</g></svg>\n`)

// The app icon is the bare default icon.
// Tauri derives every bundle format from it; the sizes up to 32px in the .ico and the 32px PNG
// come from the tray version of the drawing.
const appIcon = (small) => svg(render(icons['lid-cube'](ORANGE, INK, small), small ? 64 : 60, small ? 2.6 : SEAM))
const temp = mkdtempSync(join(tmpdir(), 'toolbox-icons-'))
const [large, small] = [false, true].map((isSmall) => {
  const source = join(temp, `${isSmall}.svg`), out = join(temp, `${isSmall}`)
  writeFileSync(source, appIcon(isSmall))
  execFileSync(process.execPath, [`${root}node_modules/@tauri-apps/cli/tauri.js`, 'icon', source, '-o', out], { stdio: 'ignore' })
  return (file) => readFileSync(join(out, file))
})
for (const file of ['128x128.png', '128x128@2x.png', 'icon.icns', 'icon.png']) write(`src-tauri/icons/${file}`, large(file))
write('src-tauri/icons/32x32.png', small('32x32.png'))
// An .ico is a header, 16-byte directory entries (width first, data size at 8, offset at 12), then the images.
const layers = (ico) => Array.from({ length: ico.readUInt16LE(4) }, (_, i) => {
  const entry = Buffer.from(ico.subarray(6 + i * 16, 22 + i * 16)), at = entry.readUInt32LE(12)
  return { width: entry[0] || 256, entry, data: ico.subarray(at, at + entry.readUInt32LE(8)) }
})
const merged = [...layers(small('icon.ico')).filter((l) => l.width <= 32), ...layers(large('icon.ico')).filter((l) => l.width > 32)]
let offset = 6 + merged.length * 16
for (const { entry, data } of merged) {
  entry.writeUInt32LE(offset, 12)
  offset += data.length
}
write('src-tauri/icons/icon.ico', Buffer.concat([Buffer.from([0, 0, 1, 0, merged.length, 0]), ...merged.map((l) => l.entry), ...merged.map((l) => l.data)]))
rmSync(temp, { recursive: true })
