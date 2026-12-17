//! Strict, retained-source browser presentation. GVI decoding is the existing
//! Arachnid runtime; spatial observations use AVR exact lookup, then the
//! explicitly authored live fallback. No spatial or graphic node is dropped.
use super::*;
use base64::Engine;
use goya_avr::{canonical::{compile, CompilationBudget, CompileReport}, domain::ObservationDomain,
    ingestion::{Observer, SpatialSource}, retrieval::{resolve, Resolution}, sampling::SamplingPolicy};
use goya_avr_rugid::RugidShapeSource;
use goya_executable::D1Value;
use goya_lang::{Condition, ConditionOp, InteractionValue, ParsedScene, PhrasingClass, SpatialContent, SpatialDomain};
use goya_sdk::D1Application;
use serde_json::{json, Value};

fn strict(source: &str) -> Result<ParsedScene, String> {
    goya_lang::parse_strict_gssh5_live(source).map_err(|e| {
        format!("GSSH/5-live {} bytes {}..{} {:?}", e, e.range.start, e.range.end,
            &source[e.range.start..e.range.end])
    })
}
pub fn admission(source: &str) -> Result<String, String> {
    let p = strict(source)?;
    Ok(format!("admitted GSSH/5-live: {} graphics, {} authored elements, {} interactions",
        p.declarations.graphics.len(), p.entries.iter().filter(|e| matches!(e.kind.as_str(), "cell"|"button"|"input")).count(), p.scene.interactions.len()))
}
fn value(v: &InteractionValue) -> Value {
    match v { InteractionValue::Int(v)=>json!(v), InteractionValue::Text(v)=>json!(v), InteractionValue::Bool(v)=>json!(v) }
}
fn condition(c: &Option<Condition>) -> Value {
    c.as_ref().map_or(Value::Null, |c| json!({"key":c.key,"op":if c.op==ConditionOp::Is {"is"} else {"at-least"},"value":value(&c.value)}))
}
struct Spatial {
    source: RugidShapeSource,
    inventory: CompileReport,
    fallback: bool,
    zoom: bool,
}
impl Spatial {
    fn load(base: &Path, model: &goya_lang::SpatialModel) -> Result<Self, String> {
        let base = base.canonicalize().map_err(|e|e.to_string())?;
        let asset = base.join(&model.source).canonicalize().map_err(|e|format!("spatial asset {}: {e}", model.source))?;
        if !asset.starts_with(&base) { return Err("spatial source escapes scene directory".into()); }
        let text = fs::read_to_string(asset).map_err(|e|e.to_string())?;
        let source = RugidShapeSource::from_rdf(&text)?;
        let domain = match model.observation.domain {
            SpatialDomain::Spherical=>ObservationDomain::Spherical,
            SpatialDomain::Hemispherical=>ObservationDomain::Hemispherical,
            SpatialDomain::Orbital=>ObservationDomain::Orbital,
            _=>return Err("Studio does not yet host navigation environments".into())
        };
        let inventory = compile(&source, domain, &SamplingPolicy {initial_samples:64,distance:2.0,fov_deg:60.0},
            &CompilationBudget {max_observations:64,max_payload_bytes:8<<20}).map_err(|e|format!("AVR compile: {e:?}"))?;
        if !inventory.complete {return Err("incomplete AVR inventory".into());}
        Ok(Self {source, inventory, fallback:model.rendering.fallback.is_some(),zoom:model.observation.zoom})
    }
    fn observe(&self, o: Observer) -> Result<Value,String> {
        if ![o.azimuth_deg,o.elevation_deg,o.distance].iter().all(|v|v.is_finite()) || !(-90.0..=90.0).contains(&o.elevation_deg) || !(1.0..=4.0).contains(&o.distance) || (!self.zoom && o.distance!=2.0) {
            return Err("observation outside Studio's bounded zoom/domain".into());
        }
        if !goya_avr::ingestion::observer_in_domain(&self.inventory.inventory.domain, &o) {return Err("observation outside authored domain".into());}
        let (payload,tier) = match resolve(&self.inventory,&o) {
            Resolution::Exact(p)=>(p.clone(),"exact"),
            Resolution::Unsupported(_) if self.fallback=>(self.source.render(&o).map_err(|e|format!("RUGID: {e:?}"))?,"live"),
            Resolution::Unsupported(e)=>return Err(format!("AVR observation unavailable; live fallback refused: {e:?}"))
        };
        Ok(json!({"svg":String::from_utf8(payload.bytes).map_err(|e|e.to_string())?,"tier":tier,"azimuth":o.azimuth_deg,"elevation":o.elevation_deg,"distance":o.distance}))
    }
}
struct Preview {
    parsed: ParsedScene,
    manifest: Value,
    app: D1Application,
    spatial: BTreeMap<String,Spatial>,
}
impl Preview {
    fn prepare(source: &str, base: &Path) -> Result<Self,String> {
        let parsed = strict(source)?;
        let mut graphics=serde_json::Map::new();
        for g in &parsed.declarations.graphics {
            let c=goya_scene_graphics::compile(&parsed.scene.name,g).map_err(|e|format!("@graphic {}: {e}",g.name))?;
            // Compilation already verifies every GVI state against its source model.
            graphics.insert(g.name.clone(),json!({"bytes":base64::engine::general_purpose::STANDARD.encode(&c.bytes),"sha256":c.sha256,
                "width":c.width,"height":c.height,"states":c.states,"projections":c.projections,
                "dims":c.dims.iter().map(|(name,values,step)|json!({"name":name,"values":values,"step_ms":step})).collect::<Vec<_>>()}));
        }
        let mut spatial=BTreeMap::new();
        let root=node(&parsed.scene.root,&parsed,base,&mut spatial)?;
        let mut initial=BTreeMap::new();
        if let Some((decls,_))=&parsed.declarations.state {
            for d in decls {
                let v=match &d.initial {InteractionValue::Int(v)=>D1Value::Int(*v),InteractionValue::Text(v)=>D1Value::Text(v.clone()),InteractionValue::Bool(v)=>D1Value::Bool(*v)};
                initial.insert(d.key.clone(),v);
            }
        }
        let app=D1Application::new(&parsed.scene,initial).map_err(|e|format!("D1 application: {e}"))?;
        let reports:Vec<_>=spatial.iter().map(|(id,s)|json!({"id":id,"observations":s.inventory.generated,"payload_bytes":s.inventory.store.payload_bytes(),"digest":s.inventory.canonical_digest,"coverage":"64-point mesh; other views require authored live fallback"})).collect();
        let manifest=json!({"name":parsed.scene.name,"profile":"GSSH/5-live","graphics":graphics,"root":root,"spatial":reports});
        Ok(Self {parsed,manifest,app,spatial})
    }
    fn state(&self)->Value {
        let map:serde_json::Map<String,Value>=self.app.values().iter().map(|(k,v)|(k.clone(),match v {D1Value::Int(v)=>json!(v),D1Value::Text(v)=>json!(v),D1Value::Bool(v)=>json!(v)})).collect();
        json!({"revision":self.app.revision(),"values":map})
    }
}
fn node(c:&SceneCell,p:&ParsedScene,base:&Path,spatial:&mut BTreeMap<String,Spatial>)->Result<Value,String> {
    let id=c.authored_id.as_deref().ok_or("missing admitted id")?;
    if c.is_input || c.image_from.is_some() || c.sky.is_some() || c.fill_to.is_some() || c.drift_p.is_some() || c.appear_s.is_some() {
        return Err(format!("Studio live preview does not support authored dynamic feature on {id}"));
    }
    let position=c.position_p.unwrap_or(Vec3{x:0.,y:0.,z:0.});
    let extent=c.extent_p.unwrap_or(Vec3{x:1.,y:1.,z:0.});
    let action=p.scene.interactions.iter().find(|i|i.trigger_button==c.name).and_then(|i|i.authored_id.as_ref());
    let draw=c.draw.as_ref().map(|d|json!({"graphic":d.graphic,"rules":d.rules.iter().map(|r|json!({"dimension":r.dimension,"value":r.value,"when":condition(&r.when)})).collect::<Vec<_>>()}));
    let label=c.iden.as_ref().and_then(|i|i.label_phrasing.as_ref()).and_then(|p|p.phrase(PhrasingClass::Web)).unwrap_or(&c.name);
    if let Some(content)=&c.spatial {
        match content {
            SpatialContent::Model(m)=>{spatial.insert(id.into(),Spatial::load(base,m)?);},
            _=>return Err(format!("unsupported spatial viewport {id}"))
        }
    }
    let children=c.children.iter().map(|c|node(c,p,base,spatial)).collect::<Result<Vec<_>,_>>()?;
    Ok(json!({"id":id,"label":label,"kind":if c.kind==goya_lang::CellKind::Button {"button"} else {"cell"},"position":[position.x,position.y],"extent":[extent.x,extent.y],"fill":c.fill.map(|v|format!("#{v:06x}")),"present":condition(&c.present_when),"draw":draw,"action":action,"spatial":c.spatial.is_some(),"text":c.text_phrasing.as_ref().and_then(|p|p.phrase(PhrasingClass::Web)).or(c.text.as_deref()),"children":children}))
}
fn respond(stream:&mut TcpStream,status:&str,kind:&str,body:&str) {
    let _=write!(stream,"HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",body.len());
}
pub fn serve(path:&Path,port:u16)->Result<(),String> {
    let source=read_scene_source(path)?;
    let mut preview=Preview::prepare(&source,path.parent().unwrap_or(Path::new(".")))?;
    println!("{}", admission(&source)?);
    for (name,g) in preview.manifest["graphics"].as_object().ok_or("missing graphics manifest")? {println!("GVI {name}: states={} projections={} bytes={}",g["states"],g["projections"],g["bytes"].as_str().unwrap_or("").len()*3/4);}
    println!("AVR {}",preview.manifest["spatial"]);
    let listener=TcpListener::bind(("127.0.0.1",port)).map_err(|e|e.to_string())?;
    let host=listener.local_addr().map_err(|e|e.to_string())?.to_string();
    let url=format!("http://{host}");
    println!("Studio live preview: {url} (Ctrl-C to stop)");
    if std::env::var_os("GOYA_STUDIO_NO_OPEN").is_none() {Command::new("xdg-open").arg(&url).spawn().map_err(|e|format!("open browser: {e}"))?;}
    for stream in listener.incoming() {
        let mut stream=stream.map_err(|e|e.to_string())?;
        let _=stream.set_read_timeout(Some(Duration::from_secs(3)));
        let _=stream.set_write_timeout(Some(Duration::from_secs(10)));
        let result=(||->Result<(String,String),String>{
            let bytes=read_http_request(&mut stream).map_err(|e|e.message.to_string())?;
            let req=parse_request(&bytes).map_err(|e|e.message.to_string())?;
            if req.host!=host {return Err("wrong Host".into());}
            match (req.method.as_str(),req.target.as_str()) {
                ("GET","/")=>Ok(("text/html".into(),format!("<!doctype html><meta charset=utf-8><title>{}</title><style>html,body{{margin:0;background:#0a0d17;overflow:hidden}}#stage{{position:absolute;aspect-ratio:16/9;width:min(100vw,177.7778vh);height:auto;left:50%;top:50%;transform:translate(-50%,-50%)}}.node{{position:absolute;box-sizing:border-box}}button.node{{border:0;padding:0;background:transparent;color:inherit;cursor:pointer}}button:focus-visible{{outline:2px solid #a5f6e2}}canvas,.spatial{{position:absolute;width:100%;height:100%;inset:0;pointer-events:none}}.spatial{{pointer-events:auto;touch-action:none}}.spatial svg{{width:100%;height:100%}}#error{{position:fixed;color:white;background:#900;z-index:10}}</style><div id=stage></div><output id=error role=alert></output><script src=/gvi.js></script><script src=/live.js></script>",escape_html(&preview.parsed.scene.name)))),
                ("GET","/gvi.js")=>Ok(("text/javascript".into(),arachnid::gvi_js::GVI_JS.into())),
                ("GET","/live.js")=>Ok(("text/javascript".into(),include_str!("live.js").into())),
                ("GET","/manifest")=>Ok(("application/json".into(),preview.manifest.to_string())),
                ("GET","/state")=>Ok(("application/json".into(),preview.state().to_string())),
                ("POST","/action")=>{
                    if req.origin.as_deref()!=Some(url.as_str()) {return Err("wrong Origin".into());}
                    let body:Value=serde_json::from_slice(&req.body).map_err(|e|e.to_string())?;
                    preview.app.dispatch(body["id"].as_str().ok_or("action id missing")?,BTreeMap::new()).map_err(|e|e.to_string())?;
                    Ok(("application/json".into(),preview.state().to_string()))
                },
                ("POST","/observe")=>{
                    if req.origin.as_deref()!=Some(url.as_str()) {return Err("wrong Origin".into());}
                    let b:Value=serde_json::from_slice(&req.body).map_err(|e|e.to_string())?;
                    let n=|key:&str|b[key].as_f64().map(|v|v as f32).ok_or_else(||format!("missing {key}"));
                    let s=preview.spatial.get(b["id"].as_str().ok_or("model id missing")?).ok_or("model not found")?;
                    Ok(("application/json".into(),s.observe(Observer{azimuth_deg:n("azimuth")?,elevation_deg:n("elevation")?,distance:n("distance")?,fov_deg:60.})?.to_string()))
                },
                _=>Err("unsupported request".into())
            }
        })();
        match result {Ok((kind,body))=>respond(&mut stream,"200 OK",&kind,&body),Err(e)=>respond(&mut stream,"400 Bad Request","text/plain",&e)}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE:&str=include_str!("../../../apps/prismatic.gscene");
    fn prepared()->Preview {Preview::prepare(SOURCE,Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps").as_path()).expect("retained GVI and RDF compilation")}
    #[test]
    fn prismatic_admits_and_every_declared_inventory_compiles() {
        let p=prepared();
        assert_eq!(p.manifest["graphics"].as_object().unwrap().len(),4);
        assert_eq!(p.manifest["graphics"]["optical_chamber"]["states"],25);
        assert_eq!(p.manifest["graphics"]["controls"]["states"],3);
        assert_eq!(p.spatial.len(),1);
        assert_eq!(p.parsed.scene.interactions.len(),3);
    }
    #[test]
    fn authored_actions_round_trip_all_modes_in_shared_d1_vm() {
        let mut p=prepared();
        for (action,mode) in [("action.scan",1),("action.orbit",2),("action.plate",0)] {
            p.app.dispatch(action,BTreeMap::new()).unwrap();
            assert_eq!(p.state()["values"]["mode"],mode);
        }
    }
    #[test]
    fn spatial_exact_lookup_live_orbit_zoom_and_explicit_refusal() {
        let mut p=prepared();
        let s=p.spatial.get_mut("window.gallery.rugid").unwrap();
        let policy=SamplingPolicy{initial_samples:64,distance:2.,fov_deg:60.};
        let mesh=goya_avr::sampling::sample_domain(&ObservationDomain::Spherical,&policy).unwrap();
        for o in mesh {assert_eq!(s.observe(o).unwrap()["tier"],"exact");}
        let o=Observer{azimuth_deg:25.,elevation_deg:20.,distance:2.,fov_deg:60.};
        let first=s.observe(o).unwrap();assert_eq!(first["tier"],"live");
        let orbited=s.observe(Observer{azimuth_deg:55.,..o}).unwrap();
        assert_ne!(first["svg"],orbited["svg"]);
        let zoomed=s.observe(Observer{distance:1.5,..o}).unwrap();
        assert_ne!(first["svg"],zoomed["svg"]);
        assert!(s.observe(Observer{distance:0.,..o}).is_err());
        assert!(s.observe(Observer{elevation_deg:91.,..o}).is_err());
        s.fallback=false;assert!(s.observe(o).is_err());
    }
    #[test]
    fn refuses_missing_spatial_asset_and_invalid_graphic() {
        assert!(Preview::prepare(&SOURCE.replace("prismatic.rdf","missing.rdf"),Path::new("/tmp")).is_err());
        assert!(strict(&SOURCE.replace("@draw architecture", "@draw missing")).is_err());
    }
}
