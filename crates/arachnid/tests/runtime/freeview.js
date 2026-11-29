/* Tests use the actual compiler templates, with network/decoder fixtures. */
const assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm'),path=require('node:path');
const src=process.argv[2]||path.resolve(__dirname,'../../src/freeview.js');
const data=JSON.parse(fs.readFileSync(path.join(path.dirname(src),'freeview.json'),'utf8'));
const freeview=fs.readFileSync(src,'utf8').replace('__FREEVIEW_CONFIG__',JSON.stringify(data));
const television=fs.readFileSync(path.join(path.dirname(src),'television.js'),'utf8');
let checks=0;
function equal(a,b){assert.deepEqual(a,b);checks++;}
function fixture(sharedStorage=new Map()){
  let now=Date.parse('2026-07-15T11:00:00Z'),focus=null,sequence=0;
  const state={guide_region:0},listeners={},winListeners={},timers=new Map(),calls=[],requests=[],mounts={},videos=[];
  const config={region:'guide_region',fields:{},previews:{}};
  for(const role of ['guide_status','input_status','preview_status','page','channel_count','input_count','region_label'])config.fields[role]=role;
  for(const role of ['big','big_channel','big_now','big_next'])config.fields[role]=role;config.fields.big_bar='big_bar';
  config.previews.big='channel.big.film';
  mounts['channel.big.film']={offsetParent:{},getAttribute:k=>k==='data-goya-id'?'channel.big.film':null,appendChild(v){this.child=v;v.parentNode=this;},removeChild(){this.child=null;}};
  for(let n=1;n<=4;n++){
    for(const role of ['channel','now','next','available','connected','input_label'])config.fields[role+'_'+n]=role+'_'+n;
    for(const kind of ['channel','input']){
      const id=kind+'.preview.'+n;config.previews[kind+'_'+n]=id;
      mounts[id]={offsetParent:{},getAttribute:k=>k==='data-goya-id'?id:null,appendChild(v){this.child=v;v.parentNode=this;},removeChild(){this.child=null;}};
    }
  }
  function element(tag){const el={tag,children:[],style:{},attributes:{},paused:0,loads:0,setAttribute(k,v){this.attributes[k]=v;},removeAttribute(k){delete this.attributes[k];},appendChild(v){this.children.push(v);this.firstChild=this.children[0];v.parentNode=this;},removeChild(v){this.children.splice(this.children.indexOf(v),1);this.firstChild=this.children[0];},pause(){this.paused++;},load(){this.loads++;},play(){return Promise.resolve();}};if(tag==='video')videos.push(el);return el;}
  const document={hidden:false,querySelector:()=>focus,querySelectorAll:s=>s==='[data-goya-id]'?Object.values(mounts):[],addEventListener(k,fn){(listeners[k]||=[]).push(fn);},createElement:element};
  const storage={getItem:k=>sharedStorage.get(k)||null,setItem:(k,v)=>sharedStorage.set(k,v)};
  function timestamp(t){return new Date(t).toISOString().slice(0,19).replace(/[-:T]/g,'')+' +0000';}
  function xml(){let s='<tv>';for(const r of data.regions){for(const id of r.slice(3,7))if(id)s+='<programme channel="'+id+'" start="'+timestamp(now-60000)+'" stop="'+timestamp(now+60000)+'"><title>Noon &amp; news</title></programme><programme channel="'+id+'" start="'+timestamp(now+60000)+'" stop="'+timestamp(now+120000)+'"><title>Next programme</title></programme>';}return s+'</tv>';}
  let fetcher=async url=>url==='https://ipwho.is/'?new Response(JSON.stringify({success:true,country_code:'GB',latitude:51.51,longitude:-.13})):new Response(xml());
  let service=async uri=>uri.endsWith('getAllInputStatus')?{devices:[{id:'HDMI_1',label:'Console',connected:true,hdmiPlugIn:true},{id:'HDMI_2',connected:true,hdmiPlugIn:false},{id:'HDMI_3',connected:'true'},{id:'HDMI_4',connected:true}]}:{returnValue:true};
  const context=vm.createContext({CONFIG:config,A:{get:k=>state[k],setMany:p=>Object.assign(state,p)},document,window:{addEventListener(k,f){winListeners[k]=f;},innerWidth:1920,innerHeight:1080,AudioContext:function(){this.destination={};this.createMediaElementSource=()=>({connect(){},disconnect(){}});this.createStereoPanner=()=>({pan:{value:0},connect(){},disconnect(){}});this.createGain=()=>({gain:{value:0},connect(){},disconnect(){}});}},localStorage:storage,Intl,Promise,TextDecoder,AbortController,fetch:(url,opts)=>{requests.push({url,opts});return fetcher(url,opts);},Date:class extends Date{static now(){return now;}},setTimeout(fn,ms){const id=++sequence;timers.set(id,{fn,ms});return id;},clearTimeout(id){timers.delete(id);},call(uri,p){calls.push({uri,params:p});return service(uri,p);}});
  vm.runInContext(freeview+'\n'+television,context);
  return {state,calls,requests,timers,mounts,videos,document,storage:sharedStorage,run:s=>vm.runInContext(s,context),fetch:fn=>{fetcher=fn;},service:fn=>{service=fn;},focus(id){focus=id?{id:'nfixture',contains:el=>el===mounts[id]}:null;},flush(ms){for(const[id,t]of[...timers])if(t.ms===ms&&timers.delete(id))t.fn();},fire:k=>(listeners[k]||[]).forEach(f=>f()),hide:()=>winListeners.pagehide(),time:ms=>{now=Date.parse(ms);},xml};
}
async function tests(){
  const f=fixture();await f.run('refreshGuide(true)');
  equal(f.state.channel_1,'1 BBC One');equal(f.state.now_1,'Now: 11:59 Noon & news');equal(f.state.next_1,'Next: 12:01 Next programme');
  equal(f.calls.length,0);equal(f.requests.length,1);equal(f.requests[0].opts.credentials,'omit');
  equal(f.state.guide_status.includes('Freeview-EPG'),true);
  await f.run('televisionRequest(["tv","guide","next"])');equal(f.state.channel_1,'5 5');equal(f.requests.length,1);
  f.state.guide_region=13;f.run('syncGuideRegion()');equal(f.state.channel_1,'1 BBC One');equal(f.run('channels[3].epgId'),'S4C.uk');equal(f.run('channels.filter(function(c){return c.channelNumber==="7";})[0].epgId'),'Channel4South.uk');
  f.state.guide_region=14;f.run('syncGuideRegion()');equal(f.run('channels.filter(function(c){return c.channelNumber==="9";})[0].epgId'),'BBCScotland.uk');
  equal(f.run('channels.filter(function(c){return c.channelNumber==="24";})[0].epgId'),'BBCFourHD.uk');
  f.state.guide_region=17;f.run('syncGuideRegion()');equal(f.run('channels[2].epgId'),'UTV.uk');equal(f.run('channels.filter(function(c){return c.channelNumber==="54";})[0].epgId'),'RTEOne.ie');
  f.state.guide_region=7;f.run('syncGuideRegion()');equal(f.run('channels[0].epgId'),'BBCOneYorkshire.uk');equal(f.state.region_label,'Yorkshire · selected');
  f.fetch(async()=>{throw Error('offline');});await f.run('refreshGuide(true)');equal(f.state.channel_count,4);equal(f.state.guide_status.includes('cached listings; refresh failed'),true);equal(f.state.now_1.includes('Noon & news'),true);
  const warm=fixture(f.storage);await warm.run('refreshGuide(false)');equal(warm.requests.length,0);equal(warm.state.now_1.includes('Noon & news'),true);
  const empty=fixture();empty.fetch(async()=>{throw Error('offline');});await empty.run('refreshGuide(true)');equal(empty.state.channel_count,4);equal(empty.state.now_1,'Now: No guide data');equal(empty.state.guide_status.includes('listings unavailable'),true);
  equal(f.run('xmlTime("20260715120000 +0100")'),Date.parse('2026-07-15T11:00:00Z'));equal(f.run('xmlTime("20261215120000 +0000")'),Date.parse('2026-12-15T12:00:00Z'));equal(Number.isNaN(f.run('xmlTime("20260230000000 +0000")')),true);
  equal(f.run('xmlText("<![CDATA[A &amp; B]]> &amp; &#x1f4fa; &#39;x&#39;")'),"A &amp; B & 📺 'x'");
  const chunks=fixture();const input=chunks.xml();chunks.run('var parser=xmlReader(Date.now());');for(let i=0;i<input.length;i+=7)chunks.run('parser.push('+JSON.stringify(input.slice(i,i+7))+');');equal(chunks.run('parser.finish().programmes["BBCOneLondonHD.uk"][0][2]'),'Noon & news');
  assert.throws(()=>chunks.run('var bad=xmlReader(Date.now());bad.push("<!DOC");bad.push("TYPE tv>");'));checks++;
  assert.throws(()=>chunks.run('var bad=xmlReader(Date.now());bad.push("<tv><programme ");bad.finish();'));checks++;
  const manual=fixture();manual.state.guide_region=7;manual.run('locateRegion()');equal(manual.requests.length,0);
  const geo=fixture();let resolveGeo;geo.fetch(()=>new Promise(resolve=>{resolveGeo=resolve;}));geo.run('locateRegion()');geo.state.guide_region=7;geo.run('syncGuideRegion()');resolveGeo(new Response(JSON.stringify({success:true,country_code:'GB',latitude:51.51,longitude:-.13})));await new Promise(r=>setImmediate(r));await new Promise(r=>setImmediate(r));equal(geo.state.region_label,'Yorkshire · selected');equal(geo.run('regionIndex()'),6);
  equal(f.run('nearestRegion(53.8,-1.55)'),6);equal(f.run('nearestRegion(0,0)'),null);equal(f.run('nearestRegion(51.48,-3.18,"Wales")'),12);
  const stale=fixture();let release;stale.fetch(()=>new Promise(r=>{release=r;}));const pending=stale.run('refreshGuide(true)');stale.state.guide_region=13;stale.run('syncGuideRegion()');release(new Response(stale.xml()));await pending;await stale.run('refreshGuide(false)');equal(stale.state.region_label,'Wales · selected');
  if(process.argv[3]){const live=fixture();live.run('var real=xmlReader('+Date.now()+');');const bytes=fs.readFileSync(process.argv[3],'utf8');for(let i=0;i<bytes.length;i+=32768)live.run('real.push('+JSON.stringify(bytes.slice(i,i+32768))+');');equal(live.run('Object.keys(real.finish().programmes).length')>50,true);}
  console.log('freeview: PASS ('+checks+' checks)');
}
module.exports={fixture,equal};if(require.main===module)tests().catch(e=>{console.error(e);process.exitCode=1;});
