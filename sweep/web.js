const { chromium } = require('playwright');const fs=require('fs');
(async()=>{ const [url,out,secs]=process.argv.slice(2);
 const b=await chromium.launch({args:process.env.GPU?require('/home/user/gex/.github/ci/webgpu-args'):['--use-angle=swiftshader','--enable-unsafe-swiftshader','--ignore-gpu-blocklist']});
 const p=await b.newPage({viewport:{width:640,height:360}}); const f=fs.openSync(out+'.txt','w'); let last='',done=false,bad=false; const t0=Date.now();
 const L=s=>{fs.writeSync(f,((Date.now()-t0)/1000).toFixed(1)+' '+s+'\n')};
 p.on('console',m=>{const t=m.text();L(m.type()+': '+t);if(t.includes('SWEEP DONE'))done=true;if(/panicked|unreachable/.test(t))bad=true;}); p.on('pageerror',e=>{L('PAGEERROR '+e.message+e.stack);bad=true}); p.on('crash',()=>{L('CRASH');bad=true});
 await p.goto(url); await p.click('#gex-start');
 while(!done&&!bad&&(Date.now()-t0)/1000<+secs) await new Promise(r=>setTimeout(r,500));
 await new Promise(r=>setTimeout(r,2000)); try{await p.screenshot({path:out+'.png',timeout:20000})}catch(e){L('NOSHOT')} console.log(out,done?'DONE':'',bad?'BAD':'',(Date.now()-t0)/1000); await b.close(); process.exit(0)})();
