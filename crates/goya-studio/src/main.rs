use goya_lang::{SceneCell, Vec3};
use goya_sdk::{SceneProject, Viewport};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

mod live;

const TEMPLATE: &str = "@ontology my_app {\n    @cell root {\n        position: (0, 0, 0)\n        extent: (800, 600, 0)\n        fill: #20202a\n\n        @button hello {\n            position: (40, 40, 0)\n            extent: (160, 48, 0)\n            text: \"Hello, Goya\"\n            fill: #3267c8\n        }\n    }\n}\n";

fn usage() {
    println!(
        "goya-studio {}\n\nUsage:\n  goya-studio new <file.gscene>\n  goya-studio check <file.gscene>\n  goya-studio inspect <file.gscene>\n  goya-studio edit <file.gscene> [editor]\n  goya-studio preview <file.gscene> [--live] [scene-binary]\n  goya-studio serve <file.gscene> [port]\n",
        env!("CARGO_PKG_VERSION")
    );
}

const MAX_REQUEST_BYTES: usize = 8 * 1024;
const MAX_SCENE_BYTES: u64 = 128 * 1024;
const MAX_PREVIEW_NODES: usize = 512;
// Chrome's same-origin preview/save fetch sends about 18 headers (the usual
// client hints plus Content-Type, Origin, and If-Match). A cap of 16 rejects
// those requests before validation or the revision check.
const MAX_HEADER_LINES: usize = 32;
static SAVE_TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn read_scene_source(path: &Path) -> Result<String, String> {
    let path_metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if path_metadata.file_type().is_symlink() || !path_metadata.is_file() {
        return Err("scene path no longer refers to a regular file".into());
    }
    let file = File::open(path).map_err(|error| format!("cannot open scene: {error}"))?;
    let opened_metadata = file
        .metadata()
        .map_err(|error| format!("cannot inspect scene: {error}"))?;
    if !opened_metadata.is_file() {
        return Err("opened scene is not a regular file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if path_metadata.dev() != opened_metadata.dev()
            || path_metadata.ino() != opened_metadata.ino()
        {
            return Err("scene path changed while opening it".into());
        }
    }
    let mut bytes = Vec::with_capacity(MAX_SCENE_BYTES as usize + 1);
    file.take(MAX_SCENE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read scene: {error}"))?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err(format!(
            "scene exceeds the {} KiB preview limit",
            MAX_SCENE_BYTES / 1024
        ));
    }
    String::from_utf8(bytes).map_err(|error| format!("scene is not UTF-8: {error}"))
}

/// Stable revision tag used for optimistic saves. This is not an auth token.
fn scene_revision(source: &[u8]) -> String {
    let hash = source.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("goya-v1-{hash:016x}")
}

#[derive(Debug, PartialEq, Eq)]
enum SaveError {
    Conflict,
    Failed(String),
}

impl From<std::io::Error> for SaveError {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// Replace only the already-selected scene path. A same-directory temporary
/// file and rename keep readers from observing a partial write. The source
/// revision is checked again immediately before rename.
fn atomic_replace_scene(
    path: &Path,
    source: &[u8],
    expected_revision: &str,
) -> Result<(), SaveError> {
    if source.len() as u64 > MAX_SCENE_BYTES {
        return Err(SaveError::Failed(
            "scene source exceeds the 128 KiB limit".into(),
        ));
    }
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(SaveError::Failed(
            "save target is no longer a regular scene file".into(),
        ));
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| SaveError::Failed("save target has no file name".to_string()))?
        .to_string_lossy();

    for _ in 0..16 {
        let sequence = SAVE_TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(
            ".{file_name}.goya-{}-{sequence}.tmp",
            std::process::id()
        ));
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(SaveError::from(error)),
        };
        let result = (|| {
            file.write_all(source)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(fs::Permissions::from_mode(
                    metadata.permissions().mode() & 0o777,
                ))?;
            }
            #[cfg(not(unix))]
            file.set_permissions(metadata.permissions())?;
            file.sync_all()?;
            drop(file);
            let current = read_scene_source(path).map_err(SaveError::Failed)?;
            if scene_revision(current.as_bytes()) != expected_revision {
                return Err(SaveError::Conflict);
            }
            fs::rename(&temporary, path).map_err(SaveError::from)
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        return Ok(());
    }
    Err(SaveError::Failed(
        "could not allocate a unique temporary save file".into(),
    ))
}

#[derive(Debug, PartialEq, Eq)]
struct HttpRequest {
    method: String,
    target: String,
    host: String,
    origin: Option<String>,
    content_type: Option<String>,
    if_match: Option<String>,
    body: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
struct RequestHead {
    method: String,
    target: String,
    host: String,
    origin: Option<String>,
    content_type: Option<String>,
    if_match: Option<String>,
    content_length: usize,
}

#[derive(Debug, PartialEq, Eq)]
struct RequestError {
    status: &'static str,
    message: &'static str,
}

fn request_error(status: &'static str, message: &'static str) -> RequestError {
    RequestError { status, message }
}

fn parse_request_head(header: &[u8]) -> Result<RequestHead, RequestError> {
    if header.len() > MAX_REQUEST_BYTES {
        return Err(request_error(
            "413 Payload Too Large",
            "Request headers too large",
        ));
    }
    let header = std::str::from_utf8(header)
        .map_err(|_| request_error("400 Bad Request", "Invalid request headers"))?;
    let mut lines = header.split("\r\n");
    let mut request = lines
        .next()
        .ok_or(request_error("400 Bad Request", "Missing request line"))?
        .split_ascii_whitespace();
    let method = request
        .next()
        .ok_or(request_error("400 Bad Request", "Missing method"))?;
    let target = request
        .next()
        .ok_or(request_error("400 Bad Request", "Missing target"))?;
    let version = request
        .next()
        .ok_or(request_error("400 Bad Request", "Missing HTTP version"))?;
    if request.next().is_some() || !matches!(version, "HTTP/1.0" | "HTTP/1.1") {
        return Err(request_error("400 Bad Request", "Invalid request line"));
    }
    if lines.clone().count() > MAX_HEADER_LINES {
        return Err(request_error("400 Bad Request", "Too many headers"));
    }
    let (mut host, mut origin, mut content_type, mut if_match, mut content_length) =
        (None, None, None, None, None);
    for line in lines {
        let (name, value) = line
            .split_once(':')
            .ok_or(request_error("400 Bad Request", "Invalid header"))?;
        let value = value.trim();
        let slot = match name.to_ascii_lowercase().as_str() {
            "host" => &mut host,
            "origin" => &mut origin,
            "content-type" => &mut content_type,
            "if-match" => &mut if_match,
            "content-length" => {
                if content_length.is_some() {
                    return Err(request_error("400 Bad Request", "Duplicate Content-Length"));
                }
                let length = value
                    .parse::<usize>()
                    .map_err(|_| request_error("400 Bad Request", "Invalid Content-Length"))?;
                content_length = Some(length);
                continue;
            }
            "transfer-encoding" => {
                return Err(request_error(
                    "400 Bad Request",
                    "Transfer-Encoding is not supported",
                ))
            }
            _ => continue,
        };
        if slot.is_some() {
            return Err(request_error(
                "400 Bad Request",
                "Duplicate security header",
            ));
        }
        *slot = Some(value.to_owned());
    }
    let host = host.ok_or(request_error("400 Bad Request", "Host header is required"))?;
    let content_length = content_length.unwrap_or(0);
    if content_length > MAX_SCENE_BYTES as usize {
        return Err(request_error(
            "413 Payload Too Large",
            "Scene source exceeds the 128 KiB limit",
        ));
    }
    Ok(RequestHead {
        method: method.to_owned(),
        target: target.to_owned(),
        host,
        origin,
        content_type,
        if_match,
        content_length,
    })
}

fn parse_request(bytes: &[u8]) -> Result<HttpRequest, RequestError> {
    if bytes.len() > MAX_REQUEST_BYTES + MAX_SCENE_BYTES as usize {
        return Err(request_error("413 Payload Too Large", "Request too large"));
    }
    let end = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| {
            if bytes.len() > MAX_REQUEST_BYTES {
                request_error("413 Payload Too Large", "Request headers too large")
            } else {
                request_error("400 Bad Request", "Incomplete request headers")
            }
        })?;
    let RequestHead {
        method,
        target,
        host,
        origin,
        content_type,
        if_match,
        content_length,
    } = parse_request_head(&bytes[..end])?;
    let body = &bytes[end + 4..];
    if body.len() != content_length {
        return Err(request_error(
            "400 Bad Request",
            "Content-Length does not match request body",
        ));
    }
    Ok(HttpRequest {
        method,
        target,
        host,
        origin,
        content_type,
        if_match,
        body: body.to_vec(),
    })
}

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn render_html(project: &SceneProject) -> String {
    let viewport = project.viewport();
    let mut html = format!("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>body{{margin:0;background:#111;color:#eee;font:14px system-ui,sans-serif}}header{{padding:12px 18px}}main{{padding:18px;overflow:auto}}.stage{{position:relative;margin:auto;background:#20202a;box-shadow:0 4px 24px #0008}}.node{{position:absolute;box-sizing:border-box;overflow:hidden;white-space:pre-wrap;overflow-wrap:anywhere;padding:4px;border:1px solid #ffffff30;border-radius:3px}}.node.scrollable{{overflow:auto;overscroll-behavior:contain;touch-action:pan-y}}.button{{display:flex;align-items:center;justify-content:center;font:inherit}}.scene-input{{box-sizing:border-box;width:100%;height:100%;min-width:0;padding:0;border:0;outline:0;background:transparent;color:inherit;font:inherit}}.input-node:focus-within{{outline:2px solid #ffdc65}}</style></head><body><header>Goya Studio preview · {}</header><main><div class=\"stage\" style=\"width:{}px;height:{}px\">", escape_html(&project.scene().name), escape_html(&project.scene().name), viewport.width_points, viewport.height_points);
    let nodes = project.frame().nodes;
    let mut children: BTreeMap<Option<String>, Vec<usize>> = BTreeMap::new();
    for (index, node) in nodes.iter().enumerate() {
        children.entry(node.parent.clone()).or_default().push(index);
    }
    if let Some(roots) = children.get(&None) {
        for index in roots {
            render_preview_node(&mut html, &nodes, &children, *index, None);
        }
    }
    html.push_str("</div></main><script>const parentWindow=window.parent,nodes=[...document.querySelectorAll('[data-node-index]')];let selected=-1,drag=null;function markSelected(i){selected=i;for(const el of nodes)el.style.outline=Number(el.dataset.nodeIndex)===i?'2px solid #ffdc65':'';}function select(i){markSelected(i);parentWindow.postMessage({type:'goya-select',index:i},'*');}window.addEventListener('message',e=>{if(e.source!==parentWindow||!e.data||e.data.type!=='goya-selected'||!Number.isInteger(e.data.index))return;markSelected(e.data.index);});for(const el of nodes){const index=Number(el.dataset.nodeIndex);el.style.cursor=el.classList.contains('input-node')?'text':'grab';el.style.touchAction=el.classList.contains('scrollable')?'pan-y':'none';el.addEventListener('pointerdown',e=>{if(e.button!==0)return;if(e.target instanceof HTMLInputElement){e.stopPropagation();select(index);return;}if(el.classList.contains('scrollable')&&e.pointerType!=='mouse')return;e.preventDefault();e.stopPropagation();select(index);drag={index,x:e.clientX,y:e.clientY,el};el.setPointerCapture(e.pointerId);});el.addEventListener('pointermove',e=>{if(!drag||drag.index!==index)return;e.stopPropagation();drag.el.style.transform='translate('+(e.clientX-drag.x)+'px,'+(e.clientY-drag.y)+'px)';});el.addEventListener('pointerup',e=>{if(!drag||drag.index!==index)return;e.stopPropagation();const d={type:'goya-drag',index,dx:e.clientX-drag.x,dy:e.clientY-drag.y};drag.el.style.transform='';drag=null;if(Math.abs(d.dx)+Math.abs(d.dy)>1)parentWindow.postMessage(d,'*');});el.addEventListener('pointercancel',()=>{if(drag&&drag.index===index){drag.el.style.transform='';drag=null;}});}</script></body></html>");
    html
}

