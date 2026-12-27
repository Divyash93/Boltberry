//! In which order bones and constraints are worked out, so that everything uses finished parents and targets.

use crate::data::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Bone(u32),
    Ik(u32),
    Transform(u32),
    Path(u32),
    Physics(u32),
    Slider(u32),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BoneOrder {
    pub steps: Vec<Step>,
    /// Bones that this skin uses.
    pub active: Vec<bool>,
    /// No constraints and all bones in use: just go through the bones.
    pub plain: bool,
}

/// What a skin switches on.
#[derive(Default)]
pub(crate) struct SkinParts<'a> {
    pub bones: &'a [u32],
    pub rules: &'a [String],
}

/// Name, order number and "only with a skin" of a constraint.
#[derive(Clone, Debug)]
pub(crate) struct RuleInfo {
    pub name: String,
    pub order: i32,
    pub only_with_skin: bool,
    pub step: Step,
}

struct Sorter<'a> {
    parents: &'a [u32],
    children: &'a [Vec<u32>],
    active: Vec<bool>,
    sorted: Vec<bool>,
    steps: Vec<Step>,
    stack: Vec<u32>,
}

impl Sorter<'_> {
    fn sort(&mut self, bone: u32) {
        let mut b = bone;
        while b != NONE && !self.sorted[b as usize] {
            self.stack.push(b);
            b = self.parents[b as usize];
        }
        while let Some(b) = self.stack.pop() {
            self.sorted[b as usize] = true;
            self.steps.push(Step::Bone(b));
        }
    }

    /// The children of a bone that a constraint moved must be worked out again.
    fn reset_children(&mut self, bone: u32) {
        self.stack.push(bone);
        while let Some(b) = self.stack.pop() {
            for &c in &self.children[b as usize] {
                let c_at = c as usize;
                if self.active[c_at] {
                    if self.sorted[c_at] {
                        self.stack.push(c);
                    }
                    self.sorted[c_at] = false;
                }
            }
        }
    }

    fn all_active(&self, bones: &[u32]) -> bool {
        bones.iter().all(|&b| self.active[b as usize])
    }
}

/// `rules` must already be sorted by their order number.
pub(crate) fn make_order(sk: &Skeleton, rules: &[RuleInfo], children: &[Vec<u32>], skin: &SkinParts) -> Result<BoneOrder, String> {
    let n = sk.bones.len();
    let mut in_skin = vec![false; n];
    for &b in skin.bones {
        in_skin[b as usize] = true;
    }
    let mut active = vec![true; n];
    for i in 0..n {
        let parent = sk.parents[i];
        active[i] = (!sk.bones[i].only_with_skin || in_skin[i]) && (parent == NONE || active[parent as usize]);
    }
    let sorted = active.iter().map(|a| !a).collect();
    let mut s = Sorter { parents: &sk.parents, children, active, sorted, steps: Vec::new(), stack: Vec::new() };
    for rule in rules {
        if s.steps.len() > 1_000_000 {
            return Err("The skeleton has too many constraints on too many bones".into());
        }
        if rule.only_with_skin && !skin.rules.contains(&rule.name) {
            continue;
        }
        match rule.step {
            Step::Ik(i) => {
                let c = &sk.ik[i as usize];
                if !s.active[c.target as usize] || !s.all_active(&c.bones) {
                    continue;
                }
                s.sort(c.target);
                s.sort(c.bones[0]);
                if let Some(&child) = c.bones.get(1) {
                    s.sort(child);
                    s.steps.push(rule.step);
                    s.reset_children(c.bones[0]);
                    s.sorted[child as usize] = true;
                } else {
                    s.steps.push(rule.step);
                    s.reset_children(c.bones[0]);
                }
            }
            Step::Transform(i) => {
                let c = &sk.transforms[i as usize];
                if !s.active[c.target as usize] || !s.all_active(&c.bones) {
                    continue;
                }
                s.sort(c.target);
                let local = if c.links.is_some() { c.local_target } else { c.local };
                for &b in &c.bones {
                    if local {
                        s.sort(sk.parents[b as usize]);
                    }
                    s.sort(b);
                }
                finish(&mut s, rule.step, &c.bones);
            }
            Step::Path(i) => {
                let c = &sk.paths[i as usize];
                let on = sk.slots[c.slot as usize].bone as u32;
                if !s.active[on as usize] || !s.all_active(&c.bones) {
                    continue;
                }
                s.sort(on);
                for a in &sk.attachments {
                    if a.kind == Kind::Path && sk.keys[a.key as usize].slot == c.slot && a.geometry != NONE {
                        for w in &sk.geometry[a.geometry as usize].weights {
                            s.sort(w.bone);
                        }
                    }
                }
                for &b in &c.bones {
                    s.sort(b);
                }
                finish(&mut s, rule.step, &c.bones);
            }
            Step::Physics(i) => {
                let bone = sk.physics[i as usize].bone;
                if s.active[bone as usize] {
                    s.sort(bone);
                    finish(&mut s, rule.step, &[bone]);
                }
            }
            Step::Slider(i) => {
                let c = &sk.sliders[i as usize];
                if c.bone != NONE {
                    if !s.active[c.bone as usize] {
                        continue;
                    }
                    s.sort(c.bone);
                }
                let driven: Vec<u32> = c.driven.iter().copied().filter(|&b| s.active[b as usize]).collect();
                for &b in &driven {
                    s.sort(sk.parents[b as usize]);
                }
                finish(&mut s, rule.step, &driven);
            }
            Step::Bone(_) => {}
        }
    }
    for i in 0..n {
        s.sort(i as u32);
    }
    let plain = rules.is_empty() && s.active.iter().all(|&a| a);
    Ok(BoneOrder { steps: s.steps, active: s.active, plain })
}

fn finish(s: &mut Sorter, step: Step, bones: &[u32]) {
    s.steps.push(step);
    for &b in bones {
        s.reset_children(b);
    }
    for &b in bones {
        s.sorted[b as usize] = true;
    }
}
