//! `@apps`: opening other applications on the TV. Contract
//! `arachnid.apps/0.0.1`.
//!
//! A scene names the applications it may open:
//!
//! ```text
//! @apps tv { id: "apps.tv"; app browser: "com.webos.app.browser"; }
//! ```
//!
//! and opens one with a D2 `network` request `tv launch browser`, whose
//! text result says what happened. Arachnid checks every request at
//! compile time (`GY-AR-652`), so the generated runtime can only launch an
//! application the scene declared. The scene contains no platform code.
//!
//! **Lowering.** The runtime calls the Luna service
//! `luna://com.webos.applicationManager/launch` with `{"id": APP_ID}`
//! through the page's `PalmServiceBridge`. Luna is webOS's system message
//! bus, so a launch is outbound I/O from the app's point of view, which is
//! why it is a `network` effect rather than a new effect kind (the
//! determinism contract is unchanged).
//!
//! **Not yet observed on a device.** Whether a third-party app may call
//! this method on the owner's TV is checked by `examples/luna_probe.rs`
//! (docs/arachnid/launcher.md §4). Without a bridge, or when the TV
//! refuses, the request returns a sentence saying so; it never throws.

use crate::appinfo::json_string;
use crate::diagnostics::{Code, Diagnostic};
use goya_lang::{EffectValueType, InteractionClass, InteractionType, ParsedScene};

pub const CONTRACT: &str = "arachnid.apps/0.0.1";
pub const SERVICE: &str = "luna://com.webos.applicationManager/launch";
pub const FILE: &str = "apps.js";
/// The runtime uses only ES5 and `Promise`; Chromium 53 (webOS 4.x) has both.
pub const MIN_CHROMIUM: u16 = 53;

/// An application id LG accepts: lowercase letters, digits, `.` and `-`.
fn app_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-' || b == b'_'
        })
}