fn render_preview_node(
    html: &mut String,
    nodes: &[goya_lang::DrawNode],
    children: &BTreeMap<Option<String>, Vec<usize>>,
    index: usize,
    parent: Option<&goya_lang::DrawNode>,
) {
    let node = &nodes[index];
    let color = node
        .fill
        .map(|color| format!("#{:06x}", color & 0x00ff_ffff))
        .unwrap_or_else(|| "#353545".into());
    let label = node.text.as_deref().unwrap_or(&node.name);
    let role = if node.is_button { "button" } else { "group" };
    let left = node.rect.x - parent.map_or(0, |parent| parent.rect.x);
    let top = node.rect.y - parent.map_or(0, |parent| parent.rect.y);
    let content = if node.is_input {
        format!(
            "<input class=\"scene-input\" type=\"text\" role=\"textbox\" aria-label=\"{}\" placeholder=\"{}\" autocomplete=\"off\">",
            escape_html(label),
            escape_html(label)
        )
    } else {
        escape_html(label)
    };
    html.push_str(&format!(
        "<div class=\"node{}{}{}\" data-node-index=\"{}\" role=\"{}\" aria-label=\"{}\" style=\"left:{}px;top:{}px;width:{}px;height:{}px;background:{};{}\">{}",
        if node.is_input || node.is_button { " button" } else { "" },
        if node.scroll { " scrollable" } else { "" },
        if node.is_input { " input-node" } else { "" },
        index,
        role,
        escape_html(label),
        left as f64 / 1000.0,
        top as f64 / 1000.0,
        node.rect.width as f64 / 1000.0,
        node.rect.height as f64 / 1000.0,
        color,
        node.text_size.map(|size| format!("font-size:{}px;", size)).unwrap_or_default(),
        content
    ));
    if let Some(child_indices) = children.get(&Some(node.name.clone())) {
        for child in child_indices {
            render_preview_node(html, nodes, children, *child, Some(node));
        }
    }
    html.push_str("</div>");
}

fn render_error_html(message: &str) -> String {
    let bounded = message.chars().take(1024).collect::<String>();
    format!("<!doctype html><meta charset=\"utf-8\"><title>Scene validation failed</title><style>body{{background:#17171d;color:#eee;font:14px system-ui;padding:20px}}pre{{white-space:pre-wrap;color:#ffb8b8}}</style><h2>Scene validation failed</h2><pre>{}</pre>", escape_html(&bounded))
}

fn flatten_cells<'a>(
    cell: &'a SceneCell,
    parent: Option<usize>,
    out: &mut Vec<(&'a SceneCell, Option<usize>)>,
) {
    let index = out.len();
    out.push((cell, parent));
    for child in &cell.children {
        flatten_cells(child, Some(index), out);
    }
}

fn finite_or(value: Option<Vec3>, fallback: Vec3) -> Vec3 {
    let value = value.unwrap_or(fallback);
    Vec3 {
        x: if value.x.is_finite() { value.x } else { 0.0 },
        y: if value.y.is_finite() { value.y } else { 0.0 },
        z: if value.z.is_finite() { value.z } else { 0.0 },
    }
}

