import test from 'node:test';
import assert from 'node:assert/strict';
function event(){
  const callbacks=[];
  return {addListener(fn){callbacks.push(fn)},emit(...args){for(const cb of callbacks)cb(...args)}};
}
const flush=()=>new Promise(resolve=>setImmediate(resolve));
test('two tabs, stale actions, mute retention, permission revocation and disconnect',async()=>{
  const tabs=[{id:4,title:'same',audible:true},{id:6,title:'same',audible:true},{id:7,incognito:true,audible:true}];
  const writes=[],updates=[];
  const port={onMessage:event(),onDisconnect:event(),postMessage:m=>writes.push(m)};
  let titles=true;
  globalThis.chrome={
    runtime:{id:'self',getURL:x=>'local/'+x,connectNative:()=>port,onMessage:event(),onInstalled:event(),onStartup:event()},
    tabs:{get:async id=>tabs.find(t=>t.id===id),query:async()=>tabs,update:async(id,{muted})=>{updates.push(id);Object.assign(tabs.find(t=>t.id===id),{mutedInfo:{muted},audible:!muted})},onUpdated:event(),onReplaced:event(),onRemoved:event()},
    permissions:{contains:async()=>titles,onRemoved:event(),onAdded:event()},
    offscreen:{hasDocument:async()=>false}
  };
  await import('../extension/worker.js');
  chrome.runtime.onStartup.emit();await flush();
  const [a,b]=writes.at(-1).tabs;
  assert.equal(writes.at(-1).tabs.length,2);
  assert.notEqual(a.key,b.key);
  const mute=key=>port.onMessage.emit({version:1,key,action:{op:'mute',value:true}});
  mute(a.key);await flush();
  assert.deepEqual(updates,[4]);
  assert.ok(writes.at(-1).tabs[0].muted);
  titles=false;
  chrome.permissions.onRemoved.emit();await flush();
  assert.equal(writes.at(-1).tabs[1].title,'');
  chrome.tabs.onUpdated.emit(6,{status:'loading'});await flush();
  mute(b.key);await flush();
  assert.deepEqual(updates,[4]);
  const steps=[];
  chrome.offscreen.createDocument=async()=>{steps.push('create')};
  chrome.tabCapture={getMediaStreamId:async ({targetTabId})=>{steps.push(targetTabId);return 'stream'}};
  tabs[1].mutedInfo={muted:true};
  chrome.runtime.sendMessage=async msg=>{
    if(msg.op==='start')assert.equal(msg.muted,true);
    steps.push([msg.op,msg.value]);
    return {ok:true,route:{gain:1,muted:msg.op==='mute'?msg.value:msg.muted,labels:[],index:0}};
  };
  port.onMessage.emit({version:1,key:a.key,action:{op:'start'}});
  assert.deepEqual(steps,[]);
  const result=await new Promise(resolve=>chrome.runtime.onMessage.emit(
    {popup:true,id:6,op:'start'},{id:'self',url:'local/popup.html'},resolve));
  assert.ok(result);
  assert.deepEqual(steps,['create',6,['start','stream']]);
  await flush();
  assert.equal(writes.at(-1).tabs[1].gain,1);
  assert.equal(writes.at(-1).tabs[1].muted,true);
  const key=writes.at(-1).tabs[1].key;
  port.onMessage.emit({version:1,key,action:{op:'mute',value:false}});await flush();
  assert.equal(tabs[1].mutedInfo.muted,false);
  mute(key);await flush();
  assert.equal(tabs[1].mutedInfo.muted,true);
  port.onDisconnect.emit();await flush();
  assert.equal(tabs[1].mutedInfo.muted,true);
  assert.equal(steps.at(-1)[0],'stop');
  mute(a.key);await flush();
  assert.deepEqual(updates,[4,6,6]);
});
