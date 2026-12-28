export function locale(code, catalogs) {
  const tag=code.toLowerCase().replaceAll('_','-');
  if (tag.startsWith('zh')) return /hant|tw|hk|mo/.test(tag)?'zh-tw':'zh-cn';
  return Object.hasOwn(catalogs,tag.split('-')[0])?tag.split('-')[0]:'en';
}
export const clean = s => [...String(s??'').replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g,' ')].slice(0,92).join('');
export function visible(tab, state) {
  return !tab.incognito && (tab.audible || state?.pinned || state?.route || state?.site || state?.error || (tab.mutedInfo?.muted && state?.seen));
}
export function snapshot(tab,state,titles) {
  const route=state.route, site=state.site;
  return {
    key:state.key,title:titles?clean(tab.title):'',audible:!!tab.audible,
    muted:!!(route?.muted || tab.mutedInfo?.muted),
    gain:route?.gain??null,sinks:route?.labels??[],sinkKeys:route?.tokens??[],sink:route?.index??0,
    inputs:site?.labels??[],input:site?.index??0,sending:site?.sending??null,
    error:!!state.error
  };
}
export function validAction(a,state) {
  if(!a) return false;
  switch(a.op) {
    case 'mute':return typeof a.value==='boolean';
    case 'focus':return true;
    case 'gain':return !!state.route && Number.isFinite(a.value) && a.value>=0 && a.value<=1;
    case 'sink':return !!state.route && typeof a.value==='string' &&
      (a.value==='' || !!state.route.tokens?.includes(a.value));
    case 'input': {
      const target=state.site;
      return !!target && Number.isInteger(a.value) && a.value>=0 && a.value<=target.labels.length;
    }
    case 'send':return !!state.site && typeof a.value==='boolean';
    case 'stop':return !!state.route;
    default:return false;
  }
}