fn render_editor(project: &SceneProject, preview: &str, revision: &str) -> String {
    let source = project.source();
    let mut cells = Vec::new();
    flatten_cells(&project.scene().root, None, &mut cells);
    let frame = project.frame();
    let mut html = String::from("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Goya Studio</title><style>body{margin:0;background:#17171d;color:#eee;font:14px system-ui,sans-serif}header{padding:10px 16px;border-bottom:1px solid #444}main{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:12px;padding:12px;height:calc(100vh - 65px);height:calc(100dvh - 65px);box-sizing:border-box}section{display:flex;flex-direction:column;min-height:0}.tools{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px;padding:8px 0}textarea{flex:1;resize:none;background:#101014;color:#e8e8f0;border:1px solid #777;padding:12px;font:13px/1.5 ui-monospace,monospace}input,select{min-height:36px;background:#101014;color:#eee;border:1px solid #777;padding:5px}button{margin-top:8px;min-height:44px;padding:9px 12px;background:#3267c8;color:white;border:0;border-radius:4px;cursor:pointer}iframe{width:100%;height:100%;border:1px solid #777;background:#111}button:focus-visible,textarea:focus-visible,iframe:focus-visible,input:focus-visible,select:focus-visible{outline:3px solid #9fc2ff;outline-offset:2px}output{min-height:1.4em;padding:5px}@media(max-width:760px){main{grid-template-columns:minmax(0,1fr);grid-template-rows:minmax(18rem,1fr) minmax(18rem,1fr);height:auto;min-height:calc(100vh - 65px);min-height:calc(100dvh - 65px)}}@media(forced-colors:active){button:focus-visible,textarea:focus-visible,iframe:focus-visible,input:focus-visible,select:focus-visible{outline:3px solid Highlight;outline-offset:2px}}</style></head><body><header><strong>Goya Studio</strong> · local visual editor and preview</header><main aria-label=\"Scene editor\"><section aria-labelledby=\"source-label\"><label id=\"source-label\" for=\"source\">Scene source</label><div class=\"tools\"><label>Node<select id=\"node\">");
    html = html.replace(
        "</head>",
        &format!("<meta name=\"goya-revision\" content=\"{revision}\"></head>"),
    );
    for (index, (cell, parent_index)) in cells.iter().enumerate() {
        let draw = frame.nodes.get(index);
        let pos_default = Vec3::default();
        let extent_default = draw
            .map(|n| Vec3 {
                x: n.rect.width as f64 / 1000.0,
                y: n.rect.height as f64 / 1000.0,
                z: 0.0,
            })
            .unwrap_or_default();
        let pos_key = if cell.position_p.is_some() {
            "position_p"
        } else {
            "position"
        };
        let extent_key = if cell.extent_p.is_some() {
            "extent_p"
        } else {
            "extent"
        };
        let pos = finite_or(cell.position_p.or(cell.position), pos_default);
        let extent = finite_or(cell.extent_p.or(cell.extent), extent_default);
        let kind = match cell.kind {
            goya_lang::CellKind::Button => "button",
            goya_lang::CellKind::Input => "input",
            goya_lang::CellKind::Cell => "cell",
        };
        let parent_extent = parent_index
            .and_then(|parent| frame.nodes.get(parent))
            .map(|parent| {
                (
                    parent.rect.width as f64 / 1000.0,
                    parent.rect.height as f64 / 1000.0,
                )
            })
            .unwrap_or((
                project.viewport().width_points,
                project.viewport().height_points,
            ));
        html.push_str(&format!("<option value=\"{}\" data-name=\"{}\" data-kind=\"{}\" data-pos-key=\"{}\" data-extent-key=\"{}\" data-parent-w=\"{}\" data-parent-h=\"{}\" data-x=\"{}\" data-y=\"{}\" data-w=\"{}\" data-h=\"{}\">{}</option>", index, escape_html(&cell.name), kind, pos_key, extent_key, parent_extent.0, parent_extent.1, pos.x, pos.y, extent.x, extent.y, escape_html(&cell.name)));
    }
    html.push_str("</select></label><label>Position mode<select id=\"pos-mode\"><option value=\"position\">Points</option><option value=\"position_p\">Parent fraction</option></select></label><label>Extent mode<select id=\"extent-mode\"><option value=\"extent\">Points</option><option value=\"extent_p\">Parent fraction</option></select></label><label>X<input id=\"x\" type=\"number\" step=\"any\"></label><label>Y<input id=\"y\" type=\"number\" step=\"any\"></label><label>Width<input id=\"w\" type=\"number\" step=\"any\"></label><label>Height<input id=\"h\" type=\"number\" step=\"any\"></label></div><textarea id=\"source\" spellcheck=\"false\">");
    html.push_str(&escape_html(source));
    html.push_str("</textarea><div><button id=\"apply\" type=\"button\">Apply geometry</button> <button id=\"update\">Update preview</button> <button id=\"save\" type=\"button\">Save scene</button> <button id=\"download\" type=\"button\">Download source</button> <button id=\"undo\" type=\"button\" disabled>Undo</button> <button id=\"redo\" type=\"button\" disabled>Redo</button> <button id=\"error-line\" type=\"button\" hidden>Go to error line</button><output id=\"status\" aria-live=\"polite\"></output></div></section><section aria-labelledby=\"preview-label\"><label id=\"preview-label\">Preview</label><iframe id=\"preview\" title=\"Preview canvas; drag selected nodes to reposition\" sandbox=\"allow-scripts\"></iframe></section></main><script>const source=document.querySelector('#source'),frame=document.querySelector('#preview'),status=document.querySelector('#status'),node=document.querySelector('#node');frame.srcdoc='");
    html.push_str(&escape_js_string(preview));
    html.push_str("';const fields=['x','y','w','h'].map(id=>document.querySelector('#'+id));function loadNode(){const o=node.selectedOptions[0];document.querySelector('#pos-mode').value=o.dataset.posKey;document.querySelector('#extent-mode').value=o.dataset.extentKey;fields.forEach((f,i)=>f.value=[o.dataset.x,o.dataset.y,o.dataset.w,o.dataset.h][i]);}node.onchange=loadNode;loadNode();function blocks(text){const out=[];function closeAt(open){let d=1,q=false,esc=false,line=false;for(let i=open+1;i<text.length;i++){const c=text[i],n=text[i+1];if(line){if(c==='\\n')line=false;continue;}if(q){if(esc)esc=false;else if(c==='\\\\')esc=true;else if(c==='\\\"')q=false;continue;}if(c==='\\\"')q=true;else if(c==='/'&&n==='/'){line=true;i++;}else if(c==='{')d++;else if(c==='}'&&--d===0)return i;}return -1;}function scan(from,to){let q=false,esc=false,line=false;for(let i=from;i<to;i++){const c=text[i],n=text[i+1];if(line){if(c==='\\n')line=false;continue;}if(q){if(esc)esc=false;else if(c==='\\\\')esc=true;else if(c==='\\\"')q=false;continue;}if(c==='\\\"'){q=true;continue;}if(c==='/'&&n==='/'){line=true;i++;continue;}if(c==='@'){const m=/^@(cell|button|input)\\s+([A-Za-z_][A-Za-z0-9_-]*)\\s*\\{/.exec(text.slice(i));if(m){const open=i+m[0].lastIndexOf('{'),end=closeAt(open);if(end<0)throw Error('Unclosed scene node');out.push({open,end});scan(open+1,end);i=end;}}}}scan(0,text.length);return out;}function editBlock(text,b,pk,ek,vals){let body=text.slice(b.open+1,b.end),lines=body.split('\\n'),depth=1,pDone=false,eDone=false;function rewriteGeometry(line){let rebuilt='',i=0,q=false,esc=false,comment=false,localDepth=0;while(i<line.length){const c=line[i],n=line[i+1];if(comment){rebuilt+=c;i++;continue;}if(q){rebuilt+=c;if(esc)esc=false;else if(c==='\\\\')esc=true;else if(c==='\"')q=false;i++;continue;}if(c==='\"'){q=true;rebuilt+=c;i++;continue;}if(c==='/'&&n==='/'){comment=true;rebuilt+=c;i++;continue;}if(c==='{'){localDepth++;rebuilt+=c;i++;continue;}if(c==='}'){localDepth=Math.max(0,localDepth-1);rebuilt+=c;i++;continue;}if(localDepth===0){const m=/^(position_p|position|extent_p|extent)\\s*:\\s*\\(([^)]*)\\)/.exec(line.slice(i));if(m){const isP=m[1].startsWith('position');const parts=m[2].split(',');const z=(parts.length>2?parts[2]:'0').trim()||'0';if(isP){if(!pDone){rebuilt+=pk+': ('+vals[0]+', '+vals[1]+', '+z+')';pDone=true;i+=m[0].length;continue;}}else if(positionOnly){rebuilt+=m[0];i+=m[0].length;continue;}else if(!eDone){rebuilt+=ek+': ('+vals[2]+', '+vals[3]+', '+z+')';eDone=true;i+=m[0].length;continue;}let end=i+m[0].length;const semi=/^\\s*;/.exec(line.slice(end));if(semi)end+=semi[0].length;i=end;continue;}}rebuilt+=c;i++;}return rebuilt;}for(let i=0;i<lines.length;i++){const line=lines[i];if(depth===1)lines[i]=rewriteGeometry(line);let q=false,esc=false,comment=false;for(let j=0;j<line.length;j++){const c=line[j],n=line[j+1];if(comment)break;if(q){if(esc)esc=false;else if(c==='\\\\')esc=true;else if(c==='\"')q=false;}else if(c==='\"')q=true;else if(c==='/'&&n==='/'){comment=true;break;}else if(c==='{')depth++;else if(c==='}')depth--;}}const indent=(lines.find(l=>l.trim())||'').match(/^\\s*/)[0]+'    ';if(!pDone)lines.splice(Math.max(0,lines.length-1),0,indent+pk+': ('+vals[0]+', '+vals[1]+', 0)');if(!eDone&&!positionOnly)lines.splice(Math.max(0,lines.length-1),0,indent+ek+': ('+vals[2]+', '+vals[3]+', 0)');return text.slice(0,b.open+1)+lines.join('\\n')+text.slice(b.end);}document.querySelector('#apply').onclick=()=>{const o=node.selectedOptions[0],v=fields.map(f=>f.valueAsNumber),pm=document.querySelector('#pos-mode').value,em=document.querySelector('#extent-mode').value;if(v.some(x=>!Number.isFinite(x))){status.textContent='Enter four finite geometry values';return;}if((pm==='position_p'&&(v[0]<0||v[0]>1||v[1]<0||v[1]>1))||(em==='extent_p'&&(v[2]<0||v[2]>1||v[3]<0||v[3]>1))||v[2]<0||v[3]<0||v.some(x=>Math.abs(x)>32768)){status.textContent='Geometry is outside the supported range';return;}try{if(new TextEncoder().encode(source.value).length>131072)throw Error('Scene exceeds the 128 KiB limit');const bs=blocks(source.value),b=bs[Number(o.value)];if(!b)throw Error('Could not match selected scene node');source.value=editBlock(source.value,b,pm,em,v);status.textContent='Geometry updated in memory. Download source to keep it.';}catch(e){const reload='Scene structure changed; reload the editor before using the inspector';status.textContent=e.message==='Scene exceeds the 128 KiB limit'?e.message:(e.message===reload||e.message==='Could not match selected scene node'?reload:'Could not safely update this node');}};document.querySelector('#update').onclick=async e=>{e.preventDefault();status.textContent='Validating…';try{const r=await fetch('/preview',{method:'POST',headers:{'Content-Type':'text/plain;charset=utf-8'},body:source.value});frame.srcdoc=await r.text();status.textContent=r.ok?'Preview updated':'Validation failed';}catch(e){status.textContent='Preview request failed';}};document.querySelector('#download').onclick=()=>{const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([source.value],{type:'text/plain'}));a.download='scene.gscene';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000);};</script></body></html>");
    html = html
        .replace(
            "node.onchange=loadNode;loadNode();",
            "node.onchange=()=>{loadNode();frame.contentWindow.postMessage({type:'goya-selected',index:Number(node.value)},'*')};loadNode();frame.onload=()=>frame.contentWindow.postMessage({type:'goya-selected',index:Number(node.value)},'*');window.addEventListener('message',e=>{if(e.source!==frame.contentWindow||!e.data||!Number.isInteger(e.data.index))return;const i=e.data.index;if(e.data.type==='goya-select'){if(!node.options[i])return;node.value=String(i);loadNode();return;}if(e.data.type!=='goya-drag'||i!==Number(node.value)||source.value!==inspectorSource)return;let dx=e.data.dx,dy=e.data.dy;if(!Number.isFinite(dx)||!Number.isFinite(dy)||Math.abs(dx)>32768||Math.abs(dy)>32768)return;const o=node.selectedOptions[0],pm=document.querySelector('#pos-mode').value;if(pm==='position_p'){const pw=Number(o.dataset.parentW),ph=Number(o.dataset.parentH);if(!(pw>0&&ph>0))return;dx/=pw;dy/=ph;}fields[0].value=String(fields[0].valueAsNumber+dx);fields[1].value=String(fields[1].valueAsNumber+dy);document.querySelector('#apply').click();});",
        )
        .replace(
            "function editBlock(text,b,pk,ek,vals){",
            "let dragPositionOnly=false;function editBlock(text,b,pk,ek,vals,positionOnly=false){",
        )
        .replace("source.value=editBlock(source.value,b,pm,em,v);", "source.value=editBlock(source.value,b,pm,em,v,dragPositionOnly);")
        .replace(
            "document.querySelector('#apply').click();});",
            "dragPositionOnly=true;document.querySelector('#apply').click();dragPositionOnly=false;});",
        )
        .replace("out.push({open,end});", "out.push({open,end,name:m[2],kind:m[1]});")
        // The script regex has no `u` flag until this replacement adds one.
        // Searching for the flag makes the call a no-op, so names the scene
        // parser accepts (Unicode letters and numbers) never match a block.
        .replace(
            "/^@(cell|button|input)\\s+([A-Za-z_][A-Za-z0-9_-]*)\\s*\\{/",
            "/^@(cell|button|input)\\s+([\\p{L}_][\\p{L}\\p{N}_-]*)\\s*\\{/u",
        )
        .replace("if(!b)throw Error('Could not match selected scene node');", "if(!b||b.name!==o.dataset.name||b.kind!==o.dataset.kind)throw Error('Could not match selected scene node');")
        .replace("if(new TextEncoder().encode(source.value).length>131072)throw Error('Scene exceeds the 128 KiB limit');", "if(source.value!==inspectorSource)throw Error('Scene structure changed; reload the editor before using the inspector');if(new TextEncoder().encode(source.value).length>131072)throw Error('Scene exceeds the 128 KiB limit');")
        .replace(
            "source.value=editBlock(source.value,b,pm,em,v,dragPositionOnly);status.textContent=",
            "source.value=editBlock(source.value,b,pm,em,v,dragPositionOnly);inspectorSource=source.value;status.textContent=",
        )
        .replace("';const fields=", "';let inspectorSource=source.value;const fields=")
        .replace(
            "';let inspectorSource=source.value;const fields=",
            "';let inspectorSource=source.value;const errorLine=document.querySelector('#error-line');errorLine.onclick=()=>{const line=Number(errorLine.dataset.line);let start=0;for(let i=1;i<line;i++){const end=source.value.indexOf('\\n',start);if(end<0){start=source.value.length;break;}start=end+1;}const end=source.value.indexOf('\\n',start);source.focus();source.setSelectionRange(start,end<0?source.value.length:end);};const fields=",
        )
        .replace(
            "frame.srcdoc=await r.text();status.textContent=r.ok?'Preview updated':'Validation failed';",
            "const body=await r.text();frame.srcdoc=body;if(r.ok){status.textContent='Preview updated';errorLine.hidden=true;}else{const msg=new DOMParser().parseFromString(body,'text/html').body.textContent.trim();status.textContent='Validation failed: '+msg;const match=/line (\\d+)/i.exec(msg);errorLine.hidden=!match;if(match)errorLine.dataset.line=match[1];}",
        );
    html = html.replace(
        "</body></html>",
        r#"<script>
let revision=document.querySelector('meta[name="goya-revision"]').content;
const studioFetch=window.fetch.bind(window);window.fetch=async(input,init={})=>{if(input==='/save'){const headers=new Headers(init.headers);headers.set('If-Match',revision);const response=await studioFetch(input,{...init,headers});if(response.ok)revision=(await response.clone().text()).trim();return response;}return studioFetch(input,init);};
const undoButton=document.querySelector('#undo'),redoButton=document.querySelector('#redo'),applyButton=document.querySelector('#apply');
const historyLimit=64,history=[];let historyIndex=-1,historyTimer=0;
function editorState(){return {text:source.value,inspector:inspectorSource,fields:fields.map(f=>f.value),positionMode:document.querySelector('#pos-mode').value,extentMode:document.querySelector('#extent-mode').value,node:node.value};}
function updateHistoryButtons(){undoButton.disabled=historyIndex<=0;redoButton.disabled=historyIndex<0||historyIndex>=history.length-1;}
function commitHistory(){clearTimeout(historyTimer);historyTimer=0;const state=editorState();if(new TextEncoder().encode(state.text).length>131072){status.textContent='Undo history is limited to scenes of 128 KiB or less';return false;}if(historyIndex>=0&&JSON.stringify(history[historyIndex])===JSON.stringify(state))return true;history.splice(historyIndex+1);history.push(state);if(history.length>historyLimit)history.shift();historyIndex=history.length-1;updateHistoryButtons();return true;}
function restoreHistory(index){const state=history[index];historyIndex=index;source.value=state.text;inspectorSource=state.inspector;fields.forEach((f,i)=>f.value=state.fields[i]||'');document.querySelector('#pos-mode').value=state.positionMode;document.querySelector('#extent-mode').value=state.extentMode;node.value=state.node;updateHistoryButtons();status.textContent=index===history.length-1?'Restored latest edit':'Edit restored';}
function moveHistory(delta){const valid=commitHistory();if(!valid){if(historyIndex>=0)restoreHistory(historyIndex);return;}const next=historyIndex+delta;if(next<0||next>=history.length)return;restoreHistory(next);source.focus();}
const originalApplyGeometry=applyButton.onclick;applyButton.onclick=event=>{const before=source.value;originalApplyGeometry.call(applyButton,event);if(source.value!==before)commitHistory();};
source.addEventListener('input',()=>{clearTimeout(historyTimer);historyTimer=setTimeout(commitHistory,250);});
undoButton.addEventListener('click',()=>moveHistory(-1));redoButton.addEventListener('click',()=>moveHistory(1));
document.addEventListener('keydown',event=>{if((!event.ctrlKey&&!event.metaKey)||event.altKey||event.target!==source)return;const key=event.key.toLowerCase();if(key==='z'){event.preventDefault();moveHistory(event.shiftKey?1:-1);}else if(event.ctrlKey&&key==='y'){event.preventDefault();moveHistory(1);}});
commitHistory();
</script></body></html>"#,
    );
    html = html.replace(
        "</body></html>",
        r#"<script>
document.querySelector('#save').addEventListener('click',async event=>{event.preventDefault();const button=event.currentTarget;button.disabled=true;status.textContent='Saving…';try{const response=await fetch('/save',{method:'POST',headers:{'Content-Type':'text/plain;charset=utf-8'},body:source.value});const body=await response.text();if(response.ok){status.textContent='Scene saved to the opened file';document.querySelector('#error-line').hidden=true;}else{const message=response.headers.get('content-type')?.includes('text/html')?new DOMParser().parseFromString(body,'text/html').body.textContent.trim():body;status.textContent='Save failed: '+message;const match=/line (\d+)/i.exec(message);const errorLine=document.querySelector('#error-line');errorLine.hidden=!match;if(match)errorLine.dataset.line=match[1];}}catch(_error){status.textContent='Save request failed';}finally{button.disabled=false;}});
</script></body></html>"#,
    );
    html
}

