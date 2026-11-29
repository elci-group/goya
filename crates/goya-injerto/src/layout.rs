//! Static, deliberately partial layout reconstruction. No Android behavior is executed.
use crate::{
    android::{self, Attribute, Element},
    hash, Analysis, Result,
};
use serde::Serialize;
use std::collections::BTreeSet;

pub const PROFILE: &str = "INJERTO-LAYOUT/1";
const ANDROID: &str = "http://schemas.android.com/apk/res/android";

#[derive(Debug, Serialize)]
pub struct Origin {
    pub scene_id: String,
    pub source_element_index: usize,
    pub source_byte_offset: usize,
    pub android_resource_id: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Preview {
    pub schema: &'static str,
    pub profile: &'static str,
    pub contract: &'static str,
    pub source_apk_sha256: Option<String>,
    pub source_layout_path: Option<String>,
    pub source_layout_sha256: String,
    pub scene_sha256: String,
    pub compatibility: &'static str,
    pub origins: Vec<Origin>,
    pub limitations: Vec<&'static str>,
    #[serde(skip)]
    pub scene: String,
}
fn error(e: &Element, message: impl AsRef<str>) -> String {
    format!(
        "INJ-L100: {} at binary XML byte {}: {}",
        e.name,
        e.byte_offset,
        message.as_ref()
    )
}
fn attr<'a>(e: &'a Element, name: &str) -> Option<&'a Attribute> {
    e.attributes
        .iter()
        .find(|a| a.namespace.as_deref() == Some(ANDROID) && a.name == name)
}
fn required<'a>(e: &'a Element, name: &str) -> Result<&'a Attribute> {
    attr(e, name).ok_or_else(|| error(e, format!("missing android:{name}")))
}
fn matches_parent(a: &Attribute) -> bool {
    matches!(a.value_type, 0x10 | 0x11) && a.data == u32::MAX
}
fn zero_dp(a: &Attribute) -> bool {
    a.value_type == 5 && a.data & 0xffffff00 == 0 && a.data & 15 == 1
}
fn weight(e: &Element) -> Result<f64> {
    let a = required(e, "layout_weight")?;
    let value = if a.value_type == 4 {
        f32::from_bits(a.data) as f64
    } else {
        f64::NAN
    };
    if !value.is_finite() || value <= 0. || value > 1_000_000. {
        return Err(error(
            e,
            "layout_weight must be a literal positive float no greater than 1000000",
        ));
    }
    Ok(value)
}
fn horizontal(e: &Element) -> Result<bool> {
    match attr(e, "orientation") {
        None => Ok(true), // Android LinearLayout's default.
        Some(a) if a.value_type == 0x10 && a.data <= 1 => Ok(a.data == 0),
        _ => Err(error(
            e,
            "orientation must be literal horizontal or vertical",
        )),
    }
}
fn text(e: &Element) -> Result<Option<&str>> {
    let Some(a) = attr(e, "text") else {
        return Ok(None);
    };
    if a.value_type != 3 {
        return Err(error(
            e,
            "android:text must be a literal; resource resolution is deferred",
        ));
    }
    // GY-LANG/1 strings have no escape syntax. Never use JSON escaping here.
    if a.value.len() > 65536
        || a.value.contains('"')
        || a.value
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(error(
            e,
            "text exceeds the limit or contains characters GY-LANG cannot represent losslessly",
        ));
    }
    Ok(Some(&a.value))
}

