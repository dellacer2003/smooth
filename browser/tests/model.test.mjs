import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {messages} from '../extension/messages.js';
import {clean,visible,locale,snapshot,validAction} from '../extension/model.js';
const read=path=>readFileSync(new URL(path,import.meta.url),'utf8');
test('all languages and regional variants',()=>{
  assert.equal(Object.keys(messages).length,40);
  for(const [lang,labels] of Object.entries(messages)){
    assert.equal(locale(lang,messages),lang);
    assert.deepEqual(Object.keys(labels),Object.keys(messages.en));
  }
  for(const [tag,want] of [['zh-HK','zh-tw'],['zh-Hans','zh-cn'],['pt-BR','pt'],['vi-VN','vi'],['sv-SE','sv'],['ar-SA','ar'],['xx','en']])assert.equal(locale(tag,messages),want);
  for(const file of ['popup.html','popup.js','devices.html','devices.js','locale.js']){
    for(const match of read('../extension/'+file).matchAll(/(?:data-label="|tr\(')([^'"]+)/g))assert.ok(messages.en[match[1]]);
  }
});
test('no URLs, no titles unless explicitly enabled, no private tabs',()=>{
  const tab={url:'https://private',id:3,title:'private',audible:true};
  const s={key:'opaque'};
  assert.equal(visible(tab,s),true);
  assert.equal(visible({...tab,incognito:true},s),false);
  assert.equal(JSON.stringify(snapshot(tab,s,false)).includes('private'),false);
  assert.equal(snapshot(tab,s,true).title,'private');
  assert.equal(snapshot(tab,s,true).sending,null);
  assert.equal(clean('x\n\u202ey'),'x  y');
  assert.ok(visible({mutedInfo:{muted:true}},{seen:true}));
});
test('capability checks keep playback separate from microphone control',()=>{
  const route={labels:['A','B'],tokens:['left','right']};
  assert.ok(validAction({op:'sink',value:'right'},{route}));
  assert.ok(!validAction({op:'sink',value:1},{route}));
  assert.ok(!validAction({op:'sink',value:'gone'},{route}));
  for(const [op,value] of [['gain',NaN],['gain',1.1],['sink',3],['sink',-1],['input',0],['send',true],['eval',1]])assert.equal(validAction({op,value},{route}),false);
  assert.ok(validAction({op:'input',value:1},{site:route}));
  assert.ok(!validAction({op:'gain',value:0.5},{site:route}));
});
test('host and extension agree on one pinned origin',()=>{
  const manifest=JSON.parse(read('../extension/manifest.json'));
  const id=createHash('sha256').update(Buffer.from(manifest.key,'base64')).digest('hex').slice(0,32).replace(/./g,d=>String.fromCharCode(97+parseInt(d,16)));
  for(const path of ['../register.ps1','../../crates/shell/src/bin/smooth-audio-host.rs'])assert.ok(read(path).includes('chrome-extension://'+id+'/'));
  assert.equal(manifest.incognito,'not_allowed');
  assert.ok(!manifest.permissions.includes('tabs'));
});
