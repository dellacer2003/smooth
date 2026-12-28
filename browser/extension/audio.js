import {clean} from './model.js';
const routes=new Map(), queues=new Map();
const stopTracks=stream=>stream?.getTracks().forEach(t=>t.stop());
async function stop(key,error=false){
  const r=routes.get(key);
  if(!r)return;
  routes.delete(key);
  stopTracks(r.stream);
  await r.ctx.close().catch(()=>{});
  chrome.runtime.sendMessage({ended:true,key,id:r.id,error}).catch(()=>{});
}
async function devices(r){
  const all=await navigator.mediaDevices.enumerateDevices();
  r.sinks=typeof r.ctx.setSinkId==='function'?
    all.filter(d=>d.kind==='audiooutput'&& d.deviceId && d.deviceId!=='default' && d.label).slice(0,32).map(d=>({
      deviceId:d.deviceId,label:d.label,
      // The browser's deviceId stays in the offscreen document.
      token:r.sinks?.find(old=>old.deviceId===d.deviceId)?.token??crypto.randomUUID()
    })):[];
}
async function create({key,id,value,muted}){
  if(routes.has(key))throw Error();
  const stream=await navigator.mediaDevices.getUserMedia({
    audio:{mandatory:{chromeMediaSource:'tab',chromeMediaSourceId:value}},video:false
  });
  let ctx;
  try{
    ctx=new AudioContext();
    const gain=ctx.createGain();
    gain.gain.value=muted?0:1;
    ctx.createMediaStreamSource(stream).connect(gain).connect(ctx.destination);
    await ctx.resume();
    if(ctx.state!=='running'||!stream.active)throw Error();
    const r={id,stream,ctx,gain,volume:1,muted:!!muted};
    await devices(r);
    routes.set(key,r);
    stream.getAudioTracks()[0].addEventListener('ended',()=>stop(key));
  }catch(e){
    stopTracks(stream);
    await ctx?.close().catch(()=>{});
    throw e;
  }
}
async function command(m){
  const {key,op,value}=m;
  if(op==='stop'){await stop(key);return {ok:true}}
  if(op==='start')await create(m);
  const r=routes.get(key);
  if(!r)throw Error();
  if(op==='refresh')await devices(r);
  if(op==='gain')r.volume=Math.min(1,Math.max(0,value));
  if(op==='mute')r.muted=value;
  if(op==='sink'){
    await devices(r);
    const id=value===''?'':r.sinks.find(d=>d.token===value)?.deviceId;
    if(id===undefined)throw Error();
    await r.ctx.setSinkId(id);
  }
  r.gain.gain.setTargetAtTime(r.muted?0:r.volume,r.ctx.currentTime,0.01);
  return {ok:true,route:{gain:r.volume,muted:r.muted,tokens:r.sinks.map(d=>d.token),labels:r.sinks.map(d=>clean(d.label)),index:r.sinks.findIndex(d=>d.deviceId===r.ctx.sinkId)+1}};
}
navigator.mediaDevices.addEventListener('devicechange',async()=>{
  const devices=await navigator.mediaDevices.enumerateDevices();
  for(const [key,r] of routes){
    if(r.ctx.sinkId && !devices.some(d=>d.deviceId===r.ctx.sinkId))await stop(key,true);
  }
  chrome.runtime.sendMessage({deviceChange:true}).catch(()=>{});
});
chrome.runtime.onMessage.addListener((m,from,reply)=>{
  if(!m.audio || from.id!==chrome.runtime.id || from.tab)return;
  const next=(queues.get(m.key)??Promise.resolve()).then(()=>command(m)).then(reply,()=>reply({ok:false}));
  queues.set(m.key,next);
  next.finally(()=>{if(queues.get(m.key)===next)queues.delete(m.key)});
  return true;
});
window.addEventListener('pagehide',()=>{for(const r of routes.values())stopTracks(r.stream)});
