// Getting a project from GitHub in the browser editor keeps the page responsive (it once froze
// the page until every file was in) and opens the project. Uses fake-github.py (GitHub's API,
// answering slowly like the real one over the internet), seeded with a project of many files.
//   node web-github-check.js <editor url> <fake api url> <project folder> <picture prefix>
const { chromium } = require('playwright');
const fs = require('fs'), path = require('path');
(async () => {
  const [url, api, project, out] = process.argv.slice(2);
  // The project, plus 150 more files (a game's pictures and sounds).
  const files = {};
  const walk = (d, rel) => { for (const f of fs.readdirSync(d)) { const p = path.join(d, f), r = rel ? rel + '/' + f : f; if (fs.statSync(p).isDirectory()) walk(p, r); else files[r] = fs.readFileSync(p).toString('base64'); } };
  walk(project, '');
  for (let i = 0; i < 150; i++) files[`assets/filler/${i}.bin`] = Buffer.alloc(20000, i).toString('base64');
  const total = Object.keys(files).length;
  await fetch(api + '/_seed', { method: 'POST', body: JSON.stringify({ repo: 'big-game', files }) });
  const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  const p = await b.newPage({ viewport: { width: 1500, height: 900 } });
  const bad = [];
  p.on('pageerror', e => bad.push('page error: ' + e.message));
  await p.goto(url);
  await p.evaluate(a => localStorage.setItem('gex-github-api', a), api);
  await p.reload();
  await p.waitForFunction(() => document.getElementById('gex-status').textContent === '', null, { timeout: 120000 });
  await p.waitForTimeout(3000);
  const click = async (x, y, w) => { await p.mouse.move(x, y); await p.waitForTimeout(150); await p.mouse.down(); await p.waitForTimeout(120); await p.mouse.up(); await p.waitForTimeout(w || 1500); };
  // Settings → GitHub → Sign in, with the fake's token (where they are at 1500x900).
  await click(1216, 92); await click(571, 422); await click(782, 485, 300);
  await p.keyboard.type('testtoken', { delay: 20 });
  await click(924, 485, 4000); await click(623, 267, 2000);
  await p.screenshot({ path: out + '-1.png' });
  // The longest the page went without drawing, from here on.
  await p.evaluate(() => { window.gapMax = 0; let last = performance.now(); const f = t => { window.gapMax = Math.max(window.gapMax, t - last); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
  // (On its name: clicks on a row's text once went nowhere.)
  await click(+(process.env.PROJECT_X || 360), +(process.env.PROJECT_Y || 197), 500);
  let got = 0;
  for (let i = 0; i < 120 && got < total; i++) {
    await p.waitForTimeout(1000); got = (await (await fetch(api + '/_stats')).json()).blob_gets;
    if (i === 2) await p.screenshot({ path: out + '-getting.png' });
  }
  await p.waitForTimeout(8000);
  await p.screenshot({ path: out + '-2.png' });
  const gap = await p.evaluate(() => window.gapMax);
  console.log(`fetched ${got} of ${total} files; longest the page didn't draw: ${Math.round(gap)} ms`);
  if (got < total) bad.push('not every file came');
  if (gap > 1500) bad.push(`the page froze for ${Math.round(gap)} ms while getting the project`);
  await b.close();
  if (bad.length) { console.log(bad.join('\n')); process.exit(1); }
  console.log('getting a project from GitHub works');
})();
