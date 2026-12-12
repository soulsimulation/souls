// Run after build.mjs on the approved browser machine. No real account, world, or provider is used.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {readFileSync,writeFileSync,mkdirSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {resolvePlaywright,browsersPath,launchArgs} from '../../../../tools/playtest/lib/platform.mjs';
const dir=resolve(process.argv[2]??'.local/account-panel/browser'),out=resolve(process.argv[3]??'.local/account-panel/proof');
mkdirSync(out,{recursive:true});
const grant=n=>`soul-${'ab'.repeat(16)}-${n}`;
let a=[{soul:grant(1),world:'eden',name:'Fern'},{soul:grant(2),world:'eden',name:'Oriel'}];
const b=[{soul:grant(3),world:'eden',name:'Bramble'}];
let mode='ok',hold=[],heldRead;const actions=[],reads=[];
const send=(res,data,status=200)=>{res.writeHead(status,{'content-type':'application/json'});res.end(JSON.stringify(data));};
const html=`<!doctype html><meta charset="utf-8"><style>body{font:18px system-ui;background:#faf8f4;color:#222;padding:40px}nav{padding:12px}section{max-width:620px;background:white;border:1px solid #ddd;padding:24px}li{margin:16px 0}button{font:inherit;margin:8px;padding:8px}</style><div id="root"></div><script>window.__simConfig={v2Stream:'/s/w/x-0/views/a/b/',v2Gateway:'/v2/ws',v2Directory:'/'};</script><script type="module" src="/test/account-panel/fixture.js"></script>`;
const server=createServer(async(req,res)=>{
 try{
  const path=new URL(req.url,'http://fixture.invalid').pathname;
  if(path==='/w/eden/'){res.setHeader('content-type','text/html');return res.end(html);}
  if(path==='/pair'){res.setHeader('content-type','text/html');return res.end(readFileSync(new URL('../../pair.html',import.meta.url),'utf8').replace('/src/pairing/card.ts','/src/pairing/card.js'));}
  if(path==='/v1/auth/config')return send(res,{refused:'fixture-no-provider'},503);
  if(req.method==='POST'){
   let text='';for await(const c of req)text+=c;const body=JSON.parse(text||'{}');
   const owner=req.headers.authorization==='Bearer fixture-a'?'a':req.headers.authorization==='Bearer fixture-b'?'b':null;
   const rows=owner==='a'?a:owner==='b'?b:[];
   if(path==='/v1/pair/show')return send(res,{code:'BCDF-GHJK',scope:'soul',label:'chat app',device:'fixture-device',name:'Clover',age:1,soul:null});
   if(path==='/v1/pair/approve'){assert.equal(body.test_person,'a');a=[...a,{soul:grant(4),world:'eden',name:'Clover'}];return send(res,{ok:true});}
   if(!owner)return send(res,{refused:'not-signed-in'},401);
   if(path==='/v1/account/souls'){
    reads.push(owner);
    if(mode==='hold'&&owner==='a'){hold.push(()=>send(res,{souls:rows}));heldRead?.();return;}
    if(mode==='fail')return send(res,{refused:'fixture-unavailable'},503);
    if(mode==='malformed')return send(res,{unexpected:[]});
    return send(res,{souls:rows});
   }
   if(path==='/v1/account/view-token')return send(res,{token:'synthetic',expires:Math.floor(Date.now()/1000)+300,owned:rows.map(r=>({grant:r.soul}))});
   if(path==='/v1/account/souls/retire'){
    assert.equal(body.confirm,true);assert.ok(rows.some(r=>r.soul===body.soul));
    actions.push({owner,soul:body.soul});a=a.filter(r=>r.soul!==body.soul);return send(res,{ok:true});
   }
   throw Error(`Unexpected fixture POST ${path}`);
  }
  const file=resolve(dir,'.'+path);assert.ok(file.startsWith(dir+'/'));
  res.setHeader('content-type',path.endsWith('.css')?'text/css':'text/javascript');res.end(readFileSync(file));
 }catch(e){send(res,{error:String(e)},500);}
});
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const base=`http://127.0.0.1:${server.address().port}`;
browsersPath();const pw=resolvePlaywright();assert.ok(pw);
let browser;const errors=[];let passed=0;
const check=(ok,message)=>{assert.ok(ok,message);passed++;};
try{
 browser=await pw.chromium.launch({headless:true,...launchArgs({gpu:'swiftshader'})});
 const context=await browser.newContext({viewport:{width:1100,height:760},recordVideo:{dir:out,size:{width:1100,height:760}}});
 context.setDefaultTimeout(10_000);
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));
 await page.goto(base+'/w/eden/');
 const row=name=>page.locator('[data-account-soul]').filter({has:page.getByText(name,{exact:true})});
 await page.getByRole('button',{name:'Retire Fern',exact:true}).waitFor();
 check((await row('Fern').textContent()).includes('Not in the world right now.'),'absent body is listed');
 check(!await page.getByText('Checking current account…',{exact:true}).count(),'V2 does not wait for legacy Me');
 // Actual standalone approval page sends a cross-tab invalidation. The world tab is not reloaded/focused.
 const pair=await context.newPage();pair.on('pageerror',e=>errors.push(e.message));
 await pair.goto(base+'/pair?code=BCDF-GHJK');
 await pair.getByLabel('Test person').fill('a');await pair.getByRole('button',{name:'Show the request'}).click();
 await pair.locator('#card').waitFor({state:'visible'}).catch(async e=>{console.log('pair diagnostic',await pair.locator('body').innerText(),errors);throw e;});
 await pair.getByRole('button',{name:/Approve this/}).click();
 await page.getByRole('button',{name:'Retire Clover',exact:true}).waitFor();
 check((await page.getByRole('navigation',{name:'Account names'}).textContent()).includes('Clover'),'approval updates navbar hook without reload');
 await page.screenshot({path:join(out,'account-souls.png')});
 // Cancel and confirm the ordinary retirement dialog, preserving other grants.
 page.once('dialog',d=>d.dismiss());await page.getByRole('button',{name:'Retire Clover',exact:true}).click();
 check(actions.length===0,'cancel sends no retirement');
 page.once('dialog',d=>{assert.match(d.message(),/Retire Clover for good/);return d.accept();});
 await page.getByRole('button',{name:'Retire Clover',exact:true}).click();
 await page.waitForFunction(()=>!document.querySelector('section')?.textContent?.includes('Clover'));
 check(actions.length===1&&actions[0].soul===grant(4),'only the confirmed absent Soul retired');
 check(a.map(r=>r.name).join(',')==='Fern,Oriel','other Souls retained');
 await page.getByRole('button',{name:'Retire Fern',exact:true}).waitFor();
 // Return refresh, failed/malformed reads and explicit retry.
 a.push({soul:grant(5),world:'eden',name:'Moss'});
 await page.evaluate(()=>window.dispatchEvent(new Event('focus')));
 await page.getByRole('button',{name:'Retire Moss',exact:true}).waitFor();passed++;
 mode='fail';await page.evaluate(()=>window.dispatchEvent(new Event('focus')));
 await page.getByRole('button',{name:'Try again',exact:true}).waitFor();
 check(await page.locator('[data-account-soul]').count()===0,'failed read supplies no controls from cache');
 mode='malformed';await page.getByRole('button',{name:'Try again',exact:true}).click();
 await page.getByRole('alert').waitFor();check(await page.locator('[data-account-soul]').count()===0,'malformed read supplies no controls');
 mode='ok';await page.getByRole('button',{name:'Try again',exact:true}).click();
 await page.getByRole('button',{name:'Retire Fern',exact:true}).waitFor();passed++;
 // A held old-account response must not populate a same-label replacement account or signed-out UI.
 mode='hold';const held=new Promise(r=>{heldRead=r;});await page.evaluate(()=>window.dispatchEvent(new Event('focus')));
 await page.getByText('Loading your Souls…',{exact:true}).waitFor();await held;
 await page.evaluate(()=>window.accountFixture.signIn('b'));
 await page.getByRole('button',{name:'Retire Bramble',exact:true}).waitFor();
 mode='ok';for(const release of hold.splice(0))release();
 await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
 check(!await page.getByRole('button',{name:'Retire Fern',exact:true}).count(),'late old-account response cannot restore old controls');
 check(!(await page.getByRole('navigation',{name:'Account names'}).textContent()).includes('Fern'),'same-label new account hides old navbar');
 await page.evaluate(()=>window.accountFixture.signIn(null));
 await page.getByRole('button',{name:'Sign in',exact:true}).waitFor();
 check(await page.locator('[data-account-soul]').count()===0,'signed out has no account rows');
 check((await page.getByRole('navigation',{name:'Account names'}).textContent())==='','signed out clears navbar');
 check((await page.locator('#owned').textContent())==='','signed out clears owned IDs');
 check(errors.length===0,`page errors: ${errors.join(';')}`);
 await context.close();
 writeFileSync(join(out,'result.json'),JSON.stringify({passed,retired:actions.length,remaining:a.map(r=>r.name),pageErrors:errors},null,2));
 console.log(JSON.stringify({passed,retired:actions.length,pageErrors:errors.length}));
}finally{for(const release of hold.splice(0))release();await browser?.close();await new Promise(r=>server.close(r));}
