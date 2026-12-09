// Renders an SVG to a transparent PNG of the given size: node design/render.mjs <in.svg> <out.png> <px>.
// Used by `pnpm icons:tray`; needs Google Chrome (Playwright drives it).
import { chromium } from '@playwright/test'
import { readFileSync } from 'node:fs'
const [svgPath, out, size] = process.argv.slice(2)
const svg = readFileSync(svgPath, 'utf8').replace('<svg ', `<svg width="${size}" height="${size}" `)
const b = await chromium.launch({ channel: 'chrome' })
const p = await b.newPage({ viewport: { width: +size, height: +size } })
await p.setContent(`<body style="margin:0;background:transparent">${svg}</body>`)
await p.screenshot({ path: out, omitBackground: true })
await b.close()
