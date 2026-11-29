/* Television fixture tests for external listings and native HDMI operations. */
const {fixture,equal}=require('./freeview.js');
(async()=>{
 const f=fixture();await f.run('refreshGuide(true)');
 /* Unpaired tune never reaches the denied direct Luna tuner (the direct tuning issue). */
 equal((await f.run('televisionRequest(["tv","tune","1"])')).includes('Connect TV control'),true);
 equal(f.calls.some(c=>/openChannel/.test(c.uri)),false);
 /* Paired control lowers the direct tuning caprichio policy and tunes through it. */
 f.run('window.GoyaWebosControl={contract:"test",create:function(o){return {request:function(op,arg){return call(op==="tune"?"ssap://tv/openChannel":"ssap://tv/"+op,arg);}};}};');
 f.run('CONFIG.control={endpoint:"ws://127.0.0.1:3000",tunePolicy:{contract:"goya.media.tuning.peer_relay.v1",maxChannelNumber:9999,maxPending:8,serialized:true}};');
 f.run('control=window.GoyaWebosControl.create(CONFIG.control);');
 f.service(async()=>({returnValue:true}));
 await f.run('televisionRequest(["tv","tune","1"])');equal(f.calls.at(-1).params.channelNumber,'1');
 f.run('channels[0].channelNumber="10000";');equal((await f.run('televisionRequest(["tv","tune","1"])')).includes('channel bound'),true);
 f.run('channels[0].channelNumber="1";');
 let releaseTune;f.service(()=>new Promise(r=>{releaseTune=r;}));
 const pendingTune=f.run('televisionRequest(["tv","tune","1"])');
 equal((await f.run('televisionRequest(["tv","tune","1"])')).includes('already in progress'),true);
 releaseTune({returnValue:true});equal((await pendingTune).includes('Opening'),true);
 f.service(async()=>{throw Error('Denied method call');});
 equal((await f.run('televisionRequest(["tv","tune","2"])')).includes('Select channel 2 on your TV remote'),true);
 equal((await f.run('televisionRequest(["tv","tune","3"])')).includes('(2 this session)'),true);
 f.focus('channel.preview.1');f.run('syncPreview()');f.flush(600);equal(f.videos.length,0);equal(f.state.preview_status.includes('unavailable'),true);
 f.service(async uri=>({devices:[{id:'HDMI_1',label:'Console',connected:true,hdmiPlugIn:true},{id:'HDMI_2',connected:true,hdmiPlugIn:false},{id:'HDMI_3',connected:'true'},{id:'HDMI_4',connected:true}]}));
 await f.run('refreshInputs()');equal(f.state.input_count,2);equal(f.state.connected_1,true);equal(f.state.connected_2,false);equal(f.state.connected_3,false);equal(f.state.connected_4,true);
 f.focus('input.preview.1');f.run('syncPreview()');f.flush(600);equal(f.videos.length,1);equal(f.videos[0].muted,true);equal(f.videos[0].children[0].attributes.src,'ext://hdmi:1');equal(f.videos[0].style.cssText.includes('opacity:0')&&f.videos[0].style.cssText.includes('transition:opacity'),true);f.videos[0].onplaying();equal(f.videos[0].style.opacity,'1');equal(f.state.preview_status,'Silent live picture');
 f.service(async()=>({devices:[{id:'HDMI_1',connected:true,hdmiPlugIn:false}]}));await f.run('refreshInputs()');equal(f.state.input_count,0);equal(f.videos[0].paused,1);equal(f.videos[0].children.length,0);
 const hide=fixture();let resolve;hide.service(()=>new Promise(r=>{resolve=r;}));const loading=hide.run('refreshInputs()');hide.document.hidden=true;hide.fire('visibilitychange');resolve({devices:[{id:'HDMI_1',connected:true}]});await loading;equal(hide.state.connected_1,undefined);
 const failed=fixture();await failed.run('refreshInputs()');failed.focus('input.preview.1');failed.run('syncPreview()');failed.flush(600);failed.videos[0].onerror();failed.run('syncPreview()');failed.flush(600);equal(failed.videos.length,1);failed.focus(null);failed.run('syncPreview()');failed.focus('input.preview.1');failed.run('syncPreview()');failed.flush(600);equal(failed.videos.length,2);failed.hide();equal(failed.videos[1].paused,1);equal(failed.timers.size,0);
 /* Relativistic sound handling (GY-SPATIAL-AUDIO/1 port): the maths vectors
    mirror crates/goya-spatial-audio's unit tests. */
 const VP='({x:0,y:0,width:10000,height:10000})';
 equal(f.run('panFromRect({x:0,width:1000},'+VP+')')<-0.5,true);
 equal(f.run('panFromRect({x:9000,width:1000},'+VP+')')>0.5,true);
 equal(f.run('panFromRect({x:4500,width:1000},'+VP+')'),0);
 equal(f.run('panFromRect({x:-50000,width:1000},'+VP+')'),-1);
 equal(f.run('panFromRect({x:50000,width:1000},'+VP+')'),1);
 equal(f.run('panFromRect({x:1000,width:1000},{x:0,y:0,width:0,height:10000})'),0);
 const gl=f.run('stereoGains(-1)'),gr=f.run('stereoGains(1)'),gc=f.run('stereoGains(0)');
 equal(Math.abs(gl[0]-1)<1e-9&&Math.abs(gl[1])<1e-9,true);
 equal(Math.abs(gr[0])<1e-9&&Math.abs(gr[1]-1)<1e-9,true);
 equal(Math.abs(gc[0]-Math.SQRT1_2)<1e-9&&Math.abs(gc[1]-Math.SQRT1_2)<1e-9,true);
 equal(f.run('distanceGain(1,2)'),1);equal(f.run('distanceGain(2,2)'),1);
 equal(f.run('distanceGain(100,2)')<=f.run('distanceGain(5,2)'),true);
 equal(f.run('distanceGain(100,2)')>=0.05,true);
 equal(f.run('distanceGain(10,0)'),1);equal(f.run('distanceGain(-3,2)'),1);
 equal(Math.abs(f.run('foldMono(stereoGains(0))')-Math.SQRT1_2)<1e-9,true);
 equal(f.run('foldMono(stereoGains(1))'),0.5);
 f.run('var sp=new StereoPan();sp.setTarget(1);var prev=0,monotonic=true;for(var i=0;i<120;i++){sp.step(0.15);if(sp.current<prev-1e-9)monotonic=false;prev=sp.current;}');
 equal(f.run('monotonic'),true);equal(Math.abs(1-f.run('prev'))<1e-6,true);
 /* Sound follows the selected card: muted at first, armed by the first
   gesture, panned from the card's viewport-relative geometry, torn down
   with the preview. */
 const soundF=fixture();soundF.service(async()=>({devices:[{id:'HDMI_1',label:'Console',connected:true,hdmiPlugIn:true}]}));
 await soundF.run('refreshInputs()');
 soundF.mounts['input.preview.1'].getBoundingClientRect=function(){return {x:0,y:0,width:960,height:1080};};
 soundF.focus('input.preview.1');soundF.run('syncPreview()');soundF.flush(600);
 equal(soundF.videos.length,1);equal(soundF.videos[0].muted,true);
 soundF.videos[0].onplaying();equal(soundF.state.preview_status,'Silent live picture');
 soundF.run('armSound()');
 equal(soundF.videos[0].muted,false);equal(soundF.videos[0].volume,1);
 equal(soundF.state.preview_status.includes('Live picture with sound'),true);
 equal(Math.abs(soundF.run('sound.pan.current')+0.09)<1e-9,true);
 soundF.flush(40);
 equal(Math.abs(soundF.run('sound.pan.current')+0.1638)<1e-9,true);
 equal(Math.abs(soundF.run('sound.nodes.panner.pan.value')+0.1638)<1e-9,true);
 /* No AudioContext: the mono fold-down element path keeps the sound audible. */
 const monoF=fixture();monoF.service(async()=>({devices:[{id:'HDMI_1',label:'Console',connected:true,hdmiPlugIn:true}]}));
 await monoF.run('refreshInputs()');monoF.run('window.AudioContext=null');
 monoF.focus('input.preview.1');monoF.run('syncPreview()');monoF.flush(600);
 monoF.run('armSound()');
 equal(monoF.videos[0].muted,false);equal(Math.abs(monoF.videos[0].volume-Math.SQRT1_2)<1e-6,true);equal(monoF.run('sound.nodes'),null);
 soundF.run('stopPreview()');
 equal(soundF.videos[0].paused,1);equal(soundF.run('sound.nodes'),null);equal(soundF.timers.size,0);
 /* Big picture: a successful paired tune opens full-screen viewing with a
   vanishing minimal bar; Back (key 461) sets big false and
   returns to the guide. */
 const bigF=fixture();bigF.run('window.GoyaWebosControl={contract:"test",create:function(o){return {request:function(op,arg){return call(op==="tune"?"ssap://tv/openChannel":"ssap://tv/"+op,arg);}};}};');
 bigF.run('CONFIG.control={endpoint:"ws://127.0.0.1:3000",tunePolicy:{contract:"goya.media.tuning.peer_relay.v1",maxChannelNumber:9999,maxPending:8,serialized:true}};');
 bigF.run('control=window.GoyaWebosControl.create(CONFIG.control);');
 await bigF.run('refreshGuide(true)');bigF.run('channels[0].channelId="1_1_1057BEBA";');
 const bigR=await bigF.run('televisionRequest(["tv","tune","1"])');
 equal(bigR.includes('Opening'),true);
 equal(bigF.state.big,true);equal(bigF.state.big_channel,'1 BBC One');
 equal(bigF.state.big_now,'Now: 11:59 Noon & news');equal(bigF.state.big_next,'Next: 12:01 Next programme');
 equal(bigF.state.big_bar,true);
 bigF.run('syncPreview()');bigF.flush(600);
 equal(bigF.videos.length,1);equal(bigF.videos[0].children[0].attributes.src,'tv://1_1_1057BEBA');equal(bigF.videos[0].parentNode,bigF.mounts['channel.big.film']);
 bigF.flush(4000);equal(bigF.state.big_bar,false);
 bigF.fire('keydown');equal(bigF.state.big_bar,true);bigF.flush(4000);equal(bigF.state.big_bar,false);
 bigF.run('bigInput({keyCode:461,stopPropagation:function(){}})');
 equal(bigF.state.big,false);equal(bigF.state.big_bar,false);equal(bigF.videos[0].paused,1);equal(bigF.timers.size,0);
 console.log('television: PASS (70 checks)');
})().catch(e=>{console.error(e);process.exitCode=1;});