fn escape_js_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            '<' => out.push_str("\\x3c"),
            '>' => out.push_str("\\x3e"),
            '&' => out.push_str("\\x26"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
fn route_request(
    request: &[u8],
    expected_host: &str,
    source: &str,
    initial_preview: &str,
) -> (&'static str, &'static str, String) {
    route_request_for_scene(request, expected_host, source, initial_preview, None)
}

fn route_request_for_scene(
    request: &[u8],
    expected_host: &str,
    source: &str,
    initial_preview: &str,
    save_path: Option<&Path>,
) -> (&'static str, &'static str, String) {
    let req = match parse_request(request) {
        Ok(req) => req,
        Err(error) => {
            return (
                error.status,
                "text/html; charset=utf-8",
                render_error_html(error.message),
            )
        }
    };
    if req.host != expected_host {
        return (
            "403 Forbidden",
            "text/plain; charset=utf-8",
            "Host rejected".into(),
        );
    }
    if req.method == "GET" && req.target == "/" && req.body.is_empty() {
        let current_source = match save_path {
            Some(path) => read_scene_source(path),
            None => Ok(source.to_owned()),
        };
        return match current_source.and_then(|source| {
            let revision = scene_revision(source.as_bytes());
            SceneProject::from_source(source, Viewport::default())
                .map(|project| (project, revision))
                .map_err(|error| error.to_string())
        }) {
            Ok((project, revision)) if project.frame().nodes.len() <= MAX_PREVIEW_NODES => {
                let preview = if save_path.is_some() {
                    render_html(&project)
                } else {
                    initial_preview.to_owned()
                };
                (
                    "200 OK",
                    "text/html; charset=utf-8",
                    render_editor(&project, &preview, &revision),
                )
            }
            Ok(_) => (
                "422 Unprocessable Content",
                "text/html; charset=utf-8",
                render_error_html("Scene exceeds the 512-node preview limit"),
            ),
            Err(error) => (
                "500 Internal Server Error",
                "text/html; charset=utf-8",
                render_error_html(&error),
            ),
        };
    }
    if req.method == "POST" && req.target == "/preview" {
        let expected_origin = format!("http://{expected_host}");
        if req.origin.as_deref() != Some(expected_origin.as_str()) {
            return (
                "403 Forbidden",
                "text/plain; charset=utf-8",
                "Origin rejected".into(),
            );
        }
        if req.content_type.as_deref() != Some("text/plain;charset=utf-8") {
            return (
                "415 Unsupported Media Type",
                "text/plain; charset=utf-8",
                "Use text/plain;charset=utf-8".into(),
            );
        }
        let source = match String::from_utf8(req.body) {
            Ok(source) => source,
            Err(_) => {
                return (
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    "Scene source must be UTF-8".into(),
                )
            }
        };
        return match SceneProject::from_source(source, Viewport::default()) {
            Ok(project) if project.frame().nodes.len() <= MAX_PREVIEW_NODES => {
                ("200 OK", "text/html; charset=utf-8", render_html(&project))
            }
            Ok(_) => (
                "422 Unprocessable Content",
                "text/html; charset=utf-8",
                render_error_html("Scene exceeds the 512-node preview limit"),
            ),
            Err(error) => (
                "422 Unprocessable Content",
                "text/html; charset=utf-8",
                render_error_html(&error.to_string()),
            ),
        };
    }
    if req.method == "POST" && req.target == "/save" {
        let Some(path) = save_path else {
            return (
                "404 Not Found",
                "text/plain; charset=utf-8",
                "No project file is open for saving".into(),
            );
        };
        let expected_origin = format!("http://{expected_host}");
        if req.origin.as_deref() != Some(expected_origin.as_str()) {
            return (
                "403 Forbidden",
                "text/plain; charset=utf-8",
                "Origin rejected".into(),
            );
        }
        if req.content_type.as_deref() != Some("text/plain;charset=utf-8") {
            return (
                "415 Unsupported Media Type",
                "text/plain; charset=utf-8",
                "Use text/plain;charset=utf-8".into(),
            );
        }
        let Some(expected_revision) = req.if_match.as_deref() else {
            return (
                "428 Precondition Required",
                "text/plain; charset=utf-8",
                "Reload the editor before saving this scene".into(),
            );
        };
        let source = match String::from_utf8(req.body) {
            Ok(source) => source,
            Err(_) => {
                return (
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    "Scene source must be UTF-8".into(),
                )
            }
        };
        return match SceneProject::from_source(source.clone(), Viewport::default()) {
            Ok(project) if project.frame().nodes.len() <= MAX_PREVIEW_NODES => {
                match atomic_replace_scene(path, source.as_bytes(), expected_revision) {
                    Ok(()) => (
                        "200 OK",
                        "text/plain; charset=utf-8",
                        scene_revision(source.as_bytes()),
                    ),
                    Err(SaveError::Conflict) => (
                        "409 Conflict",
                        "text/plain; charset=utf-8",
                        "Scene changed on disk since this editor loaded it. Your unsaved edits are still here; reload before saving again.".into(),
                    ),
                    Err(SaveError::Failed(error)) => (
                        "500 Internal Server Error",
                        "text/plain; charset=utf-8",
                        format!("Save failed: {error}"),
                    ),
                }
            }
            Ok(_) => (
                "422 Unprocessable Content",
                "text/html; charset=utf-8",
                render_error_html("Scene exceeds the 512-node preview limit"),
            ),
            Err(error) => (
                "422 Unprocessable Content",
                "text/html; charset=utf-8",
                render_error_html(&error.to_string()),
            ),
        };
    }
    if req.method != "GET" && req.method != "POST" {
        return (
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            "Method Not Allowed".into(),
        );
    }
    (
        "404 Not Found",
        "text/plain; charset=utf-8",
        "Not Found".into(),
    )
}

fn read_http_request(stream: &mut TcpStream) -> Result<Vec<u8>, RequestError> {
    let mut request = Vec::new();
    let mut chunk = [0u8; 1024];
    let (head_end, content_length);
    loop {
        let count = stream
            .read(&mut chunk)
            .map_err(|_| request_error("400 Bad Request", "Could not read request"))?;
        if count == 0 {
            return Err(request_error("400 Bad Request", "Incomplete request"));
        }
        request.extend_from_slice(&chunk[..count]);
        if request.len() > MAX_REQUEST_BYTES + MAX_SCENE_BYTES as usize {
            return Err(request_error("413 Payload Too Large", "Request too large"));
        }
        if let Some(end) = request.windows(4).position(|window| window == b"\r\n\r\n") {
            let length = parse_request_head(&request[..end])?.content_length;
            if length > MAX_SCENE_BYTES as usize {
                return Err(request_error(
                    "413 Payload Too Large",
                    "Scene source exceeds the 128 KiB limit",
                ));
            }
            head_end = end + 4;
            content_length = length;
            break;
        }
        if request.len() > MAX_REQUEST_BYTES {
            return Err(request_error(
                "413 Payload Too Large",
                "Request headers too large",
            ));
        }
    }
    let expected = head_end + content_length;
    while request.len() < expected {
        let count = stream
            .read(&mut chunk)
            .map_err(|_| request_error("400 Bad Request", "Could not read request body"))?;
        if count == 0 {
            return Err(request_error("400 Bad Request", "Incomplete request body"));
        }
        request.extend_from_slice(&chunk[..count]);
        if request.len() > expected {
            return Err(request_error(
                "400 Bad Request",
                "Request body exceeds Content-Length",
            ));
        }
    }
    Ok(request)
}

fn respond(
    stream: &mut TcpStream,
    request: &[u8],
    expected_host: &str,
    source: &str,
    initial_preview: &str,
    save_path: Option<&Path>,
) -> std::io::Result<()> {
    let (status, content_type, body) =
        route_request_for_scene(request, expected_host, source, initial_preview, save_path);
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-src 'self'\r\n\r\n{}", body.len(), body)
}

fn serve(path: &Path, port: u16) -> Result<(), String> {
    let save_path =
        fs::canonicalize(path).map_err(|error| format!("cannot resolve scene path: {error}"))?;
    let source = read_scene_source(&save_path)?;
    let scene = SceneProject::from_source(source.clone(), Viewport::default())
        .map_err(|error| error.to_string())?;
    if scene.frame().nodes.len() > MAX_PREVIEW_NODES {
        return Err(format!(
            "scene exceeds the {MAX_PREVIEW_NODES}-node preview limit"
        ));
    }
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("cannot bind local preview: {error}"))?;
    println!(
        "Studio preview: http://{} (Ctrl-C to stop)",
        listener.local_addr().map_err(|error| error.to_string())?
    );
    for incoming in listener.incoming() {
        let Ok(mut stream) = incoming else { continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        match read_http_request(&mut stream) {
            Ok(request) => {
                let _ = respond(
                    &mut stream,
                    &request,
                    &listener.local_addr().unwrap().to_string(),
                    &source,
                    &render_html(&scene),
                    Some(&save_path),
                );
            }
            Err(error) => {
                let body = render_error_html(error.message);
                let _ = write!(stream, "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", error.status, body.len(), body);
            }
        }
    }
    Ok(())
}

fn project(path: &Path) -> Result<SceneProject, String> {
    SceneProject::from_path(path, Viewport::default()).map_err(|error| error.to_string())
}

fn node_kind_label(node: &goya_lang::DrawNode) -> &'static str {
    if node.is_input {
        "input"
    } else if node.is_button {
        "button"
    } else {
        "cell"
    }
}

