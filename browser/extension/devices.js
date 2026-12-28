import {tr} from './locale.js';
document.querySelector('button').onclick=async()=>{
  try{
    const stream=await navigator.mediaDevices.getUserMedia({audio:true,video:false});
    stream.getTracks().forEach(t=>t.stop());
    await chrome.runtime.sendMessage({refreshDevices:true});
    window.close();
  }catch{document.querySelector('p').textContent=tr('Could not change audio')}
};
