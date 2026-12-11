// Opens the browser GEX editor, imports a project from a .zip and plays it; fails if the page
// reports an error or GEX crashes. Leaves pictures: web-editor-1.png (start screen),
// -2 (the project open), -3 (playing).
//   node web-editor-check.js <url> <project.zip> <picture prefix>
const { chromium } = require('playwright');
(async () => {
  const [url, zip, out] = process.argv.slice(2);
  const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  const p = await b.newPage({ viewport: { width: 1500, height: 900 } });
  const bad = [];
  p.on('pageerror', e => bad.push('page error: ' + e.message));
  p.on('console', m => { if (m.type() === 'error') bad.push('console: ' + m.text()); console.log(m.type() + ': ' + m.text().slice(0, 300)); });
  await p.goto(url);
  await p.waitForFunction(() => document.getElementById('gex-status').textContent === '', null, { timeout: 120000 });
  await p.waitForTimeout(3000);
  await p.screenshot({ path: out + '-1.png' });
  const click = async (x, y) => { await p.mouse.move(x, y); await p.waitForTimeout(150); await p.mouse.down(); await p.waitForTimeout(120); await p.mouse.up(); };
  // Open a project from disk → Import a .zip… (where the start screen has it at 1500x900).
  const [fc] = await Promise.all([p.waitForEvent('filechooser', { timeout: 20000 }), click(1094, 444)]);
  await fc.setFiles(zip);
  await p.waitForTimeout(15000);
  await p.screenshot({ path: out + '-2.png' });
  await click(222, 10); // Play
  await p.waitForTimeout(20000);
  await p.screenshot({ path: out + '-3.png' });
  const status = await p.textContent('#gex-status');
  if (status) bad.push('status: ' + status);
  await b.close();
  if (bad.length) { console.log(bad.join('\n')); process.exit(1); }
  console.log('the browser editor works');
})();
