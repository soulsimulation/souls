import test from 'node:test';import assert from 'node:assert/strict';import {judge as judgeAll,GOD_CHECKS,APPROVE_SCENARIOS,WINDOW_CHECKS} from './v7-receipt.mjs';
const approve={scenarios:APPROVE_SCENARIOS.map(name=>({name,ok:true,firstAt:300,lapses:0,end:{onTop:true,status:'pending'}}))};
const win={steps:WINDOW_CHECKS.map(id=>({name:`${id} a check`,ok:true}))};
const judge=(a)=>judgeAll({approve,window:win,...a});
const fresh={runs:[1,2].map(d=>({dpr:d,created:'http://x/worlds/w/a',geometry:{canvasCss:[1352,780]},errors:[],input:{drag:true,wheel:true},joinLine:'ok'}))};
const god={steps:GOD_CHECKS.map(id=>({name:`${id} a check`,ok:true}))};
test('passes a healthy walk',()=>assert.equal(judge({fresh,god}).status,'pass'));
test('the God modal e2e: a failed or missing check, or its exit code, fails V7',()=>{
  assert.equal(judge({fresh}).status,'fail');
  assert.equal(judge({fresh,god:{steps:god.steps.slice(1)}}).status,'fail');
  assert.equal(judge({fresh,god:{steps:god.steps.map((x,i)=>i===5?{...x,ok:false}:x)}}).status,'fail');
  assert.equal(judge({fresh,god,rcGod:1}).status,'fail');
});
test('fails on page error, missing run, bad dpr, dead input',()=>{
  assert.equal(judge({god,fresh:{runs:fresh.runs.slice(1)}}).status,'fail');
  assert.equal(judge({god,fresh:{runs:fresh.runs.map((r,i)=>i?r:{...r,errors:['boom']})}}).status,'fail');
  assert.equal(judge({god,fresh:{runs:fresh.runs.map(r=>({...r,geometry:{canvasCss:[200,100]}}))}}).status,'fail');
  assert.equal(judge({god,fresh:{runs:fresh.runs.map(r=>({...r,input:{}}))}}).status,'fail');
  assert.equal(judge({fresh,god,rcNew:1}).status,'fail');
});
test('lane HF: the approval-link walk must be there and pass, every scenario',()=>{
  assert.equal(judge({fresh,god}).status,'pass');
  assert.equal(judge({fresh,god,approve:null}).status,'fail');
  assert.equal(judge({fresh,god,approve:{scenarios:approve.scenarios.slice(1)}}).status,'fail');
  assert.equal(judge({fresh,god,approve:{scenarios:approve.scenarios.map((x,i)=>i===0?{...x,ok:false,lapses:33}:x)}}).status,'fail');
  assert.equal(judge({fresh,god,rcApprove:1}).status,'fail');
});
test('lane PUX: the in-window walk must be there and pass, every check',()=>{
  assert.equal(judge({fresh,god}).status,'pass');
  assert.equal(judge({fresh,god,window:null}).status,'fail');
  assert.equal(judge({fresh,god,window:{steps:win.steps.slice(1)}}).status,'fail');
  assert.equal(judge({fresh,god,window:{steps:win.steps.map((x,i)=>i===3?{...x,ok:false}:x)}}).status,'fail');
  assert.equal(judge({fresh,god,rcWindow:1}).status,'fail');
});
