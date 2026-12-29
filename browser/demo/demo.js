// Loopback peers only. No recording, playback, signaling server or STUN server.
const $=id=>document.getElementById(id);
let call, queue=Promise.resolve();
const post=data=>window.postMessage({type:'smooth-mic-state',...data},location.origin);
function report(c,error=false){
  if(call!==c)return;
  const index=c.devices.findIndex(d=>d.deviceId===c.track.getSettings().deviceId)+1;
  $('state').textContent=(error?'⚠ ':'')+(c.track.enabled?'🎙 ':'🔇 ')+c.track.label;
  $('silence').textContent=c.track.enabled?'🎙 ⏸':'🎙 ▶';
  post({labels:c.devices.map(d=>d.label),index,sending:c.track.enabled,error});
}
function stop(){
  const c=call;
  call=null;
  c?.track?.stop();
  c?.a.close();c?.b.close();
  $('start').disabled=false;
  $('stop').disabled=$('silence').disabled=true;
  $('state').textContent='—';
  post({stop:true});
}
async function change(c,id){
  const stream=await navigator.mediaDevices.getUserMedia({audio:id?{deviceId:{exact:id}}:true,video:false});
  const next=stream.getAudioTracks()[0];
  try{
    if(call!==c)return;
    next.enabled=c.track?.enabled??false;
    if(c.sender)await c.sender.replaceTrack(next);
    else c.sender=c.a.addTrack(next,stream);
    if(call!==c)return;
    c.track?.stop();
    c.track=next;
    next.onended=()=>{if(call===c && c.track===next)stop()};
  }finally{if(c.track!==next)next.stop()}
}
$('start').onclick=async()=>{
  $('start').disabled=true;
  $('stop').disabled=false;
  const c=call={a:new RTCPeerConnection(),b:new RTCPeerConnection()};
  try{
    for(const [a,b] of [[c.a,c.b],[c.b,c.a]])a.onicecandidate=e=>{if(e.candidate)b.addIceCandidate(e.candidate).catch(()=>{})};
    await change(c);
    if(c!==call)return;
    await c.a.setLocalDescription(await c.a.createOffer());
    await c.b.setRemoteDescription(c.a.localDescription);
    await c.b.setLocalDescription(await c.b.createAnswer());
    await c.a.setRemoteDescription(c.b.localDescription);
    c.devices=(await navigator.mediaDevices.enumerateDevices()).filter(d=>d.kind==='audioinput'&&d.deviceId!=='default'&&d.deviceId!=='communications').slice(0,32);
    if(c!==call)return;
    $('silence').disabled=false;
    report(c);
  }catch{if(c===call){stop();$('state').textContent='⚠'}}
};
$('silence').onclick=()=>{call.track.enabled=!call.track.enabled;report(call)};
$('stop').onclick=stop;
window.addEventListener('pagehide',stop);
window.addEventListener('message',e=>{
  const c=call;
  if(!c?.devices || e.origin!==location.origin || e.source!==window || e.data?.type!=='smooth-mic-command')return;
  const {op,value}=e.data;
  queue=queue.then(async()=>{
    if(c!==call)return;
    if(op==='send' && typeof value==='boolean')c.track.enabled=value;
    if(op==='input' && Number.isInteger(value) && value>=0 && value<=c.devices.length)
      await change(c,value?c.devices[value-1].deviceId:undefined);
    report(c);
  }).catch(()=>report(c,true));
});
