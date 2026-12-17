//! Portable menu semantics for the devices.input.gamepad catalog entry.
//! A plan describes one logical player. Hardware qualification is separate.
use std::collections::BTreeSet;
pub const CONTRACT: &str = "goya.devices.input.gamepad.v1";
pub const ACTIONS: [&str; 6] = ["up", "down", "left", "right", "activate", "cancel"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: &'static str,
    /// In ACTIONS order. Indices are local to the named backend.
    pub buttons: [u8; 6],
    pub prompts: [&'static str; 6],
    pub axes: [u8; 2],
    pub engage: i16,
    pub release: i16,
}

#[derive(Clone, Debug)]
pub struct Target<'a> {
    pub name: &'a str,
    pub rect: [i32; 4],
    pub visible_focus: bool,
    pub nav: [Option<usize>; 4],
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub profile: Profile,
    pub initial: Option<usize>,
    /// Informational TV layout advisories, in scene order.
    pub advisories: Vec<String>,
}

impl Profile {
    pub fn normalize(self) -> Result<Self, String> {
        if self.id.trim().is_empty()
            || self.axes[0] == self.axes[1]
            || self.release < 0
            || self.release >= self.engage
        {
            return Err("invalid gamepad profile, axes or stick thresholds".into());
        }
        for i in 0..6 {
            if self.buttons[..i].contains(&self.buttons[i])
                || self.prompts[i].trim().is_empty()
                || self.prompts[..i].contains(&self.prompts[i])
            {
                return Err(format!("missing or ambiguous binding for {}", ACTIONS[i]));
            }
        }
        Ok(self)
    }
}

/// Check both reachability and escape using two linear graph walks. No
/// geometric reordering or invented edges: the scene runtime owns navigation.
pub fn lower_checked(
    profile: Profile,
    extent: [i32; 2],
    initial: Option<usize>,
    nodes: &[Target<'_>],
) -> Result<Plan, String> {
    let profile = profile.normalize()?;
    let [w, h] = extent;
    if w <= 0 || h <= 0 || nodes.len() > 4096 {
        return Err("invalid viewport or too many controls".into());
    }
    let mut plan = Plan {
        profile,
        initial,
        advisories: vec![],
    };
    if nodes.is_empty() && initial.is_none() {
        return Ok(plan);
    }
    let root = initial
        .filter(|&i| i < nodes.len())
        .ok_or("interactive scene needs a valid initial focus")?;
    let mut names = BTreeSet::new();
    let mut forward = vec![vec![]; nodes.len()];
    let mut reverse = forward.clone();
    for (i, n) in nodes.iter().enumerate() {
        let name = n.name;
        if name.trim().is_empty() || !names.insert(name) {
            return Err(format!("empty or duplicate target '{name}'"));
        }
        let [x, y, r, b] = n.rect;
        if x < 0 || y < 0 || x >= r || y >= b || r > w || b > h {
            return Err(format!("'{name}' is empty or outside the viewport"));
        }
        if !n.visible_focus {
            return Err(format!("'{name}' has no visible change on focus"));
        }
        if x < w / 20 || y < h / 20 || r > w - w / 20 || b > h - h / 20 {
            plan.advisories
                .push(format!("'{name}' extends beyond the inner 90% TV area"));
        }
        if (r - x).min(b - y) < h / 24 {
            plan.advisories.push(format!(
                "'{name}' is smaller than 1/24 of the screen height"
            ));
        }
        for j in n.nav.into_iter().flatten() {
            if j >= nodes.len() {
                return Err(format!("'{name}' has an invalid navigation destination"));
            }
            forward[i].push(j);
            reverse[j].push(i);
        }
    }
    for (graph, reason) in [
        (&forward, "is unreachable from"),
        (&reverse, "cannot return to"),
    ] {
        let mut seen = vec![false; nodes.len()];
        let mut todo = vec![root];
        while let Some(i) = todo.pop() {
            if !std::mem::replace(&mut seen[i], true) {
                todo.extend(&graph[i]);
            }
        }
        if let Some(i) = seen.iter().position(|x| !x) {
            return Err(format!(
                "'{}' {reason} initial focus '{}' using directions",
                nodes[i].name, nodes[root].name
            ));
        }
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds4_caprichio::PROFILE;
    fn pair() -> [Target<'static>; 2] {
        let mk = |name, nav, y| Target {
            name,
            rect: [120, y, 520, y + 80],
            nav,
            visible_focus: true,
        };
        [
            mk("video", [None, Some(1), None, None], 100),
            mk("audio", [Some(0), None, None, None], 200),
        ]
    }
    fn check(n: &[Target<'_>]) -> Result<Plan, String> {
        lower_checked(PROFILE, [1920, 1080], Some(0), n)
    }
    #[test]
    fn portable_layout() {
        let n = pair();
        let a = check(&n).unwrap();
        assert_eq!(a, check(&n).unwrap());
        assert!(a.advisories.is_empty());
        let mut alternate = PROFILE;
        alternate.buttons.swap(4, 5);
        alternate.prompts.swap(4, 5);
        alternate.id = "test-alternate";
        let b = lower_checked(alternate, [1920, 1080], Some(0), &n).unwrap();
        assert_eq!(a.initial, b.initial);
        assert_eq!(a.advisories, b.advisories);
        assert_ne!(a.profile, b.profile);
        assert!(lower_checked(PROFILE, [1920, 1080], None, &[]).is_ok());
        assert!(lower_checked(PROFILE, [1920, 1080], None, &n).is_err());
    }
    #[test]
    fn plan_rejects_inaccessible_controls() {
        let mut n = pair();
        n[0].nav[1] = None;
        assert!(check(&n).unwrap_err().contains("unreachable"));
        let mut n = pair();
        n[1].nav[0] = None;
        assert!(check(&n).unwrap_err().contains("cannot return"));
        let mut n = pair();
        n[1].visible_focus = false;
        assert!(check(&n).is_err());
        let mut n = pair();
        n[0].nav[1] = Some(2);
        assert!(check(&n).is_err());
        let mut n = pair();
        n[1].name = "video";
        assert!(check(&n).is_err());
        let mut n = pair();
        n[0].rect = [0, 0, 20, 20];
        assert_eq!(check(&n).unwrap().advisories.len(), 2);
        n[0].rect[0] = -1;
        assert!(check(&n).is_err());
    }
    #[test]
    fn bad_profiles() {
        let mut p = PROFILE;
        p.release = p.engage;
        assert!(p.normalize().is_err());
        let mut p = PROFILE;
        p.buttons[4] = p.buttons[5];
        assert!(p.normalize().is_err());
        let mut p = PROFILE;
        p.axes[0] = p.axes[1];
        assert!(p.normalize().is_err());
        let mut p = PROFILE;
        p.prompts[1] = "";
        assert!(p.normalize().is_err());
    }
}
