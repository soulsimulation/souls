import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,mkdirSync,readFileSync,writeFileSync,rmSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {connect} from 'node:net';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';

// The local harnesses that start gatewayd on a port it chooses (`--listen 127.0.0.1:0`), with its output and its
// diagnostics in one log, then wait for its "listening <addr>" line and read the address from it. Each wait and read
// is run here exactly as the script writes it: the lines after the gateway's start, with no world or native binary.
const root=fileURLToPath(new URL('../../',import.meta.url));
const scripts=['v2/tools/bench/stage2a/rung.sh','v2/tools/bench/stage2a/served-drill.sh','v2/tools/soak/soak.sh'];
const readers=Object.fromEntries(scripts.map(path=>{
  const lines=readFileSync(join(root,path),'utf8').split('\n');
  const start=lines.findIndex(line=>line.trim()==='GP=$!');
  assert.ok(start>0,`${path} starts the gateway`);
  const reader=[];
  for(const line of lines.slice(start+1)){if(!/^(#|for _ in |ADDR=|\[ -n "\$ADDR" \]|done$)/.test(line.trim()))break;reader.push(line);}
  assert.ok(reader.some(line=>line.includes('ADDR=')),`${path} reads the gateway's address`);
  return [path,reader.join('\n')];
}));

function fixture(t){
  const parent=join(root,'.local/gateway-listen-readers');mkdirSync(parent,{recursive:true});
  const dir=mkdtempSync(join(parent,'fixture-'));t.after(()=>rmSync(dir,{recursive:true,force:true}));return dir;
}
// The address each script settles on for a finished log (`sleep` does nothing, so a log without one ends the wait at
// once instead of in 60 s; the bound is the script's own).
function addr(t,path,log){
  const dir=fixture(t);if(log!==undefined)writeFileSync(join(dir,'gw.log'),log);
  const result=spawnSync('bash',['-c',`D=$1 OUT=$1\nsleep() { :; }\n${readers[path]}\nprintf %s "$ADDR"`,'reader-fixture',dir],{encoding:'utf8',timeout:5000});
  assert.equal(result.error,undefined);assert.equal(result.status,0,result.stderr);return result.stdout;
}
const each=(name,body)=>{for(const path of scripts)test(`${path}: ${name}`,t=>body(t,path));};

each('reads the bare announcement',(t,path)=>{
  assert.equal(addr(t,path,'gatewayd: entries ready\nlistening 127.0.0.1:23086\ngatewayd: the world is reachable\n'),'127.0.0.1:23086');
});
each('reads the announcement after a diagnostic written earlier on its line',(t,path)=>{
  // eprintln! writes a line in pieces on the unbuffered stderr; the announcement is one write on stdout (#8586)
  assert.equal(addr(t,path,'gatewayd: the world is reachablelistening 127.0.0.1:23086\n; 0 unanswered intents sent again\n'),'127.0.0.1:23086');
  assert.equal(addr(t,path,'gatewayd: agents-not-acknowledged (listening 127.0.0.1:41234\nConnectionRefused)\n'),'127.0.0.1:41234');
});
each('refuses malformed announcements',(t,path)=>{
  for(const line of ['listening 127.0.0.1:','listening 127.0.0.1:0','listening 127.0.0.1:023086','listening 127.0.0.1:2308600',
    'listening 127.0.0.1:23086 extra','listening 127.0.0.2:23086','listening [::1]:23086','listening127.0.0.1:23086','listening '])
    assert.equal(addr(t,path,`${line}\n`),'',line);
});
each('waits for and reads the same announcement, never an earlier malformed one',(t,path)=>{
  assert.equal(addr(t,path,'listening 127.0.0.1:\ngatewayd: x listening 127.0.0.1:5 extra\nlistening 127.0.0.1:5000\n'),'127.0.0.1:5000');
});
each('refuses unrelated output and a missing announcement or log',(t,path)=>{
  assert.equal(addr(t,path,'gatewayd: uploads ready\ngatewayd: {"listening":true}\norigin 4000\n'),'');
  assert.equal(addr(t,path,''),'');
  assert.equal(addr(t,path,undefined),'');
});

// A fake local start: a stand-in gateway binds a port of its own choosing on loopback, writes the start of a
// diagnostic, then (after the script has polled at least once) its announcement and the rest of the diagnostic.
// The script's wait, with its real sleep, must come back with the address that is actually served.
const fake=`const fs=require('fs');fs.writeSync(2,'gatewayd: the world is reachable');
const s=require('net').createServer(c=>c.end('fake-gateway')).listen(0,'127.0.0.1',()=>setTimeout(()=>{
fs.writeSync(1,'listening 127.0.0.1:'+s.address().port+'\\n');fs.writeSync(2,'; 0 unanswered intents sent again\\n');},1500));
setTimeout(()=>process.exit(0),20000);`;
each('a fake local start is read at the endpoint it serves',async(t,path)=>{
  const dir=fixture(t);writeFileSync(join(dir,'fake.cjs'),fake);
  const result=spawnSync('bash',['-c',`D=$1 OUT=$1\nnode fake.cjs > "$1/gw.log" 2>&1 &\nGP=$!\necho $GP > "$1/fake.pid"\n${readers[path]}\nprintf %s "$ADDR"`,
    'fake-start',dir],{cwd:dir,encoding:'utf8',timeout:15000});
  const pid=Number(readFileSync(join(dir,'fake.pid'),'utf8'));t.after(()=>{if(pid>0)try{process.kill(pid);}catch{}});
  assert.equal(result.error,undefined);assert.equal(result.status,0);
  assert.match(result.stdout,/^127\.0\.0\.1:[1-9][0-9]*$/);
  const port=Number(result.stdout.split(':')[1]);
  const said=await new Promise((resolve,reject)=>{const c=connect(port,'127.0.0.1');let got='';
    c.on('data',d=>{got+=d;});c.on('end',()=>resolve(got));c.on('error',reject);});
  assert.equal(said,'fake-gateway');
});