fn check_summary(project: &SceneProject) -> String {
    let frame = project.frame();
    let input_count = frame.nodes.iter().filter(|node| node.is_input).count();
    format!(
        "valid: ontology={} scene_nodes={} inputs={} ir_nodes={} viewport={}x{}pt",
        project.scene().name,
        frame.nodes.len(),
        input_count,
        project.module().nodes.len(),
        project.viewport().width_points,
        project.viewport().height_points
    )
}

fn check(path: &Path) -> Result<(), String> {
    let project = project(path)?;
    println!("{}", check_summary(&project));
    Ok(())
}

fn inspect(path: &Path) -> Result<(), String> {
    let project = project(path)?;
    println!("Scene: {}", project.scene().name);
    let frame = project.frame();
    for node in &frame.nodes {
        println!(
            "{} {} x={} y={} w={} h={} text={:?}{}",
            node_kind_label(node),
            node.name,
            node.rect.x,
            node.rect.y,
            node.rect.width,
            node.rect.height,
            node.text,
            // Optional wave-3 `wrap:` property (lives on the scene cell,
            // not DrawNode); absent = no wrap.
            match project
                .scene()
                .find_node(&node.name)
                .and_then(|cell| cell.wrap)
            {
                Some(columns) => format!(" wrap={columns}"),
                None => String::new(),
            }
        );
    }
    Ok(())
}

fn edit(path: &Path, editor: Option<&str>) -> Result<(), String> {
    if !path.exists() {
        std::fs::write(path, TEMPLATE).map_err(|error| format!("cannot create scene: {error}"))?;
    }
    let editor = editor
        .map(str::to_owned)
        .or_else(|| std::env::var("VISUAL").ok())
        .or_else(|| std::env::var("EDITOR").ok())
        .ok_or_else(|| "set VISUAL/EDITOR or pass the editor executable".to_string())?;
    let status = Command::new(&editor)
        .arg(path)
        .status()
        .map_err(|error| format!("cannot launch editor '{editor}': {error}"))?;
    if !status.success() {
        return Err(format!("editor exited with {status}"));
    }
    check(path)
}