/// Check the scene's `@apps` declarations and every request addressed to them.
pub fn check(parsed: &ParsedScene) -> Vec<Diagnostic> {
    let decls = &parsed.declarations.apps;
    let mut out = Vec::new();
    let refuse = |m: String| Diagnostic::new(Code::LaunchContract, m);
    if decls.len() > 1 {
        out.push(refuse(
            "only one @apps per scene is lowered to webOS".into(),
        ));
    }
    for d in decls {
        if parsed.declarations.links.iter().any(|l| l.name == d.name) {
            out.push(
                refuse(format!("@apps {} has the same name as a @link", d.name)).at(Some(d.range)),
            );
        }
        for (name, id) in &d.apps {
            if !app_id_ok(id) {
                out.push(
                    refuse(format!(
                        "app {name} in @apps {} has id {id:?}, which is not a webOS application id",
                        d.name
                    ))
                    .at(Some(d.range)),
                );
            }
        }
    }
    for d in decls.iter().filter(|d| d.television) {
        let mut roles = vec![
            ("guide_status".to_string(), InteractionType::Text),
            ("input_status".to_string(), InteractionType::Text),
            ("preview_status".to_string(), InteractionType::Text),
            ("page".to_string(), InteractionType::Int),
            ("channel_count".to_string(), InteractionType::Int),
            ("input_count".to_string(), InteractionType::Int),
            ("big".to_string(), InteractionType::Bool),
            ("big_bar".to_string(), InteractionType::Bool),
            ("big_channel".to_string(), InteractionType::Text),
            ("big_now".to_string(), InteractionType::Text),
            ("big_next".to_string(), InteractionType::Text),
        ];
        for slot in 1..=4 {
            for name in ["channel", "now", "next", "input_label"] {
                roles.push((format!("{name}_{slot}"), InteractionType::Text));
            }
            for name in ["available", "connected"] {
                roles.push((format!("{name}_{slot}"), InteractionType::Bool));
            }
        }
        if d.region.is_some() {
            roles.push(("region_label".to_string(), InteractionType::Text));
        }
        if let Some(endpoint) = &d.control_endpoint {
            roles.push(("control_status".to_string(), InteractionType::Text));
            let declaration = goya_caprichios::webos_service_caprichio::Declaration {
                client_id: parsed.scene.name.clone(),
                endpoint: endpoint.clone(),
                ..Default::default()
            };
            if let Err(e) = declaration.normalize() {
                out.push(refuse(e.to_string()));
            }
        }
        let state: Vec<_> = parsed
            .declarations
            .state
            .iter()
            .flat_map(|(keys, _)| keys)
            .collect();
        for (role, ty) in &roles {
            let valid = d
                .fields
                .iter()
                .find(|(r, _)| r == role)
                .is_some_and(|(_, key)| state.iter().any(|k| k.key == *key && k.value_type == *ty));
            if !valid {
                out.push(refuse(format!(
                    "television requires field {role} with type {ty:?}"
                )));
            }
        }
        fn cell_exists(cell: &goya_lang::SceneCell, id: &str) -> bool {
            cell.authored_id.as_deref() == Some(id)
                || cell.children.iter().any(|c| cell_exists(c, id))
        }
        for (role, id) in &d.previews {
            let valid = role == "big"
                || (1..=4).any(|n| role == &format!("channel_{n}") || role == &format!("input_{n}"));
            if !valid || !cell_exists(&parsed.scene.root, id) {
                out.push(refuse(format!("invalid television preview {role}: {id}")));
            }
        }
        for (role, _) in &d.fields {
            if !roles.iter().any(|(r, _)| r == role) {
                out.push(refuse(format!("unknown television field {role}")));
            }
        }
    }
    for i in parsed
        .scene
        .interactions
        .iter()
        .filter(|i| i.class == InteractionClass::D2)
    {
        for r in &i.requests {
            let words: Vec<&str> = r.request_utf8.split(' ').collect();
            let Some(d) = decls
                .iter()
                .find(|d| words.first() == Some(&d.name.as_str()))
            else {
                continue;
            };
            if r.effect_kind.as_str() != "network" || r.result_type != EffectValueType::Text {
                out.push(refuse(format!(
                    "requests to @apps {} are network effects with a text result ({})",
                    d.name, i.name
                )));
            }
            let tv_ok = d.television
                && match words.as_slice() {
                    [_, "control", "pair" | "disconnect" | "forget"] => {
                        d.control_endpoint.is_some()
                    }
                    [_, "guide", "refresh" | "next" | "previous"] => true,
                    [_, "tune", slot] => {
                        d.control_endpoint.is_some() && matches!(*slot, "1" | "2" | "3" | "4")
                    }
                    [_, "input", port] => matches!(*port, "1" | "2" | "3" | "4"),
                    _ => false,
                };
            let ok = tv_ok
                || matches!(words.as_slice(), [_, "launch", app] if d.apps.iter().any(|(n, _)| n == app));
            if !ok
                && d.television
                && d.control_endpoint.is_none()
                && matches!(words.as_slice(), [_, "tune", _])
            {
                out.push(refuse(format!(
                    "request \"{}\" in {} tunes only through a declared control-endpoint; direct tuning is denied on this TV",
                    r.request_utf8, i.name
                )));
                continue;
            }
            if !ok {
                out.push(refuse(format!(
                    "request \"{}\" in {} is not \"{} launch APP\" with an app declared in @apps {}",
                    r.request_utf8, i.name, d.name, d.name
                )));
            }
        }
    }
    out
}

fn config_js(parsed: &ParsedScene) -> Option<String> {
    let d = parsed.declarations.apps.first()?;
    let apps: Vec<String> = d
        .apps
        .iter()
        .map(|(n, id)| format!("{}:{}", json_string(n), json_string(id)))
        .collect();
    Some(
        format!(
            "{{name:{},apps:{{{}}}}}",
            json_string(&d.name),
            apps.join(",")
        )
        .replace('<', "\\u003c"),
    )
}

