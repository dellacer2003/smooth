// An explicit integration for the local demo only. No injection into meeting sites.
if (location.origin==='http://127.0.0.1:8765' && location.pathname==='/') {
  window.addEventListener('message', e=>{
    if(e.origin!==location.origin || e.source!==window || e.data?.type!=='smooth-mic-state')return;
    const {stop,labels,index,sending,error}=e.data;
    chrome.runtime.sendMessage({site:true,stop,labels,index,sending,error}).catch(()=>{});
  });
  chrome.runtime.onMessage.addListener((m,from,reply)=>{
    if(from.id!==chrome.runtime.id || !m.site || !['input','send'].includes(m.op))return;
    window.postMessage({type:'smooth-mic-command',op:m.op,value:m.value},location.origin);
    reply(true);
  });
}
