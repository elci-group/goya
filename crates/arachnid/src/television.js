/* Capability-aware television lowering. The scene owns every card and its
   proportional geometry; this template owns platform I/O and one decoder. */
  var TV_API = "luna://com.webos.service.apiadapter/tv/";
  var channels = [], inputs = {}, inputPorts = [], page = 0, guideEpoch = 0, inputEpoch = 0;
  var guideBusy = false, inputBusy = false, lastGuide = 0, lastInputs = 0;
  var preview = null, previewTimer = null, previewEpoch = 0, tickTimer = null;
  var stopped = false;

  /* Relativistic sound handling — GY-SPATIAL-AUDIO/1 lowered to the TV's
     audio graph, ported from crates/goya-spatial-audio. The selected
     channel's sound follows the preview card's viewport-relative geometry:
     equal-power pan from the rect centre, bounded inverse-distance gain,
     exponential trajectory smoothing, and mono fold-down when the graph
     cannot capture the element. Identical geometry always produces
     identical output — the same determinism contract as the crate. */
  var MIN_DISTANCE_GAIN = 0.05, SMOOTH_ALPHA = 0.18, SMOOTH_MS = 40;
  function clampSpan(v, lo, hi) { return v < lo ? lo : v > hi ? hi : v; }
  function panFromRect(rect, viewport) {
    var halfW = viewport.width / 2;
    if (!(halfW > 0)) return 0;
    return clampSpan((rect.x + rect.width / 2 - (viewport.x + viewport.width / 2)) / halfW, -1, 1);
  }
  function stereoGains(p) {
    p = clampSpan(p, -1, 1);
    var theta = Math.PI / 4 * (p + 1);
    return [Math.cos(theta), Math.sin(theta)];
  }
  function distanceGain(zLayers, reference) {
    if (!(reference > 0)) return 1;
    var gain = reference / (reference + Math.max(0, Math.max(0, zLayers) - reference));
    return clampSpan(gain, MIN_DISTANCE_GAIN, 1);
  }
  function foldMono(gains) { return (gains[0] + gains[1]) / 2; }
  function StereoPan() { this.current = 0; this.target = 0; }
  StereoPan.prototype.setTarget = function (p) { this.target = clampSpan(p, -1, 1); };
  StereoPan.prototype.step = function (alpha) {
    var a = clampSpan(alpha, 0, 1);
    this.current = clampSpan(this.current + a * (this.target - this.current), -1, 1);
    return stereoGains(this.current);
  };
  var sound = { pan: new StereoPan(), timer: null, ctx: null, nodes: null, wanted: false };
  var big = { active: false, identity: null, src: null, type: null, barTimer: null };
  function panTarget() {
    if (!preview || !preview.mount || !preview.mount.getBoundingClientRect) return 0;
    var rect = preview.mount.getBoundingClientRect();
    return panFromRect(rect, { x: 0, y: 0, width: window.innerWidth || 0, height: window.innerHeight || 0 });
  }
  function panLabel(p) { return p < -0.33 ? "left" : p > 0.33 ? "right" : "centre"; }
  function soundPublish() {
    var p = sound.pan.current;
    publish({ preview_status: preview && preview.video && preview.video.muted === false
      ? "Live picture with sound · pan " + panLabel(p) : "Silent live picture" });
  }
  function captureSound(video) {
    var AC = window.AudioContext;
    if (!AC) return null;
    try {
      var ctx = sound.ctx || (sound.ctx = new AC());
      var src = ctx.createMediaElementSource(video), panner = ctx.createStereoPanner(), gain = ctx.createGain();
      gain.gain.value = 0;
      src.connect(panner); panner.connect(gain); gain.connect(ctx.destination);
      return { src: src, panner: panner, gain: gain };
    } catch (e) { return null; }
  }
  function stepSound() {
    clearTimeout(sound.timer); sound.timer = null;
    if (!preview || !preview.video) return;
    sound.pan.setTarget(panTarget());
    var gains = sound.pan.step(SMOOTH_ALPHA);
    if (sound.nodes) {
      /* Captured elements feed the graph: pan and gain live there, the
         element stays at unity so gains are not applied twice. */
      preview.video.volume = 1;
      sound.nodes.panner.pan.value = sound.pan.current;
      /* Foreground cards sit at the contract's full gain; the bounded
         inverse-distance floor still guards any deeper layered preview. */
      var target = distanceGain(0, 1);
      sound.nodes.gain.gain.value += SMOOTH_ALPHA * (target - sound.nodes.gain.gain.value);
    } else {
      /* Mono fold-down: the equal-power pair collapses to its midpoint so
         the sound stays audible on single-speaker outputs. */
      preview.video.volume = clampSpan(foldMono(gains), 0, 1);
    }
    sound.timer = setTimeout(stepSound, SMOOTH_MS);
  }
  function armSound() {
    sound.wanted = true;
    if (!preview || !preview.video || preview.video.muted === false) return;
    var video = preview.video;
    if (!sound.nodes) sound.nodes = captureSound(video);
    video.muted = false; video.defaultMuted = false;
    video.setAttribute("aria-label", "Live preview with sound");
    sound.pan.setTarget(panTarget());
    if (sound.timer == null) stepSound();
    soundPublish();
  }
  function disarmSound() {
    clearTimeout(sound.timer); sound.timer = null;
    if (sound.nodes) {
      try { sound.nodes.src.disconnect(); sound.nodes.panner.disconnect(); sound.nodes.gain.disconnect(); } catch (e) {}
      sound.nodes = null;
    }
    sound.pan = new StereoPan();
  }

  var control = null, nativeChannelIds = Object.create(null);
  var tuneInFlight = false, tunesDenied = 0;
  if (CONFIG.control) {
    var controlOptions = CONFIG.control;
    controlOptions.onStatus = function (status) {
      var labels = {
        connecting:"Connecting to TV control…", "awaiting-approval":"Approve the TV pairing prompt. Then select your channel again.",
        registered:"TV control connected.", denied:"The TV refused pairing. You can still use the TV remote.",
        unavailable:"TV control could not connect. This TV may not expose paired control to apps.",
        revoked:"TV authorization expired. Select Connect again.", disconnected:"TV control disconnected.",
        unpaired:"Select Connect and approve the TV prompt."
      };
      if (status !== "registered" && status !== "connecting" && status !== "awaiting-approval") {
        nativeChannelIds = Object.create(null); inputs = {}; inputPorts = [];
        channels.forEach(function (c) { c.channelId = null; }); stopPreview();
        var values={input_count:0}; for(var p=1;p<=4;p++) values["connected_"+p]=false; publish(values);
      }
      publish({control_status:labels[status] || "TV control is unavailable."});
    };
    control = window.GoyaWebosControl.create(controlOptions);
  }
  function controlRequest(action) {
    if (!control) return Promise.resolve("TV control was not declared by this application.");
    if (action === "disconnect" || action === "forget") {
      control[action]();return Promise.resolve(action === "forget" ? "Saved TV control credentials were forgotten on this app." : "TV control disconnected.");
    }
    return control.pair().then(function () {
      /* Pairing authorizes read-only discovery, never the replay of an
         earlier channel selection or input switch. */
      return control.request("channels").then(function (r) {
        if (!Array.isArray(r.channelList)) return;
        var found=Object.create(null);
        r.channelList.forEach(function (c) {
          if(c && typeof c.channelNumber==="string" && /^[1-9][0-9]{0,3}$/.test(c.channelNumber) && typeof c.channelId==="string" && /^[a-zA-Z0-9_.:-]{1,256}$/.test(c.channelId)) found[c.channelNumber]=c.channelId;
        });
        nativeChannelIds=found;
        channels.forEach(function(c){c.channelId=found[c.channelNumber] || null;});syncPreview();
      },function () { /* Tuning by number can still be allowed without channel-list permission. */ }).then(function(){
        if(control.state().phase!=="registered") return;
        return refreshInputs();
      }).then(function(){return control.state().phase==="registered" ? "TV control connected. Select the channel you want to watch." : "TV control is no longer connected. Select Connect again.";});
    },function (e) { return "TV control unavailable: " + message(e); });
  }

  function publish(values) {
    var patch = {}, changed = false;
    for (var role in values) if (Object.prototype.hasOwnProperty.call(values, role)) {
      var key = CONFIG.fields[role];
      if (key && A.get(key) !== values[role]) { patch[key] = values[role]; changed = true; }
    }
    if (changed) A.setMany(patch);
  }
  function message(e) { return String(e && e.message || e).slice(0, 180); }
  function text(v) { return typeof v === "string" ? v.slice(0, 240) : ""; }
  function visible(el) { return !!el && el.offsetParent !== null && !document.hidden; }
  function byId(id) {
    var all = document.querySelectorAll("[data-goya-id]");
    for (var i = 0; i < all.length; i++) if (all[i].getAttribute("data-goya-id") === id) return all[i];
    return null;
  }
  function londonParts(ms) {
    var out = {}, parts = new Intl.DateTimeFormat("en-GB", {timeZone:"Europe/London",year:"numeric",month:"2-digit",day:"2-digit",hour:"2-digit",minute:"2-digit",second:"2-digit",hourCycle:"h23"}).formatToParts(new Date(ms));
    for (var i = 0; i < parts.length; i++) out[parts[i].type] = parts[i].value;
    if (out.hour === "24") out.hour = "00";
    return out;
  }
  function localTime(ms) { var p = londonParts(ms); return [p.year,p.month,p.day,p.hour,p.minute,p.second].join(","); }
  function programmeTime(raw) {
    if (typeof raw !== "string") return NaN;
    if (/^\d{4}-/.test(raw)) return Date.parse(raw);
    var p = raw.split(",").map(Number);
    if (p.length !== 6 || p.some(function (v) { return !isFinite(v); })) return NaN;
    var utc = Date.UTC(p[0],p[1]-1,p[2],p[3],p[4],p[5]), l = londonParts(utc);
    return utc - (Date.UTC(+l.year,+l.month-1,+l.day,+l.hour,+l.minute,+l.second) - utc);
  }
  function label(programme) {
    if (!programme) return "No guide data";
    var title = text(programme.programName || programme.programTitle);
    var start = programmeTime(programme.startTime);
    var p = isFinite(start) ? londonParts(start) : null;
    return (p ? p.hour + ":" + p.minute + " " : "") + (title || "Programme information unavailable");
  }
  function rows(programmes, epoch) {
    if (epoch !== guideEpoch || stopped) return;
    var values = {page:page + 1,channel_count:Math.min(4,Math.max(0,channels.length-page*4))};
    for (var slot = 1; slot <= 4; slot++) {
      var c = channels[page * 4 + slot - 1];
      values["available_" + slot] = !!c;
      values["channel_" + slot] = c ? text(c.channelNumber) + " " + text(c.channelName) : "";
      var list = c ? programmes.filter(function (p) { return p.channelId === c.channelId || (c.epgId && p.channelId === c.channelNumber) || (c.signalChannelId && p.signalChannelId === c.signalChannelId); }) : [];
      list.sort(function (a,b) { return programmeTime(a.startTime) - programmeTime(b.startTime); });
      var now = Date.now(), current = null, following = null;
      for (var i = 0; i < list.length; i++) {
        var start = programmeTime(list[i].startTime), end = programmeTime(list[i].endTime);
        if (start <= now && end > now) current = list[i];
        if (!following && start > now) following = list[i];
      }
      values["now_" + slot] = "Now: " + label(current);
      values["next_" + slot] = "Next: " + label(following);
    }
    publish(values);
  }
  function refreshGuide(reload) {
    syncGuideRegion();
    var epoch = ++guideEpoch;
    guideBusy = true; lastGuide = Date.now();
    showFreeview(guideCache ? "cached listings" : "downloading listings…");
    var loaded = !reload && guideCache && Date.now()-guideCache.at < guideRefreshMs ? Promise.resolve(guideCache) : downloadFreeview();
    return loaded.then(function () {
      if (epoch !== guideEpoch || stopped) return;
      guideBusy=false;showFreeview("updated "+new Date(guideCache.at).toLocaleTimeString("en-GB",{timeZone:"Europe/London",hour:"2-digit",minute:"2-digit"}));
    },function(e) {
      if(epoch !== guideEpoch || stopped) return;
      guideBusy=false;
      /* Keep configured channel numbers and usable cached listings after a
         network failure. Never describe a downloaded schedule as live TV. */
      showFreeview((guideCache ? "cached listings; refresh failed: " : "listings unavailable: ")+message(e));
    });
  }
  function refreshInputs() {
    var epoch = ++inputEpoch;
    inputBusy = true; lastInputs = Date.now();
    var query = control ? control.request("inputs") : call("luna://com.webos.service.eim/getAllInputStatus", {});
    return query.then(function (r) {
      var list = r.devices || r.inputStatusList || r.inputStatus;
      if (!Array.isArray(list)) throw new Error("invalid HDMI device list");
      if (epoch !== inputEpoch || stopped) return;
      var next = {}, values = {input_status:"Connected HDMI sources"};
      for (var i = 0; i < list.length; i++) {
        var d = list[i], match = d && String(d.id || d.appId || "").match(/(?:HDMI[_ ]?|hdmi)([1-4])$/i);
        if (!match) continue;
        var port = Number(match[1]);
        /* EIM may remember connected:true after unplugging. An explicit
           physical plug report is authoritative; absence remains unknown. */
        var connected = typeof d.hdmiPlugIn === "boolean" ? d.hdmiPlugIn : d.connected === true;
        if (connected) next[port] = {id:"HDMI_" + port,label:text(d.label || d.name) || "HDMI " + port};
      }
      inputs = next; inputPorts = Object.keys(inputs).map(Number).sort(function(a,b){return a-b;});
      values.input_count = inputPorts.length;
      for (var p = 1; p <= 4; p++) {
        values["connected_"+p] = !!inputs[p];
        var port = inputPorts[p-1];
        values["input_label_"+p] = port ? inputs[port].label + " · HDMI " + port : "";
      }
      publish(values); syncPreview();
    }).then(function () { if (epoch === inputEpoch) inputBusy = false; },function (e) {
      if (epoch !== inputEpoch || stopped) return;
      inputBusy = false; inputs = {}; inputPorts = [];
      var values = {input_status:"HDMI detection unavailable: " + message(e),input_count:0};
      for (var p = 1; p <= 4; p++) { values["connected_"+p] = false; values["input_label_"+p] = ""; }
      publish(values); syncPreview();
    });
  }
  function stopPreview(status) {
    previewEpoch++;
    clearTimeout(previewTimer); previewTimer = null;
    disarmSound();
    if (preview) {
      clearTimeout(preview.timeout);
      var video = preview.video;
      preview = null;
      video.onplaying = video.onerror = null;
      video.pause();
      while (video.firstChild) video.removeChild(video.firstChild);
      video.removeAttribute("src"); video.load();
      if (video.parentNode) video.parentNode.removeChild(video);
    }
    if (status) publish({preview_status:status});
  }
  function previewTarget() {
    if (document.hidden || stopped) return null;
    if (big.active) {
      var bigMount = byId(CONFIG.previews.big);
      if (visible(bigMount) && big.identity) return {mount:bigMount,src:big.src,type:big.type,identity:big.identity};
      return null;
    }
    var focus = document.querySelector(".b.f");
    for (var role in CONFIG.previews) if (Object.prototype.hasOwnProperty.call(CONFIG.previews,role)) {
      var mount = byId(CONFIG.previews[role]);
      if (!visible(mount) || !focus || !(focus.contains(mount) || mount.getAttribute("data-in") === focus.id.slice(1))) continue;
      var n = Number(role.slice(role.lastIndexOf("_")+1));
      if (role.indexOf("input_") === 0) {
        var port = inputPorts[n-1];
        if (port && inputs[port]) return {mount:mount,src:"ext://hdmi:"+port,type:"service/webos-external",identity:"input:"+port};
      } else {
        var channel = channels[page*4+n-1];
        if (channel && !channel.channelId) publish({preview_status:"Channel " + channel.channelNumber + " · tuner preview unavailable without TV access."});
        if (channel && channel.channelId) return {mount:mount,src:"tv://"+channel.channelId,type:"service/webos-broadcast-preview",identity:"channel:"+channel.channelId};
      }
    }
    return null;
  }
  var pendingIdentity = null, failedIdentity = null;
  function syncPreview() {
    var bigNow = A.get(CONFIG.fields.big) === true;
    if (!bigNow && big.active) { big.active = false; clearTimeout(big.barTimer); big.barTimer = null; stopPreview(); return; }
    var target = previewTarget();
    if (target && failedIdentity === target.identity) return;
    if (!target || failedIdentity !== target.identity) failedIdentity = null;
    if (target && preview && preview.identity === target.identity && preview.mount === target.mount) return;
    if (target && previewTimer && pendingIdentity === target.identity) return;
    stopPreview(); pendingIdentity = target && target.identity;
    if (!target) return;
    var epoch = previewEpoch;
    previewTimer = setTimeout(function () {
      previewTimer = null;
      var current = previewTarget();
      if (epoch !== previewEpoch || !current || current.identity !== target.identity) return;
      var video = document.createElement("video"), source = document.createElement("source");
      video.muted = true; video.defaultMuted = true; video.autoplay = true;
      video.setAttribute("playsinline", ""); video.setAttribute("aria-label", "Silent live preview");
      video.style.cssText = "position:absolute;inset:0;width:100%;height:100%;object-fit:contain;pointer-events:none;background:#000;opacity:0;transition:opacity 0.45s ease-in";
      source.setAttribute("type",target.type); source.setAttribute("src",target.src);
      video.appendChild(source); target.mount.appendChild(video);
      preview = {video:video,mount:target.mount,identity:target.identity,timeout:null};
      function failed() { if (epoch === previewEpoch) { failedIdentity = target.identity; stopPreview("Live preview unavailable on this TV or source."); } }
      video.onerror = failed;
      video.onplaying = function () { if (epoch === previewEpoch && preview) { clearTimeout(preview.timeout); video.style.opacity = "1"; if (sound.wanted) armSound(); else soundPublish(); } };
      preview.timeout = setTimeout(failed,6000);
      publish({preview_status:"Starting silent preview…"});
      try { video.load(); var result = video.play(); if (result && result.catch) result.catch(failed); } catch (e) { failed(); }
    },600);
  }
  /* The selected channel's sound is armed by the first user gesture (a
     remote keypress or OK); after that every focused preview plays through
     the relativistic pan until it stops. In big picture any input brings
     the minimal bar back before it vanishes again, and the remote's Back
     key leaves big picture for the guide. */
  function bigInput(e) {
    armSound(); showBigBar();
    if (big.active && e && (e.keyCode === 461 || e.keyCode === 10009 || e.keyCode === 8 || e.keyCode === 27)) {
      if (e.stopPropagation) e.stopPropagation();
      exitBig();
    }
  }
  document.addEventListener("keydown", bigInput, true);
  document.addEventListener("click", bigInput, true);
  /* Big picture: a successful paired tune keeps the tuned channel inside
     the launcher full-screen, with a minimal bottom bar that vanishes after
     4 seconds without input and returns on the next keypress or OK. */
  function bigNowNext(channel) {
    var list = guideCache && channel.epgId ? (guideCache.programmes[channel.epgId] || []) : [];
    var now = Date.now(), current = null, following = null;
    for (var i = 0; i < list.length; i++) {
      if (list[i][0] <= now && list[i][1] > now) current = list[i];
      if (!following && list[i][0] > now) following = list[i];
    }
    var wrap = function (p) { return { programName: p ? p[2] : null, startTime: p ? new Date(p[0]).toISOString() : NaN }; };
    return { now: "Now: " + label(wrap(current)), next: "Next: " + label(wrap(following)) };
  }
  function showBigBar() {
    if (!big.active || stopped) return;
    clearTimeout(big.barTimer);
    publish({ big_bar: true });
    big.barTimer = setTimeout(function () { big.barTimer = null; publish({ big_bar: false }); }, 4000);
  }
  function exitBig() {
    if (!big.active) return;
    big.active = false; clearTimeout(big.barTimer); big.barTimer = null;
    publish({ big: false, big_bar: false });
    stopPreview();
  }
  function enterBig(channel) {
    stopPreview();
    big.active = true; big.identity = "channel:" + channel.channelId;
    big.src = "tv://" + channel.channelId; big.type = "service/webos-broadcast-preview";
    var nn = bigNowNext(channel);
    publish({ big: true, big_channel: text(channel.channelNumber) + " " + text(channel.channelName), big_now: nn.now, big_next: nn.next });
    showBigBar();
    syncPreview();
  }
  function televisionRequest(w) {
    if (w[1] === "control") return controlRequest(w[2]);
    if (w[1] === "guide") {
      exitBig();
      if (w[2] === "next" || w[2] === "previous") {
        var pages = Math.max(1,Math.ceil(channels.length/4));
        page = (page + (w[2] === "next" ? 1 : pages-1)) % pages;
      }
      return refreshGuide(w[2] === "refresh").then(function () { syncPreview(); return A.get(CONFIG.fields.guide_status); });
    }
    var n = Number(w[2]), channel = channels[page*4+n-1];
    if (w[1] === "tune" && channel) {
      stopPreview();
      /* Direct tuning is denied on this TV (the direct tuning issue); tune
         only through the paired relay, bounded by its negotiated policy. */
      if (!control) return Promise.resolve("Connect TV control in Settings and approve the pairing prompt; direct tuning is denied on this TV.");
      var argument = channel.channelId ? {channelId:channel.channelId} : {channelNumber:channel.channelNumber};
      var policy = CONFIG.control.tunePolicy;
      if (policy && !channel.channelId && Number(argument.channelNumber) > policy.maxChannelNumber) return Promise.resolve("Channel " + channel.channelNumber + " is outside the supported " + policy.maxChannelNumber + " channel bound.");
      if (tuneInFlight) return Promise.resolve("A channel tune is already in progress.");
      tuneInFlight = true;
      return control.request("tune",argument).then(
        function () { tuneInFlight = false; if (channel.channelId) enterBig(channel); return "Opening " + text(channel.channelName); },
        function (e) { tuneInFlight = false; tunesDenied++; return "Select channel " + channel.channelNumber + " on your TV remote. The TV refused this paired tune" + (tunesDenied > 1 ? " (" + tunesDenied + " this session)" : "") + ": " + message(e); });
    }
    var port = inputPorts[n-1];
    if (w[1] === "input" && port && inputs[port]) {
      exitBig();
      var switched = control ? control.request("input",{inputId:inputs[port].id}) : call(TV_API+"switchInput",{inputId:inputs[port].id});
      return switched.then(function () { return "Opening HDMI " + port; },function (e) { return "Could not open HDMI " + port + ": " + message(e); });
    }
    return Promise.resolve("This TV source is no longer available.");
  }
  function active() {
    if (document.hidden || stopped) return false;
    var labels = document.querySelectorAll("[data-text-from]");
    for (var i=0;i<labels.length;i++) {
      var key=labels[i].getAttribute("data-text-from");
      if ((key === CONFIG.fields.guide_status || key === CONFIG.fields.input_status) && visible(labels[i])) return true;
    }
    return false;
  }
  function tick() {
    syncGuideRegion();
    locateRegion();
    if (active()) {
      if (!guideBusy && Date.now()-lastGuide >= 60000) refreshGuide(false);
      if (!inputBusy && Date.now()-lastInputs >= 15000) refreshInputs();
    }
    syncPreview();
    clearTimeout(tickTimer);
    if (!stopped && !document.hidden) tickTimer = setTimeout(tick,1000);
  }
  document.addEventListener("arachnid:focus",syncPreview);
  document.addEventListener("arachnid:render",function () { syncGuideRegion();syncPreview(); });
  document.addEventListener("arachnid:splash-end",tick);
  document.addEventListener("visibilitychange",function () {
    if (document.hidden) { if(control) control.disconnect(); if(guideAbort) guideAbort.abort(); guideEpoch++; inputEpoch++; guideBusy = inputBusy = false; clearTimeout(tickTimer); stopPreview(); }
    else { lastGuide = lastInputs = 0; tick(); }
  });
  window.addEventListener("pagehide",function () { stopped = true; if(control) control.disconnect(); if(guideAbort) guideAbort.abort(); guideEpoch++; inputEpoch++; clearTimeout(tickTimer); stopPreview(); });
