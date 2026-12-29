import {messages} from './messages.js';
import {locale} from './model.js';
const selected=localStorage.getItem('language');
const lang=Object.hasOwn(messages,selected)?selected:locale(chrome.i18n.getUILanguage(),messages);
document.documentElement.lang=lang;
document.documentElement.dir=['ar','fa'].includes(lang)?'rtl':'ltr';
export const tr = key => messages[lang][key];
for (const el of document.querySelectorAll('[data-label]')) el.textContent=tr(el.dataset.label);
const selector=document.getElementById('language');
if(selector){
  selector.add(new Option(tr('Auto'),''));
  for(const [code,labels] of Object.entries(messages))selector.add(new Option(labels.name,code));
  selector.value=selected||'';
  selector.onchange=()=>{
    localStorage.setItem('language',selector.value);
    location.reload();
  };
}
