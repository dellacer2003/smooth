import test from 'node:test';
import assert from 'node:assert/strict';
test('pass-through, independent gain, sink, mute, permission errors, cleanup', async()=>{
  const contexts=[],streams=[],notices=[];
  let listener,devicesChanged,failResume=false;
  globalThis.window={addEventListener(){}};
  globalThis.chrome={runtime:{id:'self',onMessage:{addListener:f=>listener=f},sendMessage:async m=>notices.push(m)}};
  Object.defineProperty(navigator,'mediaDevices',{value:{
    async getUserMedia(opts){
      assert.equal(opts.audio.mandatory.chromeMediaSource,'tab');
      assert.equal(opts.video,false);
      const track={stop(){this.stopped=true},addEventListener(type,f){this[type]=f}};
      const stream={active:true,getAudioTracks:()=>[track],getTracks:()=>[track]};
      streams.push(stream);
      return stream;
    },
    async enumerateDevices(){return [{kind:'audiooutput',deviceId:'one',label:'Speaker'},{kind:'audioinput',deviceId:'two',label:'Mic'}]},
    addEventListener(_,fn){devicesChanged=fn}
  }});
  globalThis.AudioContext=class {
    constructor(){contexts.push(this);this.sinkId='';this.state='running';this.connected=0;}
    async resume(){if(failResume)throw Error()}
    createGain(){return {gain:{setTargetAtTime:v=>{this.volume=v}},connect:()=>{this.connected++}}}
    createMediaStreamSource(){return {connect:gain=>gain}}
    async setSinkId(id){this.sinkId=id}
    async close(){this.closed=true}
  };
  await import('../extension/audio.js');
  const action=(key,op,value,muted=false)=>new Promise(reply=>listener({audio:true,key,op,value,muted},{id:'self'},reply));
  assert.deepEqual((await action('a','start','stream1')).route.labels,['Speaker']);
  await action('b','start','stream2');
  assert.equal(contexts[0].connected,1);
  const second={kind:'audiooutput',deviceId:'second',label:'Other'};
  const first={kind:'audiooutput',deviceId:'one',label:'Speaker'};
  const token=(await action('a','refresh')).route.tokens[0];
  navigator.mediaDevices.enumerateDevices=async()=>[second,first];
  const reordered=(await action('a','refresh')).route;
  assert.equal(reordered.tokens[1],token);
  assert.ok(!JSON.stringify(reordered).includes('"one"'));
  await action('a','gain',0.25);await action('a','sink',token);
  assert.equal(contexts[0].volume,0.25);assert.equal(contexts[0].sinkId,'one');
  assert.equal(contexts[1].volume,1);assert.equal(contexts[1].sinkId,'');
  await action('a','mute',true);
  assert.equal(contexts[0].volume,0);
  await action('a','mute',false);
  assert.equal(contexts[0].volume,0.25);
  assert.equal((await action('b','sink',7)).ok,false);
  await action('a','stop');
  assert.ok(contexts[0].closed && streams[0].getTracks()[0].stopped);
  assert.equal(notices[0].key,'a');
  const muted=(await action('c','start','stream3',true)).route;
  assert.equal(muted.muted,true);
  assert.equal(contexts[2].volume,0);
  await action('c','stop');
  await action('b','sink',(await action('b','refresh')).route.tokens[1]);
  navigator.mediaDevices.enumerateDevices=async()=>[];
  assert.equal((await action('b','sink',token)).ok,false);
  await devicesChanged();
  assert.equal(notices[2].error,true);
  failResume=true;
  assert.equal((await action('c','start','stream3')).ok,false);
  assert.ok(contexts[3].closed && streams[3].getTracks()[0].stopped);
});