/// Select one exact layout path from the supplied APK set. No configuration choice is guessed.
pub fn preview(analysis: &Analysis, path: &str) -> Result<Preview> {
    let components: Vec<_> = path.split('/').collect();
    if components.len() != 3
        || components[0] != "res"
        || !(components[1] == "layout" || components[1].starts_with("layout-"))
        || !path.ends_with(".xml")
    {
        return Err("INJ-L101: select an exact res/layout[-qualifiers]/NAME.xml path".into());
    }
    let entries: Vec<_> = analysis
        .report
        .apks
        .iter()
        .flat_map(|apk| {
            apk.entries
                .iter()
                .filter(move |e| e.path == path)
                .map(move |e| (apk, e))
        })
        .collect();
    if entries.len() != 1 {
        return Err(format!("INJ-L101: layout selection matched {} entries; choose an unambiguous APK set and exact path",entries.len()));
    }
    let (apk, entry) = entries[0];
    let (_, bytes) = analysis
        .artifacts
        .iter()
        .find(|(name, _)| name == &entry.artifact)
        .ok_or("INJ-L101: layout artifact missing")?;
    if hash(bytes) != entry.sha256 {
        return Err("INJ-L101: layout artifact digest mismatch".into());
    }
    let mut result = reconstruct(bytes)?;
    result.source_apk_sha256 = Some(apk.sha256.clone());
    result.source_layout_path = Some(path.into());
    Ok(result)
}

