/* Compiler-owned XMLTV client. Only channel numbers and selected programme
   summaries are retained; the full provider feed is never put in storage. */
  var FREEVIEW = __FREEVIEW_CONFIG__;
  var guideCache = null, guideDownload = null, guideAbort = null;
  var regionPreference = null, autoRegion = null, geoPending = false, geoDone = false;
  var CACHE_KEY = "arachnid.freeview.v1", GEO_KEY = "arachnid.freeview.region.v1";
  var guideRefreshMs = 6 * 60 * 60 * 1000;

  function regionIndex() {
    var value = CONFIG.region ? A.get(CONFIG.region) : 0;
    return Number.isInteger(value) && value > 0 && value <= FREEVIEW.regions.length ? value - 1 : (autoRegion === null ? 0 : autoRegion);
  }
  function regionLabel() {
    var value = CONFIG.region ? A.get(CONFIG.region) : 0;
    return FREEVIEW.regions[regionIndex()][0] + (value > 0 ? " · selected" : autoRegion !== null ? " · automatic estimate" : " · location unavailable; choose region in Settings");
  }
  function nearestRegion(latitude, longitude, nation) {
    if (!isFinite(latitude) || !isFinite(longitude) || latitude < 49 || latitude > 61 || longitude < -9 || longitude > 2) return null;
    var best = null, distance = Infinity;
    for (var i = 0; i < FREEVIEW.regions.length; i++) {
      var r = FREEVIEW.regions[i];
      if (nation && r[7] !== nation) continue;
      var dx = (longitude-r[2])*Math.cos(latitude*Math.PI/180), dy=latitude-r[1], d=dx*dx+dy*dy;
      if (d < distance) { best=i;distance=d; }
    }
    return best;
  }
  function locateRegion() {
    if (geoDone || geoPending || (CONFIG.region && A.get(CONFIG.region) > 0)) return;
    geoPending = true;
    var controller = new AbortController(), timer = setTimeout(function () { controller.abort(); },7000);
    /* Approximate public-IP geolocation. No precise browser location is
       requested, and only the derived region index is cached locally. */
    fetch("https://ipwho.is/",{signal:controller.signal,credentials:"omit"}).then(function (r) {
      if (!r.ok) throw new Error("location lookup unavailable"); return r.json();
    }).then(function (r) {
      if (r.success !== true || ["GB","JE","GG"].indexOf(r.country_code) < 0) return;
      var reported = typeof r.region === "string" ? r.region.toLowerCase() : "";
      var nation = r.country_code === "JE" || r.country_code === "GG" ? "Channel Islands" : reported === "wales" ? "Wales" : reported === "scotland" ? "Scotland" : reported === "northern ireland" ? "Northern Ireland" : reported === "england" ? "England" : null;
      var found = nearestRegion(r.latitude,r.longitude,nation);
      if (found !== null) {
        autoRegion=found;
        try { localStorage.setItem(GEO_KEY,JSON.stringify({region:found,at:Date.now()})); } catch(e) { /* optional cache */ }
      }
    }).catch(function () { /* Settings supplies a manual region when lookup is unavailable. */ }).then(function () {
      clearTimeout(timer);geoPending=false;geoDone=true;
      if (!stopped && !document.hidden) syncGuideRegion();
    });
  }
  function freeviewChannels() {
    var r=FREEVIEW.regions[regionIndex()], nation=r[7], list=[];
    function add(number,name,id) { list.push({channelNumber:String(number),channelName:name,epgId:id,channelId:typeof nativeChannelIds==="object" && nativeChannelIds[number] || null}); }
    add(1,"BBC One",r[3]);add(2,"BBC Two",r[4]);
    add(3,nation === "Scotland" ? (r[5] === "ITV1Border.uk" ? "ITV1 Border" : "STV") : nation === "Northern Ireland" ? "UTV" : "ITV1",r[5]);
    add(4,nation === "Wales" ? "S4C" : "Channel 4",nation === "Wales" ? "S4C.uk" : r[6]);
    if (nation === "Wales") add(7,"Channel 4",r[6]);
    if (nation === "Scotland") { add(7,"BBC ALBA","BBCAlba.uk");add(9,"BBC Scotland","BBCScotland.uk");add(24,"BBC Four","BBCFourHD.uk"); }
    else add(9,"BBC Four","BBCFourHD.uk");
    for (var i=0;i<FREEVIEW.channels.length;i++) { var c=FREEVIEW.channels[i];add(c[0],c[1],c[2]); }
    add(101,"BBC One HD",r[3]);add(102,"BBC Two HD",r[4]);add(103,(nation === "Scotland" ? "STV" : nation === "Northern Ireland" ? "UTV" : "ITV1")+" HD",r[5]);
    add(104,nation === "Wales" ? "S4C HD" : "Channel 4 HD",nation === "Wales" ? "S4C.uk" : r[6]);
    add(106,nation === "Scotland" ? "BBC Scotland HD" : "BBC Four HD",nation === "Scotland" ? "BBCScotland.uk" : "BBCFourHD.uk");
    add(107,"BBC Three HD","BBCThreeHD.uk");
    if(nation === "Scotland") add(108,"BBC Four HD","BBCFourHD.uk");
    if(nation === "Wales") add(110,"Channel 4 HD",r[6]);
    if(nation === "Northern Ireland") { add(53,"TG4","TG4.ie");add(54,"RTÉ One","RTEOne.ie");add(55,"RTÉ Two","RTE2.ie"); }
    list.sort(function(a,b){return Number(a.channelNumber)-Number(b.channelNumber);});return list;
  }
  function xmlTime(raw) {
    var m=/^(\d{4})(\d{2})(\d{2})(\d{2})(\d{2})(\d{2})\s+([+-])(\d{2})(\d{2})$/.exec(raw || "");
    if(!m || +m[2]<1 || +m[2]>12 || +m[3]<1 || +m[3]>31 || +m[4]>23 || +m[5]>59 || +m[6]>59 || +m[8]>23 || +m[9]>59) return NaN;
    var date=new Date(Date.UTC(+m[1],+m[2]-1,+m[3],+m[4],+m[5],+m[6]));
    if(date.getUTCDate()!==+m[3]) return NaN;
    return +date-(m[7]==="+"?1:-1)*(+m[8]*60 + +m[9])*60000;
  }
  function xmlText(raw) {
    var out="", pattern=/<!\[CDATA\[([\s\S]*?)\]\]>|&(#x[0-9a-fA-F]+|#\d+|amp|lt|gt|quot|apos);|<[^>]*>|([^<&]+)/g, m;
    while((m=pattern.exec(raw))) {
      if(m[1]!==undefined) out+=m[1];
      else if(m[2]) {
        var entity=m[2], names={amp:"&",lt:"<",gt:">",quot:'"',apos:"'"};
        if(names[entity]) out+=names[entity];
        else { var code=entity.indexOf("#x")===0?parseInt(entity.slice(2),16):parseInt(entity.slice(1),10);if(code>0&&code<=1114111&&(code<55296||code>57343)) out+=String.fromCodePoint(code); }
      } else if(m[3]) out+=m[3];
    }
    return out.replace(/\s+/g," ").trim().slice(0,240);
  }
  function xmlAttribute(tag,key) { var m=new RegExp("\\b"+key+"\\s*=\\s*([\"'])(.*?)\\1").exec(tag);return m ? xmlText(m[2]) : ""; }
  function xmlReader(now) {
    var buffer="", tail="", bytes=0, count=0, seenRoot=false, closed=false, ids=Object.create(null), programmes=Object.create(null);
    FREEVIEW.channels.forEach(function(c){ids[c[2]]=true;});
    FREEVIEW.regions.forEach(function(r){for(var i=3;i<=6;i++) if(r[i]) ids[r[i]]=true;});
    ["S4C.uk","BBCAlba.uk","BBCScotland.uk","BBCFourHD.uk","BBCThreeHD.uk","TG4.ie","RTEOne.ie","RTE2.ie"].forEach(function(id){ids[id]=true;});
    return {
      push:function(chunk) {
        bytes+=chunk.length;
        if(bytes>40*1024*1024) throw new Error("guide exceeds download limit");
        var probe=tail+chunk;
        if(/<!DOCTYPE|<!ENTITY/i.test(probe)) throw new Error("unsupported XML declaration");
        if(/<tv(?:\s|>)/.test(probe)) seenRoot=true;
        if(/<\/tv\s*>/.test(probe)) closed=true;
        tail=probe.slice(-64);buffer+=chunk;
        while(true) {
          var start=buffer.indexOf("<programme ");
          if(start<0) {buffer=buffer.slice(-64);break;}
          if(start>0) buffer=buffer.slice(start);
          var end=buffer.indexOf("</programme>");
          if(end<0) {if(buffer.length>1024*1024) throw new Error("oversized programme");break;}
          var block=buffer.slice(0,end), tag=block.slice(0,block.indexOf(">")+1);buffer=buffer.slice(end+12);
          var id=xmlAttribute(tag,"channel"), begin=xmlTime(xmlAttribute(tag,"start")), stop=xmlTime(xmlAttribute(tag,"stop"));
          if(!ids[id] || !isFinite(begin) || !isFinite(stop) || stop<=begin || stop<=now || begin>now+48*3600000) continue;
          var title=/<title(?:\s[^>]*)?>([\s\S]*?)<\/title>/.exec(block);
          if(!title) continue;
          if(++count>16000) throw new Error("too many programme summaries");
          (programmes[id]||(programmes[id]=[])).push([begin,stop,xmlText(title[1])]);
        }
      },
      finish:function() {
        if(!seenRoot || !closed || !count) throw new Error("guide is empty, expired or incomplete");
        for(var id in programmes) programmes[id].sort(function(a,b){return a[0]-b[0];});
        return {version:1,at:now,source:FREEVIEW.source,programmes:programmes};
      }
    };
  }
  function restoreFreeview() {
    try {
      var saved=JSON.parse(localStorage.getItem(CACHE_KEY)||"null");
      if(saved && saved.version===1 && saved.source===FREEVIEW.source && typeof saved.at==="number" && saved.at<=Date.now() && Date.now()-saved.at<48*3600000 && saved.programmes && !Array.isArray(saved.programmes)) {
        var valid=Object.create(null), count=0;
        for(var id in saved.programmes) if(Object.prototype.hasOwnProperty.call(saved.programmes,id)) {
          var list=saved.programmes[id];if(!Array.isArray(list)) continue;
          valid[id]=list.filter(function(p){return Array.isArray(p)&&p.length===3&&Number.isFinite(p[0])&&Number.isFinite(p[1])&&p[1]>p[0]&&typeof p[2]==="string"&&p[2].length<=240;});
          count+=valid[id].length;
        }
        if(count>0&&count<=16000) {saved.programmes=valid;guideCache=saved;}
      }
      var geo=JSON.parse(localStorage.getItem(GEO_KEY)||"null");
      if(geo&&Number.isInteger(geo.region)&&geo.region>=0&&geo.region<FREEVIEW.regions.length&&geo.at<=Date.now()&&Date.now()-geo.at<86400000) {autoRegion=geo.region;geoDone=true;}
    } catch(e) { /* malformed or unavailable storage is ignored */ }
  }
  function downloadFreeview() {
    if(guideDownload) return guideDownload;
    guideAbort=new AbortController();var controller=guideAbort, timer=setTimeout(function(){controller.abort();},45000), parser=xmlReader(Date.now());
    guideDownload=fetch(FREEVIEW.source,{signal:controller.signal,credentials:"omit",cache:"no-cache"}).then(function(response){
      if(!response.ok || !response.body || !response.body.getReader) throw new Error("guide download unavailable (HTTP "+response.status+")");
      var length=Number(response.headers.get("content-length"));if(length>40*1024*1024) throw new Error("guide exceeds download limit");
      var reader=response.body.getReader(),decoder=new TextDecoder("utf-8");
      function read() {return reader.read().then(function(part){
        if(part.done){parser.push(decoder.decode());return parser.finish();}
        try{parser.push(decoder.decode(part.value,{stream:true}));}catch(e){reader.cancel();throw e;}
        return read();
      });}
      return read();
    }).then(function(cache){guideCache=cache;try{localStorage.setItem(CACHE_KEY,JSON.stringify(cache));}catch(e){ /* storage limits do not prevent a live guide */ }return cache;});
    guideDownload=guideDownload.then(function(cache){clearTimeout(timer);guideDownload=null;guideAbort=null;return cache;},function(e){clearTimeout(timer);guideDownload=null;guideAbort=null;throw e;});
    return guideDownload;
  }
  function freeviewProgrammes() {
    var list=[];
    if(!guideCache) return list;
    channels.slice(page*4,page*4+4).forEach(function(c){
      (guideCache.programmes[c.epgId]||[]).forEach(function(p){list.push({channelId:c.channelNumber,programName:p[2],startTime:new Date(p[0]).toISOString(),endTime:new Date(p[1]).toISOString()});});
    });
    return list;
  }
  function showFreeview(note) {
    if(stopped || document.hidden) return;
    var data=freeviewProgrammes();rows(data,guideEpoch);
    publish({guide_status:"Freeview-EPG · "+regionLabel()+" · page "+(page+1)+" of "+Math.ceil(channels.length/4)+(note?" · "+note:"")});
  }
  function syncGuideRegion() {
    var next=regionIndex();publish({region_label:regionLabel()});
    if(regionPreference===next) return;
    regionPreference=next;page=0;guideBusy=false;lastGuide=0;channels=freeviewChannels();guideEpoch++;stopPreview();showFreeview(guideCache?"cached listings":"loading listings");
  }
  restoreFreeview();
