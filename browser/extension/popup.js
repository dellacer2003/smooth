import {tr} from './locale.js';
const $=id=>document.getElementById(id);
const [tab]=await chrome.tabs.query({active:true,currentWindow:true});
const call=(op,value)=>chrome.runtime.sendMessage({popup:true,id:tab.id,op,value});
function error(){document.querySelector('p').textContent=tr('Could not change audio');}
async function show(){
  const s=await call('state');
  $('connect').disabled=!!s.connected;
  $('connect').textContent=tr(s.connected?'Connected':'Connect');
  $('route').disabled=!s.connected || !!tab.incognito;
  $('route').textContent=tr(s.route?'Stop routing':'Route tab audio');
  $('controls').hidden=!s.route;
  if(s.route){
    $('speaker').replaceChildren(...[tr('Default device'),...s.route.labels].map((l,i)=>new Option(l,i?s.route.tokens[i-1]:'')));
    $('speaker').value=s.route.tokens[s.route.index-1]??'';
    $('gain').value=s.route.gain;
  }
  $('pin').checked=!!s.pinned;
  $('titles').checked=await chrome.permissions.contains({permissions:['tabs']});
  if(s.error)error();
}
$('connect').onclick=async()=>{await call('connect');setTimeout(show,350)};
$('pin').onchange=e=>call('pin',e.target.checked);
$('titles').onchange=async e=>{
  const permission={permissions:['tabs']};
  if(e.target.checked)await chrome.permissions.request(permission);
  else await chrome.permissions.remove(permission);
  await call('refresh');await show();
};
$('devices').onclick=()=>chrome.tabs.create({url:chrome.runtime.getURL('devices.html')});
$('route').onclick=async()=>{
  $('route').disabled=true;
  try{
    const active=!$('controls').hidden;
    if(!await call(active?'stop':'start'))error();
  }catch{error()}
  await show();
};
$('speaker').onchange=async e=>{await call('sink',e.target.value);await show()};
$('gain').oninput=e=>call('gain',+e.target.value);
show().catch(error);
