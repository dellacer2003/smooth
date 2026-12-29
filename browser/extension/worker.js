import {clean,snapshot,validAction,visible} from './model.js';

const states=new Map();
const browser=/Edg\//.test(navigator.userAgent)?'Edge':'Chrome';
const extensionURL=path=>chrome.runtime.getURL(path);
let native, revision=0, opening;
function stateFor(id) {
  if(!states.has(id))states.set(id,{key:crypto.randomUUID()});
  return states.get(id);
}
async function publish(){
  const rev=++revision;
  if(!native)return;
  const [all,titles]=await Promise.all([chrome.tabs.query({}),chrome.permissions.contains({permissions:['tabs']})]);
  if(!native || rev!==revision)return;
  const tabs=[];
  for(const tab of all){
    if(!visible(tab,states.get(tab.id)))continue;
    const state=stateFor(tab.id);
    state.seen=true;
    const entry=snapshot(tab,state,titles);
    if(JSON.stringify(entry).length>32000)continue;
    tabs.push(entry);
    if(new TextEncoder().encode(JSON.stringify(tabs)).length>240000){tabs.pop();break;}
    if(tabs.length===64)break;
  }
  native.postMessage({version:1,browser,tabs});
}
function connect(){
  if(native)return;
  const port=chrome.runtime.connectNative('org.smooth.audio');
  native=port;
  port.onMessage.addListener(msg=>{
    if(port!==native || msg.version!==1)return;
    for(const [id,s] of states){
      if(s.key===msg.key && validAction(msg.action,s))run(id,s,msg.action);
    }
  });
  port.onDisconnect.addListener(()=>{
    void chrome.runtime.lastError;
    if(port!==native)return;
    native=null;
    for(const [id,s] of states) if(s.route)release(id,s);
    closeAudio();
  });
  publish();
}

const audio=(id,s,a)=>chrome.runtime.sendMessage({audio:true,id,key:s.key,...a});
async function ensureAudio(){
  if(opening)return opening;
  if(await chrome.offscreen.hasDocument())return;
  opening??=chrome.offscreen.createDocument({url:'audio.html',reasons:['USER_MEDIA'],justification:'Smooth Audio'}).finally(()=>{opening=null});
  await opening;
}
async function closeAudio(){
  if(await chrome.offscreen.hasDocument() && ![...states.values()].some(s=>s.route||s.starting)){
    await chrome.offscreen.closeDocument().catch(()=>{});
  }
}
async function release(id,s){
  s.route=null;
  await audio(id,s,{op:'stop'}).catch(()=>{});
  await closeAudio();
}
async function run(id,s,a) {
  try{
    if(states.get(id)!==s || !native)return false;
    s.error=false;
    if(a.op==='pin'){
      s.pinned=a.value===true;
    }else if(a.op==='focus'){
      const tab=await chrome.tabs.update(id,{active:true});
      await chrome.windows.update(tab.windowId,{focused:true});
    }else if(a.op==='mute' && !s.route){
      await chrome.tabs.update(id,{muted:a.value});
    }else if(a.op==='input' || a.op==='send'){
      if(!s.documentId)throw Error();
      const ok=await chrome.tabs.sendMessage(id,{site:true,op:a.op,value:a.value},{documentId:s.documentId});
      if(!ok)throw Error();
    }else if(a.op==='stop'){
      await release(id,s);
    }else{
      if(a.op==='start'){
        s.starting=true;
        await ensureAudio();
        if(!native || states.get(id)!==s)throw Error();
        // Request the short-lived ID here so the offscreen page can redeem it
        // even if the popup closes during startup (Chromium 116+).
        const tab=await chrome.tabs.get(id);
        if(tab.incognito || states.get(id)!==s)throw Error();
        a.muted=!!tab.mutedInfo?.muted;
        a.value=await chrome.tabCapture.getMediaStreamId({targetTabId:id});
      }
      if(!native || states.get(id)!==s)throw Error();
      if(a.op==='mute' && !a.external){
        // Keep the browser's own mute flag in sync so a disconnect or stop
        // cannot make a muted tab resume audibly.
        await chrome.tabs.update(id,{muted:a.value});
        if(states.get(id)!==s || !native)throw Error();
      }
      const result=await audio(id,s,a);
      if(!result?.ok)throw Error();
      if(!native || states.get(id)!==s){await release(id,s);return false;}
      s.route=result.route;
      if(a.op==='start' && s.pendingMute!==undefined && s.pendingMute!==s.route.muted){
        await run(id,s,{op:'mute',value:s.pendingMute,external:true});
      }
    }
    return true;
  }catch{
    s.error=true;
    if(a.op==='start')await release(id,s);
    return false;
  }finally{
    if(a.op==='start'){s.starting=false;delete s.pendingMute;if(!s.route)closeAudio();}
    publish();
  }
}
function forget(id){
  const old=states.get(id);
  states.delete(id);
  if(old?.route||old?.starting)release(id,old);
  publish();
}
chrome.tabs.onRemoved.addListener(forget);
chrome.tabs.onReplaced.addListener((added,removed)=>forget(removed));
chrome.tabs.onUpdated.addListener((id,delta)=>{
  if(delta.status==='loading'){forget(id);return;}
  if(delta.mutedInfo){
    const s=states.get(id);
    if(s?.starting)s.pendingMute=delta.mutedInfo.muted;
    else if(s?.route)run(id,s,{op:'mute',value:delta.mutedInfo.muted,external:true});
  }
  if('audible' in delta || 'mutedInfo' in delta || 'title' in delta)publish();
});
chrome.permissions.onRemoved.addListener(publish);
chrome.permissions.onAdded.addListener(publish);
chrome.runtime.onMessage.addListener((msg,from,reply)=>{
  if(from.id!==chrome.runtime.id)return;
  if(msg.deviceChange && from.url===extensionURL('audio.html')){
    for(const [id,s] of states)if(s.route)run(id,s,{op:'refresh'});
  }else if(msg.ended && from.url===extensionURL('audio.html')){
    const state=states.get(msg.id);
    if(state?.key===msg.key){state.route=null;state.error=!!msg.error;publish();closeAudio();}
  }else if(msg.popup && from.url===extensionURL('popup.html')){
    const s=stateFor(msg.id);
    if(msg.op==='connect')connect();
    if(msg.op==='refresh')publish();
    if(msg.op==='state')reply({connected:!!native,route:s.route,error:s.error,pinned:!!s.pinned});
    else if(msg.op==='pin'||msg.op==='start'||validAction(msg,s)){
      run(msg.id,s,{op:msg.op,value:msg.value}).then(reply);
      return true;
    }else reply(true);
  }else if(msg.refreshDevices && from.url===extensionURL('devices.html')){
    for(const [id,s] of states)if(s.route)run(id,s,{op:'refresh'});
    reply(true);
  }else if(msg.site && from.tab && !from.tab.incognito && from.frameId===0 && from.origin==='http://127.0.0.1:8765'){
    const s=stateFor(from.tab.id);
    if(msg.stop){s.site=null;}
    else if(Array.isArray(msg.labels) && Number.isInteger(msg.index) && msg.index>=0 && msg.index<=Math.min(32,msg.labels.length) && typeof msg.sending==='boolean'){
      s.site={labels:msg.labels.slice(0,32).map(clean),index:msg.index,sending:msg.sending};
      s.documentId=from.documentId;
      s.error=!!msg.error;
    }
    publish();
  }
});
chrome.runtime.onStartup.addListener(connect);
chrome.runtime.onInstalled.addListener(connect);
