/* Generated factory for __SERVICE_CONTRACT__. Normal TV pairing authorizes
   this client; private Luna callers and platform roles are never changed. */
(function (global) {
  "use strict";
  var CONTRACT = "__SERVICE_CONTRACT__";
  var DEFINITIONS = {
    tune: {uri:"ssap://tv/openChannel",permission:"CONTROL_INPUT_TV"},
    channels: {uri:"ssap://tv/getChannelList",permission:"READ_TV_CHANNEL_LIST"},
    inputs: {uri:"ssap://tv/getExternalInputList",permission:"READ_INPUT_DEVICE_LIST"},
    input: {uri:"ssap://tv/switchInput",permission:"CONTROL_INPUT_TV"}
  };
  var ORDER = ["tune","channels","inputs","input"];
  function own(o,k) { return Object.prototype.hasOwnProperty.call(o,k); }
  function endpointAllowed(value) {
    if (typeof value !== "string" || !/^(ws|wss):\/\/(\[[0-9a-fA-F:]+\]|[a-zA-Z0-9.-]+):(3000|3001)\/?$/.test(value)) return false;
    var u;
    try { u = new URL(value); } catch (e) { return false; }
    if (u.protocol === "wss:") return u.port === "3001" && u.hostname !== "0.0.0.0" && u.hostname !== "[::]" && u.hostname.split(".").every(function (s) {return s && s.length<=63 && s[0]!=="-" && s[s.length-1]!=="-";});
    var host=value.slice(5).split(":")[0], parts=host.split(".");
    return u.port === "3000" && (u.hostname === "[::1]" || (parts.length===4 && parts[0]==="127" && parts.every(function(s){return /^(0|[1-9][0-9]{0,2})$/.test(s)&&Number(s)<=255;})));
  }
  function denied(code,text) {
    return code===401 || code===403 || /denied method call|not permitted to send|permission denied|access denied/i.test(text||"");
  }
  function create(options) {
    options = options || {};
    var endpoint=options.endpoint, operations=options.operations;
    if(typeof options.clientId!=="string" || !/^[a-zA-Z0-9_.-]{1,128}$/.test(options.clientId)) throw new Error("an application-scoped client ID is required");
    if (!endpointAllowed(endpoint)) throw new Error("invalid second-screen endpoint");
    if (!Array.isArray(operations) || !operations.length || operations.length>4) throw new Error("declare TV control operations");
    var enabled=Object.create(null), permissions=[];
    operations.forEach(function(op){
      if(!own(DEFINITIONS,op)||enabled[op]) throw new Error("invalid or duplicate TV operation");
      enabled[op]=true;
      if(permissions.indexOf(DEFINITIONS[op].permission)<0) permissions.push(DEFINITIONS[op].permission);
    });
    operations=ORDER.filter(function(op){return enabled[op];});permissions.sort();
    var pairingMs=options.pairingTimeoutMs===undefined?60000:options.pairingTimeoutMs;
    var requestMs=options.requestTimeoutMs===undefined?8000:options.requestTimeoutMs;
    var maxPending=options.maxPending===undefined?8:options.maxPending;
    if(!Number.isInteger(pairingMs)||pairingMs<1000||pairingMs>60000 || !Number.isInteger(requestMs)||requestMs<1000||requestMs>60000 || !Number.isInteger(maxPending)||maxPending<1||maxPending>8) throw new Error("invalid TV control bounds");
    var scope="goya.webos.ssap.v1/"+endpoint.replace(/\/$/,"")+"/"+options.clientId+"/"+operations.join(",");
    var storage=null;
    try { storage=options.storage===undefined?global.localStorage:options.storage; } catch(e) { /* memory-only pairing */ }
    var socket=null, generation=0, sequence=0, phase="unpaired", pending=Object.create(null), access=Object.create(null);
    var pairingPromise=null, pairResolve=null, pairReject=null, pairTimer=null, registerId=null;
    var memoryKey=null;
    operations.forEach(function(op){access[op]="unknown";});

    function announce(next) {
      phase=next;
      if(typeof options.onStatus==="function") {try { options.onStatus(next); } catch(e) { /* callbacks cannot prevent cleanup */ }}
    }
    function readKey() {
      if(memoryKey) return memoryKey;
      try { var key=storage&&storage.getItem(scope);return typeof key==="string"&&key.length>0&&key.length<=512?key:null; } catch(e) { return null; }
    }
    function saveKey(key) { memoryKey=key;try { if(storage) storage.setItem(scope,key); } catch(e) { /* retain only in this session */ } }
    function clearKey() { memoryKey=null;try { if(storage) storage.removeItem(scope); } catch(e) { /* caller can clear app storage */ } }
    function close(next, reason) {
      generation++;
      clearTimeout(pairTimer);pairTimer=null;
      var rejectPair=pairReject;pairResolve=pairReject=null;pairingPromise=null;
      var old=socket;socket=null;
      if(old) {old.onopen=old.onmessage=old.onerror=old.onclose=null;try {old.close();} catch(e) { /* already closed */ }}
      Object.keys(pending).forEach(function(id){var p=pending[id];clearTimeout(p.timer);delete pending[id];p.reject(new Error(reason));});
      announce(next);
      if(rejectPair) rejectPair(new Error(reason));
    }
    function pair() {
      if(phase==="registered"&&socket&&socket.readyState===1) return Promise.resolve();
      if(pairingPromise) return pairingPromise;
      if(typeof global.WebSocket!=="function") return Promise.reject(new Error("this app has no second-screen WebSocket transport"));
      var epoch=++generation;
      operations.forEach(function(op){access[op]="unknown";});
      pairingPromise=new Promise(function(resolve,reject){pairResolve=resolve;pairReject=reject;});
      var result=pairingPromise;
      announce("connecting");
      pairTimer=setTimeout(function(){if(epoch===generation) close("unavailable","TV pairing timed out; no action was sent");},pairingMs);
      try { socket=new global.WebSocket(endpoint); } catch(e) { close("unavailable","second-screen connection unavailable");return result; }
      var ws=socket;
      ws.onopen=function(){
        if(epoch!==generation) return;
        registerId="goya-register-"+(++sequence);
        var key=readKey(), payload={pairingType:"PROMPT",forcePairing:false,manifest:{manifestVersion:1,permissions:permissions.slice()}};
        if(key) payload["client-key"]=key;
        announce("awaiting-approval");
        try { ws.send(JSON.stringify({id:registerId,type:"register",payload:payload})); }
        catch(e) { close("unavailable","TV registration could not be sent"); }
      };
      ws.onmessage=function(event){
        if(epoch!==generation || socket!==ws) return;
        if(typeof event.data!=="string" || event.data.length>2*1024*1024) {close("unavailable","invalid TV response");return;}
        var frame;
        try { frame=JSON.parse(event.data); } catch(e) {close("unavailable","unreadable TV response");return;}
        if(!frame || typeof frame!=="object") {close("unavailable","invalid TV response");return;}
        if(frame.type==="registered") {
          if(phase!=="awaiting-approval" || (frame.id!==undefined && frame.id!==registerId)) return;
          var key=frame.payload&&frame.payload["client-key"];
          if(typeof key!=="string" || !key || key.length>512) {close("unavailable","TV registration supplied no client credential");return;}
          saveKey(key);clearTimeout(pairTimer);pairTimer=null;
          var resolve=pairResolve;pairResolve=pairReject=null;pairingPromise=null;
          announce("registered");if(resolve) resolve();
          return;
        }
        if(phase==="awaiting-approval") {
          if(frame.type==="error" || (frame.payload&&frame.payload.returnValue===false)) {clearKey();close("denied","TV pairing was refused");}
          /* A PROMPT response is not a registration grant. */
          return;
        }
        if(phase!=="registered" || typeof frame.id!=="string" || !own(pending,frame.id)) return;
        var p=pending[frame.id];clearTimeout(p.timer);delete pending[frame.id];
        var payload=frame.payload, error=typeof frame.error==="string"?frame.error:"";
        var code=payload&&Number.isInteger(payload.errorCode)?payload.errorCode:Number((/^(\d{3})\b/.exec(error)||[])[1]);
        if(frame.type==="error" || !payload || typeof payload!=="object" || Array.isArray(payload) || payload.returnValue===false) {
          /* Only a 401 that talks about the session or registration is genuine
             expiry. The NEON refuses paired ssap://tv/openChannel with a bare
             401 while the session is valid; that is one refused operation, the
             pairing and its key stand, and an explicit card selection asks
             again. The raw TV reason is surfaced for diagnosis. */
          var raw=String((payload&&payload.errorText)||error||("code "+code)||"unknown reason").replace(/[^ -~]/g," ").slice(0,120);
          if(code===401 && /session|registr|client-key/i.test(raw)) {clearKey();p.reject(new Error("TV authorization expired; connect again"));close("revoked","TV authorization expired; no actions were retried");return;}
          if(denied(code,error || (payload&&payload.errorText)) && code!==401) access[p.operation]="denied";
          p.reject(new Error(access[p.operation]==="denied"?"TV denied this paired operation; reconnect after permission changes":(code===401?"TV refused this paired request; the pairing stands ("+raw+")":"TV request failed; no action was retried ("+raw+")")));return;
        }
        if(frame.type!=="response") {p.reject(new Error("unexpected TV response"));return;}
        access[p.operation]="allowed";p.resolve(payload);
      };
      ws.onerror=function(){if(epoch===generation) close("unavailable","second-screen connection failed; action outcome may be unknown");};
      ws.onclose=function(){if(epoch===generation) close("disconnected","TV connection closed; action outcome may be unknown");};
      return result;
    }
    function request(operation,argument) {
      if(!enabled[operation]) return Promise.reject(new Error("TV operation was not declared"));
      if(phase!=="registered" || !socket || socket.readyState!==1) return Promise.reject(new Error("Connect TV control and approve pairing before using this action"));
      if(access[operation]==="denied") return Promise.reject(new Error("TV denied this paired operation; reconnect after permission changes"));
      if(Object.keys(pending).length>=maxPending) return Promise.reject(new Error("TV control is busy"));
      var payload={};
      argument=argument||{};
      if(operation==="tune") {
        if(typeof argument.channelNumber==="string" && /^[1-9][0-9]{0,3}$/.test(argument.channelNumber)) payload.channelNumber=argument.channelNumber;
        else if(typeof argument.channelId==="string" && /^[a-zA-Z0-9_.:-]{1,256}$/.test(argument.channelId)) payload.channelId=argument.channelId;
        else return Promise.reject(new Error("a valid TV channel number or native ID is required"));
      } else if(operation==="input") {
        if(typeof argument.inputId!=="string" || !/^HDMI_[1-4]$/.test(argument.inputId)) return Promise.reject(new Error("a detected HDMI input is required"));
        payload.inputId=argument.inputId;
      } else if(Object.keys(argument).length) return Promise.reject(new Error("read-only TV query accepts no arguments"));
      var id="goya-request-"+(++sequence),ws=socket,epoch=generation;
      return new Promise(function(resolve,reject){
        var timer=setTimeout(function(){if(epoch!==generation||!own(pending,id)) return;delete pending[id];reject(new Error("TV request timed out; action outcome is unknown and was not retried"));},requestMs);
        pending[id]={operation:operation,resolve:resolve,reject:reject,timer:timer};
        try {ws.send(JSON.stringify({id:id,type:"request",uri:DEFINITIONS[operation].uri,payload:payload}));}
        catch(e) {clearTimeout(timer);delete pending[id];reject(new Error("TV request could not be sent"));close("disconnected","TV connection failed; no actions were retried");}
      });
    }
    return {
      pair:pair,
      request:request,
      disconnect:function(){close("disconnected","TV control disconnected");},
      forget:function(){clearKey();close("unpaired","Saved TV control credentials were forgotten on this app");},
      state:function(){var copy={};operations.forEach(function(op){copy[op]=access[op];});return {contract:CONTRACT,phase:phase,pending:Object.keys(pending).length,operations:copy};}
    };
  }
  global.GoyaWebosControl={contract:CONTRACT,create:create,endpointAllowed:endpointAllowed,isAccessDenied:denied};
})(typeof window!=="undefined"?window:globalThis);