/// The runtime for the scene's `@apps`, or `None` when it declares none.
pub fn runtime_js(parsed: &ParsedScene) -> Option<String> {
    let config = config_js(parsed)?;
    let d = parsed.declarations.apps.first()?;
    let fields = d
        .fields
        .iter()
        .map(|(n, k)| format!("{}:{}", json_string(n), json_string(k)))
        .collect::<Vec<_>>()
        .join(",");
    let previews = d
        .previews
        .iter()
        .map(|(n, id)| format!("{}:{}", json_string(n), json_string(id)))
        .collect::<Vec<_>>()
        .join(",");
    let control = d.control_endpoint.as_ref().and_then(|endpoint| {
        let artifact = goya_caprichios::webos_service_caprichio::Declaration {
            client_id: parsed.scene.name.clone(), endpoint: endpoint.clone(), ..Default::default()
        }.normalize().ok()?.lower_checked(true).ok()?;
        // Direct tuning lowers only through the declared paired relay; the
        // denied direct Luna tuner is never emitted (the direct tuning issue).
        let tune = goya_caprichios::direct_tuning_caprichio::DirectTuningDeclaration {
            channel: goya_caprichios::direct_tuning_caprichio::MAX_CHANNEL_NUMBER,
            preview_only: false,
        }
        .normalize()
        .ok()?
        .lower_checked(
            goya_caprichios::direct_tuning_caprichio::Target::ProcessLocalRust,
            goya_caprichios::direct_tuning_caprichio::RuntimeCapabilities {
                process_local_memory: true,
                monotonic_clock: true,
                tuning_relay: true,
            },
        )
        .ok()?;
        let head = &artifact.config_json[..artifact.config_json.len() - 1];
        let config = format!(
            "{head},\"tunePolicy\":{{\"contract\":\"{}\",\"maxChannelNumber\":{},\"maxPending\":{},\"serialized\":true}}}}",
            tune.contract,
            goya_caprichios::direct_tuning_caprichio::MAX_CHANNEL_NUMBER,
            goya_caprichios::direct_tuning_runtime::MAX_PENDING_REQUESTS
        );
        Some((config, artifact.source))
    });
    let control_config = control.as_ref().map_or("null", |c| c.0.as_str());
    let region = d.region.as_deref().map_or("null".to_string(), json_string);
    let config = if d.television {
        format!("{},television:true,region:{region},control:{control_config},fields:{{{fields}}},previews:{{{previews}}}}}", &config[..config.len()-1])
    } else {
        config
    };
    let tv = if d.television {
        format!(
            "{}\n{}\n{}",
            control.as_ref().map_or("", |c| c.1.as_str()),
            include_str!("freeview.js")
                .replace("__FREEVIEW_CONFIG__", include_str!("freeview.json")),
            include_str!("television.js")
        )
    } else {
        String::new()
    };
    Some(
        RUNTIME
            .replace("__CONTRACT__", CONTRACT)
            .replace("__SERVICE__", SERVICE)
            .replace("__CONFIG__", &config)
            .replace("__TELEVISION__", &tv),
    )
}

const RUNTIME: &str = r#"/* Generated by Arachnid (__CONTRACT__): opens the applications the
   scene declares in @apps. Compiler output, identical for every app apart
   from CONFIG. */
