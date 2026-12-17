//! S03 adapter from the canonical focus graph to a device-neutral plan.
//! Only the PS4 backend chooses a physical layout.
use crate::bundle::{Bundle, NONE};
use goya_caprichios::{ds4_caprichio as ds4, gamepad_caprichio as pad};
use serde_json::json;

pub struct Output {
    pub header: String,
    pub evidence: String,
}

pub fn lower_ps4(b: &Bundle, visible: &[bool]) -> Result<Output, String> {
    if visible.len() != b.buttons.len() {
        return Err("missing focus comparison".into());
    }
    let index = |i: u32| (i != NONE).then_some(i as usize);
    let targets: Vec<_> = b
        .buttons
        .iter()
        .zip(visible)
        .map(|(n, &visible_focus)| pad::Target {
            name: &n.name,
            rect: n.rect,
            visible_focus,
            nav: n.nav.map(index),
        })
        .collect();
    let plan = pad::lower_checked(
        ds4::PROFILE,
        [b.width as i32, b.height as i32],
        index(b.initial_focus),
        &targets,
    )?;
    let p = plan.profile;
    let header = render_header(p, ds4::DEVICE);
    let bindings: Vec<_> = pad::ACTIONS
        .iter()
        .enumerate()
        .map(|(i, action)| {
            json!({
                "action":action,"button":p.buttons[i],"prompt":p.prompts[i]
            })
        })
        .collect();
    let name = |i: usize| targets[i].name;
    let nodes: Vec<_> = targets
        .iter()
        .map(|n| {
            json!({
                "name":n.name,"rect":n.rect,"visible_focus":n.visible_focus,
                "directions":n.nav.map(|j|j.map(name))
            })
        })
        .collect();
    let evidence = json!({
        "contract":pad::CONTRACT,"profile":p.id,"device":ds4::DEVICE,
        "bindings":bindings,"axes":p.axes,"engage":p.engage,"release":p.release,
        "repeat":"release-before-repeat","direction_order":&pad::ACTIONS[..4],
        "initial":plan.initial.map(name),"targets":nodes,"advisories":plan.advisories,
        "activation":"trace only (pollo-static/1)","cancel":"trace only (pollo-static/1)",
        "adapter_sha256":crate::util::sha256_bytes(header.as_bytes())
    });
    Ok(Output {
        header,
        evidence: format!("{evidence:#}\n"),
    })
}

fn render_header(p: pad::Profile, device: &str) -> String {
    let list = |v: &[u8]| v.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    format!("#pragma once\n// {}\nstatic const char goya_device[] = \"{}\";\nstatic const char *const goya_prompts[] = {{{}}};\nstatic const unsigned char goya_buttons[] = {{{}}}, goya_axes[] = {{{}}};\nenum {{ goya_engage={}, goya_release={} }};\n{}",
        p.id,device,p.prompts.map(|s|format!("{s:?}")).join(","),list(&p.buttons),list(&p.axes),p.engage,p.release,include_str!("../pollo/platform/gamepad.h"))
}