fn preview(path: &Path, live: bool, scene_binary: Option<&str>) -> Result<(), String> {
    // Validate before preview launch so malformed edits never replace the
    // user's last known-good running scene.
    check(path)?;
    if live && scene_binary.is_none() {
        return self::live::serve(path, 8766);
    }
    if live {
        let binary = scene_binary.unwrap_or("goya-scene");
        let status = Command::new(binary)
            .arg("--file")
            .arg(path)
            .arg("--live")
            .status()
            .map_err(|error| format!("cannot launch scene preview '{binary}': {error}"))?;
        if !status.success() {
            return Err(format!("scene preview exited with {status}"));
        }
    } else {
        inspect(path)?;
    }
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(command) = args.first().map(String::as_str) else {
        usage();
        return Ok(());
    };
    match command {
        "--help" | "-h" | "help" => usage(),
        "new" => {
            let path = args.get(1).ok_or_else(|| "new needs a path".to_string())?;
            let path = PathBuf::from(path);
            if path.exists() {
                return Err(format!("refusing to overwrite {}", path.display()));
            }
            std::fs::write(&path, TEMPLATE).map_err(|error| error.to_string())?;
            check(&path)?;
            println!("created {}", path.display());
        }
        "check" => {
            let path = args
                .get(1)
                .ok_or_else(|| "check needs a path".to_string())?;
            check(Path::new(path))?;
        }
        "admit" => {
            let path = args.get(1).ok_or("admit needs a path")?;
            let source = read_scene_source(Path::new(path))?;
            println!("{}", live::admission(&source)?);
        }
        "inspect" => {
            let path = args
                .get(1)
                .ok_or_else(|| "inspect needs a path".to_string())?;
            inspect(Path::new(path))?;
        }
        "edit" => {
            let path = args.get(1).ok_or_else(|| "edit needs a path".to_string())?;
            edit(Path::new(path), args.get(2).map(String::as_str))?;
        }
        "preview" => {
            let path = args
                .get(1)
                .ok_or_else(|| "preview needs a path".to_string())?;
            let live = args.iter().any(|arg| arg == "--live");
            let binary = args
                .iter()
                .skip(2)
                .find(|arg| arg.as_str() != "--live")
                .map(String::as_str);
            preview(Path::new(path), live, binary)?;
        }
        "serve" => {
            let path = args
                .get(1)
                .ok_or_else(|| "serve needs a path".to_string())?;
            let port = args
                .get(2)
                .map(|value| {
                    value
                        .parse::<u16>()
                        .map_err(|_| "port must be an integer from 0 to 65535".to_string())
                })
                .transpose()?
                .unwrap_or(8765);
            serve(Path::new(path), port)?;
        }
        other => return Err(format!("unknown command: {other}")),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("goya-studio: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "127.0.0.1:8765";
    const SCENE: &str =
        "@ontology demo { @button ok { position: (0, 0, 0) extent: (80, 40, 0) text: \"hello\" } }";

    fn get(path: &str) -> Vec<u8> {
        format!("GET {path} HTTP/1.1\r\nHost: {HOST}\r\n\r\n").into_bytes()
    }

    fn post(path: &str, body: &str) -> Vec<u8> {
        post_with_revision(path, body, &scene_revision(SCENE.as_bytes()))
    }

    fn post_with_revision(path: &str, body: &str, revision: &str) -> Vec<u8> {
        format!("POST {path} HTTP/1.1\r\nHost: {HOST}\r\nOrigin: http://{HOST}\r\nContent-Type: text/plain;charset=utf-8\r\nIf-Match: {revision}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
    }

    /// Header block measured from a Chrome same-origin `fetch` POST that sets
    /// `Content-Type` and `If-Match`, which is what Save scene sends.
    fn browser_post(path: &str, body: &str, revision: &str) -> Vec<u8> {
        let headers = [
            format!("Host: {HOST}"),
            "Connection: keep-alive".to_string(),
            format!("Content-Length: {}", body.len()),
            "Cache-Control: max-age=0".to_string(),
            "sec-ch-ua-platform: \"Linux\"".to_string(),
            "User-Agent: Mozilla/5.0".to_string(),
            "sec-ch-ua: \"Chromium\";v=\"130\", \"Not?A_Brand\";v=\"99\"".to_string(),
            "Content-Type: text/plain;charset=utf-8".to_string(),
            format!("If-Match: {revision}"),
            "sec-ch-ua-mobile: ?0".to_string(),
            "Accept: */*".to_string(),
            format!("Origin: http://{HOST}"),
            "Sec-Fetch-Site: same-origin".to_string(),
            "Sec-Fetch-Mode: cors".to_string(),
            "Sec-Fetch-Dest: empty".to_string(),
            format!("Referer: http://{HOST}/"),
            "Accept-Encoding: gzip, deflate, br, zstd".to_string(),
            "Accept-Language: en-US,en;q=0.9".to_string(),
        ];
        assert_eq!(headers.len(), 18);
        format!(
            "POST {path} HTTP/1.1\r\n{}\r\n\r\n{body}",
            headers.join("\r\n")
        )
        .into_bytes()
    }

    #[test]
    fn check_summary_counts_input_nodes() {
        let scene = "@ontology demo { @cell root { position: (0, 0, 0) extent: (800, 600, 0) @button ok { position: (0, 0, 0) extent: (80, 40, 0) text: \"hello\" } @input name { position: (0, 100, 0) extent: (200, 40, 0) text: \"Your name\" } } }";
        let project = SceneProject::from_source(scene, Viewport::default()).unwrap();
        let summary = check_summary(&project);
        assert!(summary.contains("inputs=1"));
        assert!(summary.contains("scene_nodes=3"));
    }

    #[test]
    fn editor_and_preview_surface_input_nodes() {
        let scene = "@ontology demo { @cell root { position: (0, 0, 0) extent: (800, 600, 0) @button ok { position: (0, 0, 0) extent: (80, 40, 0) text: \"hello\" } @input name { position_p: (0.1, 0.2, 0) extent_p: (0.5, 0.1, 0) text: \"Your name\" } } }";
        let project = SceneProject::from_source(scene, Viewport::default()).unwrap();

        // Preview canvas renders the placeholder and marks it as a textbox.
        let preview = render_html(&project);
        assert!(preview.contains("Your name"));
        assert!(preview.contains("role=\"textbox\""));
        assert!(preview.contains("<input class=\"scene-input\" type=\"text\""));
        assert!(preview.contains("placeholder=\"Your name\" autocomplete=\"off\">"));
        assert!(preview.contains(
            "if(e.target instanceof HTMLInputElement){e.stopPropagation();select(index);return;}"
        ));
        assert!(preview.contains("parentWindow.postMessage(d,'*')"));

        // Inspector select includes the input node as its own kind, and the
        // safe-matching block scanner accepts @input blocks.
        let editor = render_editor(&project, &preview, "goya-v1-test");
        assert!(editor.contains("data-kind=\"input\""));
        assert!(editor.contains("data-name=\"name\""));
        assert!(editor.contains("data-pos-key=\"position_p\""));
        assert!(editor.contains("data-extent-key=\"extent_p\""));
        assert!(editor.contains("@(cell|button|input)"));

        // Draw order: the input node appears after the button in the preview.
        let inputs = project.input_nodes();
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].name, "name");
        assert_eq!(inputs[0].placeholder.as_deref(), Some("Your name"));
    }

    #[test]
    fn preview_nests_overflowing_children_inside_scroll_viewports() {
        let source = "@ontology demo { @cell root { extent: (800, 600, 0) @cell viewport { position: (20, 30, 0) extent: (200, 100, 0) scroll: true @cell content { position: (0, 180, 0) extent: (100, 40, 0) text: \"below viewport\" } } } }";
        let project = SceneProject::from_source(source, Viewport::default()).unwrap();
        let nodes = &project.frame().nodes;
        assert_eq!(nodes[2].parent.as_deref(), Some("viewport"));
        assert_eq!(nodes[2].rect.y, nodes[1].rect.y + 180_000);
        let preview = render_html(&project);
        let viewport_start = preview.find("data-node-index=\"1\"").unwrap();
        let content_start = preview.find("data-node-index=\"2\"").unwrap();
        let parent_close = preview[viewport_start..].find("</div>").unwrap() + viewport_start;
        assert!(
            content_start < parent_close,
            "overflowing content must be a DOM child"
        );
        assert!(preview.contains("class=\"node scrollable\""));
        assert!(preview.contains("overflow:auto;overscroll-behavior:contain"));
    }

    #[test]
    fn no_args_prints_usage_without_error() {
        assert!(run(&[]).is_ok());
    }

    #[test]
    fn invalid_command_is_rejected() {
        assert!(run(&["publish".into()]).is_err());
    }

    #[test]
    fn request_parser_enforces_declared_and_bounded_bodies() {
        let parsed = parse_request(&get("/")).unwrap();
        assert_eq!(
            parsed,
            HttpRequest {
                method: "GET".into(),
                target: "/".into(),
                host: HOST.into(),
                origin: None,
                content_type: None,
                if_match: None,
                body: Vec::new()
            }
        );
        assert_eq!(
            parse_request(&post("/preview", "short")).unwrap().body,
            b"short"
        );
        assert!(
            parse_request(&post("/preview", "short")[..post("/preview", "short").len() - 1])
                .is_err()
        );
        let huge_head = format!(
            "POST /preview HTTP/1.1\r\nHost: {HOST}\r\nContent-Length: {}\r\n\r\n",
            MAX_SCENE_BYTES + 1
        );
        assert_eq!(
            parse_request(huge_head.as_bytes()).unwrap_err().status,
            "413 Payload Too Large"
        );
        assert_eq!(
            parse_request(&vec![b'x'; MAX_REQUEST_BYTES + 1])
                .unwrap_err()
                .status,
            "413 Payload Too Large"
        );
        let browser_preview = browser_post("/preview", SCENE, &scene_revision(SCENE.as_bytes()));
        let parsed = parse_request(&browser_preview).unwrap();
        assert_eq!(
            parsed.if_match.as_deref(),
            Some(scene_revision(SCENE.as_bytes()).as_str())
        );
        assert_eq!(
            route_request(&browser_preview, HOST, SCENE, "preview").0,
            "200 OK"
        );
        let mut too_many = format!("POST /preview HTTP/1.1\r\nHost: {HOST}\r\n");
        for index in 0..MAX_HEADER_LINES {
            too_many.push_str(&format!("X-Extra-{index}: 1\r\n"));
        }
        too_many.push_str("\r\n");
        assert_eq!(
            parse_request(too_many.as_bytes()).unwrap_err().message,
            "Too many headers"
        );
    }

    #[test]
    fn geometry_inspector_lists_unicode_names_the_parser_accepts() {
        let source = "@ontology demo { @button café { position: (1, 2, 0) extent: (10, 20, 0) } @button 确定 { position: (3, 4, 0) extent: (30, 40, 0) } }";
        let project = SceneProject::from_source(source, Viewport::default())
            .expect("scene parser accepts Unicode letters in node names");
        let html = render_editor(&project, "<p>preview</p>", "goya-v1-test");
        assert!(html.contains("data-name=\"café\""));
        assert!(html.contains("data-name=\"确定\""));
        assert!(html.contains("data-kind=\"button\""));
        assert!(html.contains("/^@(cell|button|input)\\s+([\\p{L}_][\\p{L}\\p{N}_-]*)\\s*\\{/u"));
    }

    #[test]
    fn preview_routes_and_escapes_scene_content() {
        let project = SceneProject::from_source("@ontology demo { @button ok { position: (0, 0, 0) extent: (80, 40, 0) text: \"<script>\" } }", Viewport::default()).unwrap();
        let html = render_html(&project);
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("<script>")); // fixed canvas interaction code
        assert!(!html.contains("<script>alert(1)</script>"));
        let initial = route_request(&get("/"), HOST, SCENE, &html);
        assert_eq!(initial.0, "200 OK");
        assert!(initial.2.contains("Scene source"));
        assert!(initial.2.contains("textarea"));
        assert!(initial.2.contains("Apply geometry"));
        assert!(initial.2.contains("Parent fraction"));
        assert!(initial.2.contains("data-node-index=\"0\""));
        assert!(initial.2.contains("data-kind=\"button\""));
        assert!(initial
            .2
            .contains("Scene structure changed; reload the editor"));
        assert!(initial.2.contains("data-name=\"ok\""));
        assert!(initial
            .2
            .contains("/^@(cell|button|input)\\s+([\\p{L}_][\\p{L}\\p{N}_-]*)\\s*\\{/u"));
        assert!(!initial.2.contains("[A-Za-z_][A-Za-z0-9_-]*"));
        assert!(initial
            .2
            .contains("b.name!==o.dataset.name||b.kind!==o.dataset.kind"));
        assert!(initial.2.contains("sandbox=\"allow-scripts\""));
        assert!(initial.2.contains("e.source!==frame.contentWindow"));
        assert!(initial.2.contains("dragPositionOnly=true"));
        assert!(initial.2.contains("else if(positionOnly){rebuilt+=m[0];"));
        assert!(
            initial.2.contains(
                "source.value=editBlock(source.value,b,pm,em,v,dragPositionOnly);inspectorSource=source.value;"
            ),
            "a geometry edit must refresh the inspector baseline so another edit or drag can apply"
        );
        assert!(initial.2.contains(
            "e.message===reload||e.message==='Could not match selected scene node'?reload"
        ));
        let preview = route_request(&post("/preview", SCENE), HOST, SCENE, &html);
        assert!(preview.2.contains("pointerup"));
        assert!(preview.2.contains("goya-drag"));
        assert!(initial.2.contains("Update preview"));
        assert!(initial.2.contains("id=\"error-line\""));
        assert!(initial.2.contains("Go to error line"));
        assert!(initial.2.contains("errorLine.hidden=!match"));
        assert!(initial.2.contains("source.setSelectionRange(start"));
        assert!(initial.2.contains("id=\"undo\""));
        assert!(initial.2.contains("id=\"redo\""));
        assert!(initial.2.contains("id=\"save\""));
        assert!(initial.2.contains("fetch('/save'"));
        assert!(initial.2.contains("headers.set('If-Match',revision)"));
        assert!(initial.2.contains("historyLimit=64"));
        assert!(initial.2.contains("source.addEventListener('input'"));
        assert!(initial.2.contains("event.shiftKey?1:-1"));
        assert!(initial.2.contains("event.ctrlKey&&key==='y'"));
        assert!(initial
            .2
            .contains("Undo history is limited to scenes of 128 KiB or less"));
        assert_eq!(
            route_request(&get("/other"), HOST, SCENE, &html).0,
            "404 Not Found"
        );
        assert_eq!(
            route_request(&post("/preview", SCENE), HOST, SCENE, &html).0,
            "200 OK"
        );
        let invalid = route_request(
            &post("/preview", "<script>alert(1)</script>"),
            HOST,
            SCENE,
            &html,
        );
        assert_eq!(invalid.0, "422 Unprocessable Content");
        assert!(invalid.2.contains("Scene validation failed"));
        assert!(invalid.2.contains("parse error at line"));
        assert!(!invalid.2.contains("<script>"));
        let mut foreign = post("/preview", SCENE);
        let foreign_text = String::from_utf8(foreign.clone()).unwrap().replace(
            "Origin: http://127.0.0.1:8765",
            "Origin: http://attacker.invalid",
        );
        foreign = foreign_text.into_bytes();
        assert_eq!(
            route_request(&foreign, HOST, SCENE, &html).0,
            "403 Forbidden"
        );
        let wrong_type = String::from_utf8(post("/preview", SCENE))
            .unwrap()
            .replace("text/plain;charset=utf-8", "application/json");
        assert_eq!(
            route_request(wrong_type.as_bytes(), HOST, SCENE, &html).0,
            "415 Unsupported Media Type"
        );
        assert_eq!(
            route_request(&post("/preview", SCENE), "localhost:8765", SCENE, &html).0,
            "403 Forbidden"
        );
        assert_eq!(
            route_request(&post("/", SCENE), HOST, SCENE, &html).0,
            "404 Not Found"
        );
        assert_eq!(
            route_request(&post("/save", SCENE), HOST, SCENE, &html).0,
            "404 Not Found"
        );
        assert_eq!(
            route_request(b"broken", HOST, SCENE, &html).0,
            "400 Bad Request"
        );
    }

    #[test]
    fn save_rejects_external_edits_and_preserves_the_browser_draft() {
        let directory = std::env::temp_dir().join(format!(
            "goya-studio-save-conflict-{}-{}",
            std::process::id(),
            SAVE_TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let opened_path = directory.join("scene.gscene");
        fs::write(&opened_path, SCENE).unwrap();
        let canonical_path = fs::canonicalize(&opened_path).unwrap();
        let preview = render_html(&SceneProject::from_source(SCENE, Viewport::default()).unwrap());
        let initial_revision = scene_revision(SCENE.as_bytes());
        let initial =
            route_request_for_scene(&get("/"), HOST, SCENE, &preview, Some(&canonical_path));
        assert_eq!(initial.0, "200 OK");
        assert!(initial.2.contains(&format!(
            "name=\"goya-revision\" content=\"{initial_revision}\""
        )));

        let external = SCENE.replace("hello", "external edit");
        fs::write(&canonical_path, &external).unwrap();
        let browser_draft = SCENE.replace("hello", "my unsaved edit");
        let stale_save = route_request_for_scene(
            &post_with_revision("/save", &browser_draft, &initial_revision),
            HOST,
            SCENE,
            &preview,
            Some(&canonical_path),
        );
        assert_eq!(stale_save.0, "409 Conflict");
        assert!(stale_save.2.contains("Your unsaved edits are still here"));
        assert_eq!(fs::read_to_string(&canonical_path).unwrap(), external);

        let refreshed_revision = scene_revision(external.as_bytes());
        let refreshed_page =
            route_request_for_scene(&get("/"), HOST, SCENE, &preview, Some(&canonical_path));
        assert!(refreshed_page.2.contains(&format!(
            "name=\"goya-revision\" content=\"{refreshed_revision}\""
        )));
        let saved = route_request_for_scene(
            &post_with_revision("/save", &browser_draft, &refreshed_revision),
            HOST,
            SCENE,
            &preview,
            Some(&canonical_path),
        );
        assert_eq!(saved.0, "200 OK");
        assert_eq!(saved.2, scene_revision(browser_draft.as_bytes()));
        assert_eq!(fs::read_to_string(&canonical_path).unwrap(), browser_draft);
        fs::remove_file(&canonical_path).unwrap();
        fs::remove_dir(&directory).unwrap();
    }

    #[test]
    fn save_route_validates_and_atomically_updates_only_the_open_scene() {
        let directory = std::env::temp_dir().join(format!(
            "goya-studio-save-{}-{}",
            std::process::id(),
            SAVE_TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let opened_path = directory.join("scene.gscene");
        fs::write(&opened_path, SCENE).unwrap();
        let canonical_path = fs::canonicalize(&opened_path).unwrap();
        let preview = render_html(&SceneProject::from_source(SCENE, Viewport::default()).unwrap());
        let edited = SCENE.replace("hello", "saved source");

        let saved = route_request_for_scene(
            &post("/save", &edited),
            HOST,
            SCENE,
            &preview,
            Some(&canonical_path),
        );
        assert_eq!(saved.0, "200 OK");
        assert_eq!(fs::read_to_string(&canonical_path).unwrap(), edited);

        let reloaded =
            route_request_for_scene(&get("/"), HOST, SCENE, &preview, Some(&canonical_path));
        assert_eq!(reloaded.0, "200 OK");
        assert!(reloaded.2.contains("saved source"));

        let invalid = route_request_for_scene(
            &post("/save", "@ontology broken {"),
            HOST,
            SCENE,
            &preview,
            Some(&canonical_path),
        );
        assert_eq!(invalid.0, "422 Unprocessable Content");
        assert_eq!(fs::read_to_string(&canonical_path).unwrap(), edited);

        let foreign = String::from_utf8(post("/save", SCENE)).unwrap().replace(
            "Origin: http://127.0.0.1:8765",
            "Origin: http://attacker.invalid",
        );
        assert_eq!(
            route_request_for_scene(
                foreign.as_bytes(),
                HOST,
                SCENE,
                &preview,
                Some(&canonical_path),
            )
            .0,
            "403 Forbidden"
        );

        let missing_revision = String::from_utf8(post("/save", SCENE)).unwrap().replace(
            &format!("If-Match: {}\r\n", scene_revision(SCENE.as_bytes())),
            "",
        );
        assert_eq!(
            route_request_for_scene(
                missing_revision.as_bytes(),
                HOST,
                SCENE,
                &preview,
                Some(&canonical_path),
            )
            .0,
            "428 Precondition Required"
        );
        assert_eq!(fs::read_to_string(&canonical_path).unwrap(), edited);

        #[cfg(unix)]
        {
            let outside_path = directory.join("outside.gscene");
            fs::write(&outside_path, SCENE.replace("hello", "outside secret")).unwrap();
            fs::remove_file(&canonical_path).unwrap();
            std::os::unix::fs::symlink(&outside_path, &canonical_path).unwrap();
            let symlink_reload =
                route_request_for_scene(&get("/"), HOST, SCENE, &preview, Some(&canonical_path));
            assert_eq!(symlink_reload.0, "500 Internal Server Error");
            assert!(!symlink_reload.2.contains("outside secret"));
            let symlink_target = route_request_for_scene(
                &post("/save", &edited),
                HOST,
                SCENE,
                &preview,
                Some(&canonical_path),
            );
            assert_eq!(symlink_target.0, "500 Internal Server Error");
            assert_eq!(
                fs::read_to_string(&outside_path).unwrap(),
                SCENE.replace("hello", "outside secret")
            );
            fs::remove_file(&canonical_path).unwrap();
            fs::remove_file(outside_path).unwrap();
        }
        #[cfg(not(unix))]
        fs::remove_file(&canonical_path).unwrap();

        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
        fs::remove_dir(&directory).unwrap();
    }

    /// `editBlock` must change only the selected node's position and extent.
    /// One-line scene nodes keep sibling properties on that same line.
    #[test]
    fn geometry_edit_updates_only_geometry_properties() {
        let source = "@ontology demo { @button ok { text: \"keep position: (9, 9, 9)\"; fill: #112233; position: (1, 2, 8); extent: (4, 5, 7) } }";
        let project = SceneProject::from_source(source, Viewport::default()).unwrap();
        let html = render_editor(&project, "<p></p>", "rev");
        let start = html.find("function blocks(text)").expect("block scanner");
        let end = start
            + html[start..]
                .find("document.querySelector('#apply').onclick")
                .expect("apply handler");
        let directory = std::env::temp_dir().join(format!(
            "goya-studio-geometry-{}-{}",
            std::process::id(),
            SAVE_TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("fns.js"), &html[start..end]).unwrap();
        fs::write(
            directory.join("run.js"),
            r#"
const fs = require('fs');
eval(fs.readFileSync(process.argv[2], 'utf8'));
const source = process.argv[3];
const blocksFound = blocks(source);
if (blocksFound.length !== 1 || blocksFound[0].name !== 'ok' || blocksFound[0].kind !== 'button') {
  throw new Error('expected the button block, got ' + JSON.stringify(blocksFound));
}
const applied = editBlock(source, blocksFound[0], 'position', 'extent', [10, 20, 30, 40], false);
const dragged = editBlock(source, blocksFound[0], 'position', 'extent', [10, 20, 30, 40], true);
const multiline = '@ontology demo { @button ok {\n    position: (1, 2, 0)\n    position: (8, 8, 0)\n    extent: (4, 5, 0)\n    text: "hi"\n} }';
const multiBlocks = blocks(multiline);
const multi = editBlock(multiline, multiBlocks[0], 'position', 'extent', [11, 12, 13, 14], false);
const leading = '@ontology demo { @button ok { position: (1, 2, 8); extent: (4, 5, 7); text: "hi"; fill: #112233 } }';
const leadBlocks = blocks(leading);
const lead = editBlock(leading, leadBlocks[0], 'position', 'extent', [10, 20, 30, 40], false);
const leadDrag = editBlock(leading, leadBlocks[0], 'position', 'extent', [10, 20, 30, 40], true);
process.stdout.write([applied, dragged, multi, lead, leadDrag].join('\n---GOYA-EDIT---\n'));
"#,
        )
        .unwrap();
        let host = ["node", "bun"].into_iter().find(|name| {
            std::process::Command::new(name)
                .arg("--version")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        });
        let output = std::process::Command::new(host.unwrap_or("node"))
            .arg(directory.join("run.js"))
            .arg(directory.join("fns.js"))
            .arg(source)
            .output()
            .expect("node or bun runs the served geometry editor");
        assert!(
            output.status.success(),
            "geometry script failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report = String::from_utf8(output.stdout).unwrap();
        let mut parts = report.split("\n---GOYA-EDIT---\n");
        let applied = parts.next().unwrap();
        let dragged = parts.next().unwrap();
        let multi = parts.next().unwrap();
        let lead = parts.next().unwrap();
        let lead_drag = parts.next().unwrap();
        assert!(
            applied.contains("text: \"keep position: (9, 9, 9)\""),
            "apply rewrote a non-geometry property: {applied}"
        );
        assert!(
            applied.contains("fill: #112233"),
            "apply removed fill: {applied}"
        );
        assert_geometry(
            applied,
            "keep position: (9, 9, 9)",
            (10.0, 20.0, 8.0),
            (30.0, 40.0, 7.0),
        );
        assert!(
            dragged.contains("text: \"keep position: (9, 9, 9)\""),
            "drag rewrote a non-geometry property: {dragged}"
        );
        assert!(
            dragged.contains("fill: #112233"),
            "drag removed fill: {dragged}"
        );
        assert_geometry(
            dragged,
            "keep position: (9, 9, 9)",
            (10.0, 20.0, 8.0),
            (4.0, 5.0, 7.0),
        );
        assert!(
            multi.contains("text: \"hi\""),
            "multiline edit removed text: {multi}"
        );
        assert_eq!(
            multi.matches("position:").count(),
            1,
            "duplicate position kept: {multi}"
        );
        assert_geometry(multi, "hi", (11.0, 12.0, 0.0), (13.0, 14.0, 0.0));
        assert!(
            lead.contains("text: \"hi\"") && lead.contains("fill: #112233"),
            "leading geometry line lost sibling properties: {lead}"
        );
        assert_geometry(lead, "hi", (10.0, 20.0, 8.0), (30.0, 40.0, 7.0));
        assert!(
            lead_drag.contains("text: \"hi\"") && lead_drag.contains("fill: #112233"),
            "drag of a leading geometry line lost sibling properties: {lead_drag}"
        );
        assert_geometry(lead_drag, "hi", (10.0, 20.0, 8.0), (4.0, 5.0, 7.0));
        fs::remove_dir_all(&directory).unwrap();
    }

    fn assert_geometry(
        source: &str,
        text: &str,
        position: (f64, f64, f64),
        extent: (f64, f64, f64),
    ) {
        let project = SceneProject::from_source(source, Viewport::default())
            .unwrap_or_else(|error| panic!("edited scene no longer parses ({error}): {source}"));
        let cell = &project.scene().root;
        let found_position = cell.position.expect("position");
        let found_extent = cell.extent.expect("extent");
        assert_eq!(
            (found_position.x, found_position.y, found_position.z),
            position,
            "{source}"
        );
        assert_eq!(
            (found_extent.x, found_extent.y, found_extent.z),
            extent,
            "{source}"
        );
        assert_eq!(cell.text.as_deref(), Some(text), "{source}");
    }
}