(function () {
  "use strict";
  var CONFIG = __CONFIG__;
  var SERVICE = "__SERVICE__";
  var TIMEOUT_MS = 8000;
  var A = window.Arachnid;
  /* Bridges are kept until they answer, so they are not collected first. */
  var inflight = [];

  function call(uri, params) {
    return new Promise(function (resolve, reject) {
      var Bridge = window.PalmServiceBridge || window.WebOSServiceBridge;
      if (typeof Bridge !== "function") { reject(new Error("this TV offers no service bridge to the app")); return; }
      var bridge = new Bridge(), done = false;
      inflight.push(bridge);
      function finish() { done = true; inflight.splice(inflight.indexOf(bridge), 1); }
      var timer = setTimeout(function () { if (!done) { finish(); reject(new Error("the TV did not answer")); } }, TIMEOUT_MS);
      bridge.onservicecallback = function (msg) {
        if (done) return;
        clearTimeout(timer); finish();
        var r = null;
        try { r = JSON.parse(msg); } catch (e) { reject(new Error("the TV's answer was unreadable")); return; }
        if (r && r.returnValue === true) resolve(r);
        else reject(new Error((r && (r.errorText || r.errorCode)) || "the TV refused"));
      };
      try { bridge.call(uri, JSON.stringify(params)); } catch (e) { clearTimeout(timer); finish(); reject(e); }
    });
  }

  __TELEVISION__

  A.provide("network", function (request) {
    var w = request.split(" ");
    if (CONFIG.television && w[1] !== "launch") return televisionRequest(w);
    var id = w[1] === "launch" && CONFIG.apps.hasOwnProperty(w[2]) ? CONFIG.apps[w[2]] : null;
    if (id === null) return Promise.reject(new Error("@apps " + CONFIG.name + " has no request " + request));
    return call(SERVICE, { id: id }).then(
      function () { return "Opening " + w[2]; },
      function (e) { return "Could not open " + w[2] + ": " + e.message; });
  }, CONFIG.name);
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = r#"@ontology apps_fixture {
  @cell root { id: "root"; fill: #f4f1ea;
    @cell notice { id: "notice"; position_p: (0.05, 0.05, 0); extent_p: (0.9, 0.1, 0); text-from: state.notice; text-size-p: 0.5; }
    @button browser { id: "browser"; position_p: (0.05, 0.8, 0); extent_p: (0.3, 0.12, 0); text: "Browser"; text-size-p: 0.35; fill: #d9e2ec; remote-colour: red; }
  }
  @state { notice: text = "" session; }
  @apps tv { id: "apps.tv"; app browser: "com.webos.app.browser"; app pairs: "com.goya.arachnid.pairs"; }
  @interaction open_browser { id: "action.browser"; trigger: button.browser.activate; class: D2; effects { network; } requests { r: effect network capability "network" request "tv launch browser" result text; } state { write notice: text; } input { } set notice = effect.r; }
}
"#;

    fn diags(src: &str) -> Vec<String> {
        let parsed = goya_lang::parse_strict_gssh3_live(src).unwrap_or_else(|e| panic!("{e}"));
        let mut d = check(&parsed);
        d.extend(crate::lanlink::check(&parsed));
        d.iter().map(|d| d.message.clone()).collect()
    }

    #[test]
    fn fixture_is_lowered() {
        assert!(diags(SCENE).is_empty(), "{:?}", diags(SCENE));
        let js = runtime_js(&goya_lang::parse_strict_gssh3_live(SCENE).unwrap()).unwrap();
        assert!(js.contains(r#"var CONFIG = {name:"tv",apps:{"browser":"com.webos.app.browser","pairs":"com.goya.arachnid.pairs"}};"#), "{js}");
        assert!(js.contains(SERVICE));
    }

    #[test]
    fn launches_name_declared_apps() {
        assert!(
            diags(&SCENE.replace("tv launch browser", "tv launch netflix"))[0]
                .contains("not \"tv launch APP\"")
        );
        assert!(
            diags(&SCENE.replace("tv launch browser", "tv open browser"))[0]
                .contains("not \"tv launch APP\"")
        );
        assert!(
            diags(&SCENE.replace("tv launch browser", "tv launch browser now"))[0]
                .contains("not \"tv launch APP\"")
        );
        assert!(
            diags(&SCENE.replace("tv launch browser", "telly launch browser"))[0]
                .contains("addressed to no @link or @apps")
        );
        assert!(
            diags(&SCENE.replace("com.webos.app.browser", "Com Browser"))[0]
                .contains("not a webOS application id")
        );
    }

    #[test]
    fn no_apps_no_runtime() {
        let parsed =
            goya_lang::parse_strict_gssh3_live(include_str!("../fixtures/lanlink.gscene")).unwrap();
        assert!(runtime_js(&parsed).is_none());
        assert!(check(&parsed).is_empty());
    }

    fn television_scene() -> String {
        let mut source = SCENE.to_string();
        let mut fields = String::from("television: \"uk\";");
        let mut state = String::new();
        for (name, ty, value) in [
            ("guide_status", "text", "\"\""),
            ("input_status", "text", "\"\""),
            ("preview_status", "text", "\"\""),
            ("page", "int", "1"),
            ("channel_count", "int", "0"),
            ("input_count", "int", "0"),
            ("big", "bool", "false"),
            ("big_bar", "bool", "false"),
            ("big_channel", "text", "\"\""),
            ("big_now", "text", "\"\""),
            ("big_next", "text", "\"\""),
        ] {
            fields.push_str(&format!("field {name}: state.{name};"));
            state.push_str(&format!("{name}: {ty} = {value} host;"));
        }
        for n in 1..=4 {
            for (name, ty, value) in [
                ("channel", "text", "\"\""),
                ("now", "text", "\"\""),
                ("next", "text", "\"\""),
                ("input_label", "text", "\"\""),
                ("available", "bool", "false"),
                ("connected", "bool", "false"),
            ] {
                fields.push_str(&format!("field {name}_{n}: state.{name}_{n};"));
                state.push_str(&format!("{name}_{n}: {ty} = {value} host;"));
            }
        }
        source = source.replace("@state {", &format!("@state {{ {state}"));
        source.replace("@apps tv {", &format!("@apps tv {{ {fields}"))
    }

    #[test]
    fn television_contract_checks_fields_requests_and_previews() {
        let source = television_scene();
        assert!(diags(&source).is_empty(), "{:?}", diags(&source));
        for request in [
            "tv guide refresh",
            "tv guide next",
            "tv guide previous",
            "tv input 1",
        ] {
            assert!(
                diags(&source.replace("tv launch browser", request)).is_empty(),
                "{request}"
            );
        }
        assert!(!diags(&source.replace("tv launch browser", "tv tune 5")).is_empty());
        assert!(
            diags(&source.replace("tv launch browser", "tv tune 4"))[0]
                .contains("declared control-endpoint"),
            "tune without a control endpoint must be refused"
        );
        assert!(!diags(
            &source
                .replace("field guide_status: state.guide_status;", "")
                .replace("guide_status: text = \"\" host;", "")
        )
        .is_empty());
        assert!(!diags(
            &source.replace("@apps tv {", "@apps tv { preview channel_1: \"missing\";")
        )
        .is_empty());
        let controlled = source.replace("@apps tv {", "@apps tv { control-endpoint: \"ws://127.0.0.1:3000\"; field control_status: state.control_status;").replace("@state {", "@state { control_status: text = \"\" host;");
        assert!(diags(&controlled).is_empty());
        assert!(diags(&controlled.replace("tv launch browser", "tv control pair")).is_empty());
        assert!(diags(&controlled.replace("tv launch browser", "tv tune 4")).is_empty());
        assert!(
            !diags(&controlled.replace("ws://127.0.0.1:3000", "ws://192.168.1.182:3000"))
                .is_empty()
        );
        assert!(!diags(&source.replace("tv launch browser", "tv control pair")).is_empty());
        let parsed = goya_lang::parse_strict_gssh3_live(&controlled).unwrap();
        let js = runtime_js(&parsed).unwrap();
        assert!(js.contains(r#""tunePolicy":{"contract":"goya.media.tuning.peer_relay.v1","maxChannelNumber":9999,"maxPending":8,"serialized":true}"#), "{js}");
        let parsed = goya_lang::parse_strict_gssh3_live(&source).unwrap();
        let js = runtime_js(&parsed).unwrap();
        assert!(js.contains("service/webos-broadcast-preview"));
        assert!(!js.contains("__TELEVISION__"));
        assert!(goya_lang::parse_strict_gssh3_live(
            &source.replace("field now_1: state.now_1;", "field now_1: state.channel_1;")
        )
        .is_err());
    }
}
