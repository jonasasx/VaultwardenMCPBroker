#!/usr/bin/env node
// Renders docs/images/social-preview.svg to docs/images/social-preview.png (1280x640, the size GitHub asks for).
// The picture is uploaded by hand: repository Settings, General, Social preview. Run `node scripts/make-diagrams.mjs`
// first when the drawing changes. Playwright comes from ../ui, sharp from ./node_modules (`npm ci` in both).

import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const { chromium } = createRequire(path.join(ROOT, 'ui', 'package.json'))('@playwright/test');
const sharp = createRequire(path.join(ROOT, 'scripts', 'package.json'))('sharp');

const dir = path.join(ROOT, 'docs', 'images');
const svg = path.join(dir, 'social-preview.svg');
const png = path.join(dir, 'social-preview.png');

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 640 } });
await page.goto('file:///' + svg.split(path.sep).join('/'));
await page.waitForTimeout(300);
const raw = await page.screenshot();
await browser.close();
const out = await sharp(raw).png({ palette: true, quality: 90, effort: 10 }).toBuffer();
fs.writeFileSync(png, out);
console.log(`${path.relative(ROOT, png)}: ${Math.round(out.length / 1024)} KB`);