/// Reconstruct a compiled layout in the static profile and admit the exact emitted bytes.
pub fn reconstruct(bytes: &[u8]) -> Result<Preview> {
    let document = android::binary_xml(bytes).map_err(|e| format!("INJ-L102: {e}"))?;
    if document.has_cdata {
        return Err("INJ-L100: XML text/CDATA content is unsupported".into());
    }
    let elements = &document.elements;
    if elements.len() > 512 || elements.iter().any(|e| e.depth > 32) {
        return Err("INJ-L100: layout exceeds 512 elements or 32 levels".into());
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); elements.len()];
    let mut parents: Vec<usize> = Vec::new();
    let mut origins = Vec::new();
    let mut ids = BTreeSet::new();
    for (i, e) in elements.iter().enumerate() {
        if e.namespace.is_some() || !matches!(e.name.as_str(), "LinearLayout" | "TextView") {
            return Err(error(
                e,
                "only unnamespaced LinearLayout and TextView are supported",
            ));
        }
        for a in &e.attributes {
            let allowed = matches!(
                a.name.as_str(),
                "id" | "layout_width" | "layout_height" | "layout_weight"
            ) || (e.name == "TextView" && a.name == "text")
                || (e.name == "LinearLayout" && a.name == "orientation");
            if a.namespace.as_deref() != Some(ANDROID) || !allowed {
                return Err(error(
                    e,
                    format!("unsupported attribute {:?}:{}", a.namespace, a.name),
                ));
            }
        }
        let resource_id = if let Some(a) = attr(e, "id") {
            if a.value_type != 1 || a.data == 0 {
                return Err(error(e, "android:id must be a nonzero resource reference"));
            }
            Some(format!("0x{:08x}", a.data))
        } else {
            None
        };
        let scene_id = resource_id.as_ref().map_or_else(
            || format!("injerto.node.{i}"),
            |id| format!("injerto.resource.{id}"),
        );
        if !ids.insert(scene_id.clone()) {
            return Err(error(e, "duplicate Android resource ID"));
        }
        origins.push(Origin {
            scene_id,
            source_element_index: i,
            source_byte_offset: e.byte_offset,
            android_resource_id: resource_id,
        });
        parents.truncate(e.depth);
        if let Some(&parent) = parents.last() {
            children[parent].push(i);
        }
        parents.push(i);
        required(e, "layout_width")?;
        required(e, "layout_height")?;
        text(e)?;
    }
    let root = elements.first().ok_or("INJ-L100: empty layout")?;
    if !matches_parent(required(root, "layout_width")?)
        || !matches_parent(required(root, "layout_height")?)
        || attr(root, "layout_weight").is_some()
    {
        return Err(error(
            root,
            "root must match_parent in both axes without layout_weight",
        ));
    }
    // Fractions are relative to the immediate parent, retaining nested geometry at any viewport.
    let mut boxes = vec![[0., 0., 1., 1.]; elements.len()];
    for (i, e) in elements.iter().enumerate() {
        if e.name == "TextView" {
            if !children[i].is_empty() {
                return Err(error(e, "TextView cannot contain children"));
            }
            continue;
        }
        let horizontal = horizontal(e)?;
        let list = &children[i];
        if list.is_empty() {
            return Err(error(e, "empty LinearLayout is outside this profile"));
        }
        if list.len() == 1 && attr(&elements[list[0]], "layout_weight").is_none() {
            let child = &elements[list[0]];
            if !matches_parent(required(child, "layout_width")?)
                || !matches_parent(required(child, "layout_height")?)
            {
                return Err(error(
                    child,
                    "an unweighted sole child must match_parent in both axes",
                ));
            }
            continue;
        }
        let main = if horizontal {
            "layout_width"
        } else {
            "layout_height"
        };
        let cross = if horizontal {
            "layout_height"
        } else {
            "layout_width"
        };
        let mut weights = Vec::new();
        for &child in list {
            let child = &elements[child];
            if !zero_dp(required(child, main)?) || !matches_parent(required(child, cross)?) {
                return Err(error(
                    child,
                    format!("weighted children require {main}=0dp and {cross}=match_parent"),
                ));
            }
            weights.push(weight(child)?);
        }
        let total: f64 = weights.iter().sum();
        let mut position = 0.;
        for (k, (&child, weight)) in list.iter().zip(weights).enumerate() {
            let share = weight / total;
            if share < 0.000001 {
                return Err(error(
                    &elements[child],
                    "weight share is below the supported precision",
                ));
            }
            let end = if k + 1 == list.len() {
                1.
            } else {
                position + share
            };
            boxes[child] = if horizontal {
                [position, 0., end - position, 1.]
            } else {
                [0., position, 1., end - position]
            };
            position = end;
        }
    }
    let mut scene = String::from("@ontology injerto_layout {\n");
    fn emit(
        i: usize,
        elements: &[Element],
        children: &[Vec<usize>],
        boxes: &[[f64; 4]],
        origins: &[Origin],
        out: &mut String,
    ) -> Result<()> {
        let e = &elements[i];
        let indent = "  ".repeat(e.depth + 1);
        let [x, y, w, h] = boxes[i];
        out.push_str(&format!("{indent}@cell node_{i} {{\n{indent}  id: \"{}\";\n{indent}  position_p: ({x:.12}, {y:.12}, 0);\n{indent}  extent_p: ({w:.12}, {h:.12}, 0);\n",origins[i].scene_id));
        if let Some(text) = text(e)? {
            out.push_str(&format!("{indent}  text: \"{text}\";\n"));
        }
        for &child in &children[i] {
            emit(child, elements, children, boxes, origins, out)?;
        }
        out.push_str(&format!("{indent}}}\n"));
        Ok(())
    }
    emit(0, elements, &children, &boxes, &origins, &mut scene)?;
    scene.push_str("}\n");
    goya_lang::handoff::admit_v3(&scene)
        .map_err(|e| format!("INJ-L103: GSSH/3 admission failed: {e:?}"))?;
    Ok(Preview {
        schema: "INJERTO-LAYOUT-PREVIEW/1",
        profile: PROFILE,
        contract: "GSSH/3",
        source_apk_sha256: None,
        source_layout_path: None,
        source_layout_sha256: hash(bytes),
        scene_sha256: hash(scene.as_bytes()),
        compatibility: "not_assessed",
        origins,
        limitations: vec![
            "Static structure, literal content and proportional geometry only; no application behavior or lifecycle is translated.",
            "Goya default appearance and text metrics are used; Android themes, fonts, wrapping, accessibility and pixel fidelity are not reproduced.",
            "The caller selects an exact layout variant; Android resource/configuration selection is not reproduced.",
            "Strict scene admission is not target execution evidence or an application compatibility classification.",
        ],
        scene,
    })
}
