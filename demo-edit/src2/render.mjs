// node render.mjs W H OUT.mp4 [frames: "all" | comma list -> PNG stills into OUT dir]
import puppeteer from 'puppeteer-core'; import { spawn } from 'child_process'; import fs from 'fs';
const [W, H, OUT, SEL = 'all'] = process.argv.slice(2);
const b = await puppeteer.launch({ executablePath: '/usr/bin/chromium', headless: 'new',
  args: ['--enable-gpu', '--ignore-gpu-blocklist', '--use-angle=vulkan', '--enable-features=Vulkan', `--window-size=${W},${H}`] });
const p = await b.newPage(); await p.setViewport({ width: +W, height: +H });
p.on('console', m => m.type() === 'error' && console.error('page:', m.text())); p.on('pageerror', e => { console.error('pageerror', e); process.exit(1); });
await p.goto(`http://127.0.0.1:8766/index.html?w=${W}&h=${H}`); await p.waitForFunction('window.ready === true', { timeout: 60000 });
const N = await p.evaluate('window.FRAMES');
const grab = f => p.evaluate(async f => { await window.renderFrame(f); return document.querySelector('canvas').toDataURL('image/png').split(',')[1]; }, f);
if (SEL !== 'all') {
  fs.mkdirSync(OUT, { recursive: true });
  for (const f of SEL.split(',').map(Number)) fs.writeFileSync(`${OUT}/${String(f).padStart(5, '0')}.png`, Buffer.from(await grab(f), 'base64'));
} else {
  const ff = spawn('ffmpeg', ['-v', 'error', '-y', '-f', 'image2pipe', '-framerate', '60', '-i', '-', '-i', 'audio.wav',
    '-c:v', 'libx264', '-preset', 'slow', '-crf', '15', '-pix_fmt', 'yuv420p', '-profile:v', 'high', '-c:a', 'aac', '-b:a', '320k', '-shortest', '-movflags', '+faststart', OUT], { stdio: ['pipe', 'inherit', 'inherit'] });
  const t0 = Date.now();
  for (let f = 0; f < N; f++) {
    const buf = Buffer.from(await grab(f), 'base64');
    if (!ff.stdin.write(buf)) await new Promise(r => ff.stdin.once('drain', r));
    if (f % 300 === 0) console.log(`frame ${f}/${N} ${((Date.now() - t0) / 1000).toFixed(0)}s`);
  }
  ff.stdin.end(); await new Promise(r => ff.on('close', r));
}
await b.close();
