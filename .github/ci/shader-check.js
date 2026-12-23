// Tries GEX's shaders in Chromium's own WebGPU, which is stricter than wgpu's checks.
// node shader-check.js <folder of .wgsl files>
const { chromium } = require('playwright');
const fs = require('fs'), http = require('http'), path = require('path');
(async () => {
  const dir = process.argv[2];
  const server = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<p>'); }).listen(0);
  const browser = await chromium.launch({ args: require('./webgpu-args') });
  const page = await browser.newPage();
  await page.goto('http://localhost:' + server.address().port); // (WebGPU needs a page of localhost or https)
  const files = fs.readdirSync(dir).filter(f => f.endsWith('.wgsl')).map(f => [f, fs.readFileSync(path.join(dir, f), 'utf8')]);
  const bad = await page.evaluate(async files => {
    const adapter = navigator.gpu && await navigator.gpu.requestAdapter();
    if (!adapter) return ['no WebGPU in this browser'];
    const device = await adapter.requestDevice();
    const bad = [];
    for (const [name, code] of files) {
      device.pushErrorScope('validation');
      const info = await device.createShaderModule({ code }).getCompilationInfo();
      const err = await device.popErrorScope();
      const m = info.messages.find(m => m.type === 'error');
      if (m || err) bad.push(name + ': ' + (m ? m.lineNum + ': ' + m.message : err.message));
    }
    return bad;
  }, files);
  console.log(bad.join('\n') || files.length + ' shaders are fine');
  await browser.close();
  server.close();
  process.exit(bad.length || !files.length ? 1 : 0);
})();
