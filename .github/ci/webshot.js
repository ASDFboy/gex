// Opens an exported web game in headless Chromium, clicks Play, waits and saves a screenshot.
// Fails if the page reports that the game couldn't start, or the page throws.
// node webshot.js <url> <out.png> [wait ms]
const { chromium } = require('playwright');
(async () => {
  const [url, out, wait] = process.argv.slice(2);
  // PW_CHANNEL=chrome: Google Chrome, which plays H.264 videos (Playwright's own Chromium doesn't).
  const browser = await chromium.launch({
    ...(process.env.PW_CHANNEL ? { channel: process.env.PW_CHANNEL } : {}),
    // CI machines have no GPU: Chrome only gives WebGL through its software renderer when asked.
    // PW_WEBGPU=1: with WebGPU, as most people's Chrome has it (else WebGL).
    args: process.env.PW_WEBGPU ? require('./webgpu-args') : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'],
  });
  const page = await browser.newPage({ viewport: { width: 1200, height: 675 } });
  const logs = [];
  page.on('console', m => logs.push(m.type() + ': ' + m.text()));
  page.on('pageerror', e => logs.push('pageerror: ' + e.message));
  await page.goto(url);
  await page.click('#gex-start');
  await page.waitForTimeout(parseInt(wait || '20000'));
  await page.screenshot({ path: out });
  // A moment later: does the picture move (a playing video)? Written as <out>-2.png.
  await page.waitForTimeout(370);
  await page.screenshot({ path: out.replace(/\.png$/, '-2.png') });
  const status = (await page.textContent('#gex-status')) || '';
  // (A canvas gives its WebGPU context only when that's what it's drawn with.)
  const webgpu = await page.evaluate(() => [...document.querySelectorAll('canvas')].some(c => c.getContext('webgpu')));
  if (process.env.PW_WEBGPU) console.log('drawn with WebGPU:', webgpu);
  console.log('status:', JSON.stringify(status));
  console.log(logs.slice(0, 60).join('\n'));
  await browser.close();
  if ((process.env.PW_WEBGPU && !webgpu) || status.includes("couldn't start") || logs.some(l => l.startsWith('pageerror') || l.includes('panicked'))) {
    process.exit(1);
  }
})();
