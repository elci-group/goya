const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict');
const source=fs.readFileSync(process.argv[2]||require('node:path').join(__dirname,'../src/webos_service_runtime.js'),'utf8');
let checks=0;
function eq(a,b){assert.deepEqual(a,b);checks++;}
function fixture(overrides={},shared=new Map()){
 const sockets=[],timers=new Map(),status=[];let id=0;
 class Socket{
  constructor(endpoint){this.endpoint=endpoint;this.readyState=0;this.sent=[];this.closed=0;sockets.push(this);}
  open(){this.readyState=1;this.onopen();}
  send(text){if(this.failSend)throw Error('send failed');this.sent.push(JSON.parse(text));}
  emit(frame){if(this.onmessage)this.onmessage({data:JSON.stringify(frame)});}
  approve(){this.emit({id:this.sent[0].id,type:'registered',payload:{'client-key':'fixture-credential'}});}
  close(){this.readyState=3;this.closed++;}
 }
 const storage={getItem:k=>shared.get(k)||null,setItem:(k,v)=>shared.set(k,v),removeItem:k=>shared.delete(k)};
 const window={WebSocket:Socket,localStorage:storage};
 const context=vm.createContext({window,URL,Promise,setTimeout(fn,ms){const n=++id;timers.set(n,{fn,ms});return n;},clearTimeout:n=>timers.delete(n)});
 vm.runInContext(source,context);
 const factory=window.GoyaWebosControl;
 const client=factory.create({endpoint:'ws://127.0.0.1:3000',clientId:'goya.test',operations:['tune','channels','inputs','input'],onStatus:s=>status.push(s),...overrides});
 return {client,factory,sockets,shared,status,timers,flush(ms){for(const[n,t]of[...timers])if(t.ms===ms&&timers.delete(n))t.fn();}};
}
async function ready(f){const p=f.client.pair();const socket=f.sockets.at(-1);socket.open();socket.approve();await p;return socket;}
(async()=>{
 const f=fixture();eq(f.sockets.length,0);eq(f.client.state().phase,'unpaired');
 await assert.rejects(f.client.request('tune',{channelNumber:'1'}),/approve pairing/);checks++;
 const p=f.client.pair();eq(f.client.pair(),p);const s=f.sockets[0];s.open();
 eq(f.client.state().phase,'awaiting-approval');eq(s.sent.length,1);
 eq(s.sent[0].type,'register');eq(s.sent[0].payload.pairingType,'PROMPT');
 eq(JSON.stringify(s.sent[0].payload.manifest.permissions),JSON.stringify(['CONTROL_INPUT_TV','READ_INPUT_DEVICE_LIST','READ_TV_CHANNEL_LIST']));
 eq('signed' in s.sent[0].payload.manifest,false);eq('signatures' in s.sent[0].payload.manifest,false);
 s.emit({id:s.sent[0].id,type:'response',payload:{pairingType:'PROMPT'}});
 await assert.rejects(f.client.request('tune',{channelNumber:'2'}),/approve pairing/);checks++;eq(s.sent.length,1);
 s.approve();await p;eq(s.sent.length,1);eq(f.client.state().phase,'registered');
 eq(JSON.stringify(f.client.state()).includes('fixture-credential'),false);eq(f.status.join(' ').includes('fixture-credential'),false);
 const tune=f.client.request('tune',{channelNumber:'12',uri:'luna://forbidden'});let sent=s.sent.at(-1);
 eq(sent.uri,'ssap://tv/openChannel');eq(JSON.stringify(sent.payload),'\u007b"channelNumber":"12"\u007d');
 s.emit({id:sent.id,type:'response',payload:{returnValue:true}});await tune;
 eq(f.client.state().operations.tune,'allowed');
 const a=f.client.request('channels'),b=f.client.request('inputs');const ra=s.sent.at(-2),rb=s.sent.at(-1);
 s.emit({id:rb.id,type:'response',payload:{devices:[]}});s.emit({id:ra.id,type:'response',payload:{channelList:[]}});
 eq(Array.isArray((await a).channelList),true);eq(Array.isArray((await b).devices),true);eq(f.client.state().pending,0);
 s.emit({id:ra.id,type:'response',payload:{channelList:['late']}});eq(f.client.state().pending,0);
 const denied=f.client.request('input',{inputId:'HDMI_1'});sent=s.sent.at(-1);s.emit({id:sent.id,type:'error',error:'403 access denied'});
 await assert.rejects(denied,/denied this paired operation/);checks++;
 const before=s.sent.length;await assert.rejects(f.client.request('input',{inputId:'HDMI_1'}),/denied/);checks++;eq(s.sent.length,before);eq(f.client.state().operations.tune,'allowed');
 /* A 401 without session wording denies the one operation; the pairing stands. */
 /* A bare 401 refuses the one request; the pairing and operation stand. */
 const opRefused=f.client.request('tune',{channelNumber:'3'});sent=s.sent.at(-1);s.emit({id:sent.id,type:'error',error:'401 unauthorized'});
 await assert.rejects(opRefused,/refused this paired request.*unauthorized/);checks++;eq(f.client.state().phase,'registered');eq(f.client.state().operations.tune,'allowed');eq(s.closed,0);
 /* An explicit card selection asks the TV again (no sticky lockout). */
 const before2=s.sent.length;const second=f.client.request('tune',{channelNumber:'3'});eq(s.sent.length,before2+1);checks++;const sent2=s.sent.at(-1);s.emit({id:sent2.id,type:'error',error:'401 unauthorized'});
 await assert.rejects(second,/refused this paired request/);checks++;eq(f.client.state().phase,'registered');
 /* A 401 with session wording is genuine expiry: revoke and clear the key. */
 const expired=f.client.request('channels');sent=s.sent.at(-1);s.emit({id:sent.id,type:'error',error:'401 session not registered'});
 await assert.rejects(expired,/authorization expired/);checks++;eq(f.client.state().phase,'revoked');eq(f.shared.size,0);eq(s.closed,1);
 const timeout=fixture();const timeoutSocket=await ready(timeout);const timed=timeout.client.request('tune',{channelNumber:'4'});timeout.flush(8000);
 await assert.rejects(timed,/outcome is unknown.*not retried/);checks++;eq(timeoutSocket.sent.length,2);eq(timeout.client.state().pending,0);
 const busy=fixture({maxPending:1});const bs=await ready(busy);const request=busy.client.request('channels');const observed=request.catch(e=>e.message);
 await assert.rejects(busy.client.request('inputs'),/busy/);checks++;busy.client.disconnect();eq((await observed).includes('disconnected'),true);eq(busy.timers.size,0);
 const cancel=fixture();const cancelled=cancel.client.pair().catch(e=>e.message);const old=cancel.sockets[0];old.open();const stale=old.onmessage;cancel.client.forget();
 eq((await cancelled).includes('forgotten'),true);stale({data:JSON.stringify({type:'registered',payload:{'client-key':'late-secret'}})});eq(cancel.client.state().phase,'unpaired');eq(cancel.shared.size,0);
 const refuse=fixture();const refused=refuse.client.pair().catch(e=>e.message);refuse.sockets[0].open();refuse.sockets[0].emit({type:'error',error:'403 user denied'});eq((await refused).includes('refused'),true);eq(refuse.client.state().phase,'denied');
 const wait=fixture();const waiting=wait.client.pair().catch(e=>e.message);wait.flush(60000);eq((await waiting).includes('timed out'),true);eq(wait.timers.size,0);
 const scoped=new Map();const one=fixture({clientId:'one',operations:['tune']},scoped);const os=await ready(one);
 eq(os.sent[0].payload.manifest.permissions.length,1);eq(os.sent[0].payload.manifest.permissions[0],'CONTROL_INPUT_TV');one.client.disconnect();
 const two=fixture({clientId:'two',operations:['tune']},scoped);const tp=two.client.pair();two.sockets[0].open();eq(two.sockets[0].sent[0].payload['client-key'],undefined);two.sockets[0].approve();await tp;eq(scoped.size,2);two.client.forget();eq(scoped.size,1);
 const reconnect=one.client.pair();one.sockets.at(-1).open();eq(one.sockets.at(-1).sent[0].payload['client-key'],'fixture-credential');one.sockets.at(-1).approve();await reconnect;
 const least=fixture({operations:['tune']});await ready(least);await assert.rejects(least.client.request('channels'),/not declared/);checks++;
 await assert.rejects(least.client.request('tune',{channelNumber:'1; reboot'}),/valid TV channel/);checks++;
 await assert.rejects(least.client.request('tune',{channelId:'luna://private'}),/valid TV channel/);checks++;
 for(const endpoint of ['ws://192.168.1.182:3000','luna://x','wss://user@tv:3001','wss://tv:3001/path','ws://127.1:3000']){eq(least.factory.endpointAllowed(endpoint),false);}
 for(const endpoint of ['ws://127.0.0.1:3000','ws://[::1]:3000','wss://tv.local:3001']){eq(least.factory.endpointAllowed(endpoint),true);}
 eq(least.factory.isAccessDenied(null,'not permitted to send.com.webos.service.apiadapter'),true);eq(least.factory.isAccessDenied(null,'Denied method call getChannelList'),true);eq(least.factory.isAccessDenied(-1,'Unknown method'),false);
 assert.throws(()=>fixture({maxPending:9}));checks++;assert.throws(()=>fixture({operations:['tune','tune']}));checks++;
 const broken=fixture();const bp=broken.client.pair().catch(e=>e.message);broken.sockets[0].open();broken.sockets[0].onmessage({data:'{'});eq((await bp).includes('unreadable'),true);
 const network=fixture();const ns=await ready(network);ns.failSend=true;await assert.rejects(network.client.request('tune',{channelNumber:'5'}),/could not be sent/);checks++;eq(network.client.state().pending,0);eq(network.timers.size,0);
 console.log('webos service caprichio: PASS ('+checks+' checks)');
})().catch(e=>{console.error(e);process.exitCode=1;});
