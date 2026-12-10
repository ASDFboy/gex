// Checks an exported installable web app in headless Chromium: it has a manifest and its
// service worker takes over, then it starts again with the network off (from the browser's
// copy), and a picture of it is saved.
// node webapp.js <url> <out.png>
const { chromium } = require('playwright');
(async () => {
  const [url, out] = process.argv.slice(2);
  // PW_CHANNEL=chrome: Google Chrome, which plays H.264 videos (Playwright's own Chromium doesn't).
  const browser = await chromium.launch({
    ...(process.env.PW_CHANNEL ? { channel: process.env.PW_CHANNEL } : {}),
    // CI machines have no GPU: Chrome only gives WebGL through its software renderer when asked.
    args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'],
  });
  const context = await browser.newContext({ viewport: { width: 1200, height: 675 } });
  const page = await context.newPage();
  const logs = [];
  page.on('console', m => logs.push(m.type() + ': ' + m.text()));
  page.on('pageerror', e => logs.push('pageerror: ' + e.message));
  await page.goto(url);
  const manifest = await page.evaluate(() => fetch('manifest.webmanifest').then(r => r.json()));
  console.log('manifest:', manifest.name, manifest.display, manifest.icons.length + ' icons');
  // The service worker installs (keeping every file) and takes over the page.
  await page.evaluate(() => navigator.serviceWorker.ready);
  await page.reload();
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null, null, { timeout: 30000 });
  // Offline now: it still starts.
  await context.setOffline(true);
  await page.reload();
  await page.click('#gex-start');
  await page.waitForTimeout(15000);
  await page.screenshot({ path: out });
  const status = (await page.textContent('#gex-status')) || '';
  console.log('status:', JSON.stringify(status));
  console.log(logs.slice(0, 40).join('\n'));
  await browser.close();
  if (status.includes("couldn't start") || logs.some(l => l.startsWith('pageerror') || l.includes('panicked'))) {
    process.exit(1);
  }
})();
