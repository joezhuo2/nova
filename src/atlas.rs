use crate::privacy::Mask;
use crate::vault::{self, Leaf, Place};
use glam::Vec3;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const SPACE: f32 = 1.5;
const FLAT: f32 = 0.6;
const APART: f32 = 3.5;
const MANY_LINKS: f32 = 12.0;
const IMPORTANT: u32 = 5;
const MOST_LINES: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub path: String,
    pub group: usize,
    pub tags: Vec<String>,
    pub linked: u32,
    pub pinned: bool,
    pub at: u64,
    pub pos: Vec3,
}

impl Node {
    pub fn name(&self) -> &str {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        name.get(..name.len().saturating_sub(3)).unwrap_or(name)
    }

    pub fn weight(&self) -> f32 {
        if self.pinned { 1.0 } else { ((1.0 + self.linked as f32).ln() / (1.0 + MANY_LINKS).ln()).min(1.0) }
    }

    pub fn important(&self) -> bool {
        self.pinned || self.linked >= IMPORTANT
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub pos: Vec3,
    pub radius: f32,
    pub notes: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atlas {
    pub place: Place,
    pub nodes: Vec<Node>,
    pub groups: Vec<Group>,
    pub lines: Vec<(usize, usize, u32)>,
    pub tags: Vec<(String, usize)>,
    pub left: usize,
}

impl Atlas {
    pub fn reach(&self) -> f32 {
        self.groups.iter().map(|g| g.pos.length() + g.radius).fold(0.0, f32::max)
    }
}

#[derive(Default)]
pub struct Load {
    pub asked: Option<Place>,
    pub shown: Option<Place>,
    pub atlas: Arc<Atlas>,
    pub failed: Option<String>,
    pub busy: bool,
}

pub type Shared = Arc<Mutex<Load>>;

pub fn lock(load: &Shared) -> MutexGuard<'_, Load> {
    load.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn group_of(path: &str) -> &str {
    let dir = path.rsplit_once('/').map_or("", |p| p.0);
    dir.match_indices('/').nth(1).map_or(dir, |(i, _)| &dir[..i])
}

fn even(k: u32) -> Vec3 {
    let (a, b) = ((k as f64 * 0.754_877_666_246_693 + 0.5).fract() as f32, (k as f64 * 0.569_840_290_998_053_3).fract() as f32 * std::f32::consts::TAU);
    let z = 1.0 - 2.0 * a;
    let r = (1.0 - z * z).sqrt();
    Vec3::new(r * b.cos(), z, r * b.sin())
}

fn seed(name: &str) -> u32 {
    name.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

fn spot(seed: u32, slot: u32) -> Vec3 {
    even(seed % 997 + slot) * SPACE * (slot as f32 + 0.35).cbrt()
}

fn ball(slots: u32) -> f32 {
    SPACE * (slots as f32).cbrt().max(1.0)
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Places {
    groups: BTreeMap<String, Vec3>,
    notes: BTreeMap<String, u32>,
}

impl Places {
    fn read(v: &Value) -> Places {
        let vec = |v: &Value| Some(Vec3::new(v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32)).filter(|p| p.is_finite() && p.length() < 1e5);
        Places {
            groups: v["groups"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), vec(v)?))).collect(),
            notes: v["notes"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), u32::try_from(v.as_u64()?).ok().filter(|n| *n < 1 << 20)?))).collect(),
        }
    }

    fn json(&self) -> Value {
        json!({"groups": self.groups.iter().map(|(k, p)| (k.clone(), json!([p.x, p.y, p.z]))).collect::<serde_json::Map<_, _>>(), "notes": self.notes})
    }

    fn settle(&mut self, leaves: &[Leaf]) {
        let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        leaves.iter().for_each(|l| groups.entry(group_of(&l.path)).or_default().push(&l.path));
        self.groups.retain(|g, _| groups.contains_key(g.as_str()));
        let there: HashSet<&str> = leaves.iter().map(|l| l.path.as_str()).collect();
        self.notes.retain(|n, _| there.contains(n.as_str()));
        let mut radii: HashMap<&str, f32> = HashMap::new();
        for (group, notes) in &groups {
            let mut used = HashSet::new();
            for n in notes {
                if self.notes.get(*n).is_some_and(|slot| !used.insert(*slot)) {
                    self.notes.remove(*n);
                }
            }
            let mut next = 0;
            for n in notes.iter().filter(|n| !self.notes.contains_key(**n)).copied().collect::<Vec<_>>() {
                while !used.insert(next) {
                    next += 1;
                }
                self.notes.insert(n.into(), next);
            }
            radii.insert(group, ball(used.iter().max().map_or(1, |m| m + 1)));
        }
        let top = |g: &str| g.split('/').next().unwrap_or_default().to_string();
        let mut sizes: HashMap<String, usize> = HashMap::new();
        groups.iter().for_each(|(g, n)| *sizes.entry(top(g)).or_default() += n.len());
        let mut fresh: Vec<&str> = groups.keys().copied().filter(|g| !self.groups.contains_key(*g)).collect();
        fresh.sort_by_cached_key(|g| (std::cmp::Reverse(sizes[&top(g)]), top(g), g.contains('/'), std::cmp::Reverse(groups[g].len()), g.to_string()));
        let mut taken: Vec<(Vec3, f32)> = self.groups.iter().map(|(g, p)| (*p, radii[g.as_str()])).collect();
        let mut tried: HashMap<String, (Vec3, u32)> = HashMap::new();
        for g in fresh {
            let radius = radii[g];
            let near = self.groups.iter().find(|(k, _)| top(k) == top(g)).map(|(_, p)| *p);
            let (anchor, k) = tried.entry(top(g)).or_insert((near.unwrap_or_default(), 0));
            let at = loop {
                let p = *anchor + even(*k) * Vec3::new(1.0, FLAT, 1.0) * SPACE * (*k as f32).cbrt();
                *k += 1;
                if taken.iter().all(|(q, r)| p.distance(*q) >= r + radius + APART) {
                    break p;
                }
            };
            taken.push((at, radius));
            self.groups.insert(g.into(), (at * 100.0).round() / 100.0);
        }
    }
}

fn resolve(leaves: &[Leaf]) -> Vec<Vec<usize>> {
    let bare = |p: &str| p.get(..p.len().saturating_sub(3)).unwrap_or(p).to_lowercase();
    let whole: HashMap<String, usize> = leaves.iter().enumerate().map(|(i, l)| (bare(&l.path), i)).collect();
    let mut named: HashMap<String, Vec<usize>> = HashMap::new();
    for (path, i) in &whole {
        named.entry(path.rsplit('/').next().unwrap_or_default().to_string()).or_default().push(*i);
    }
    let beside = |from: &str, to: &str| {
        let mut parts: Vec<&str> = from.rsplit_once('/').map_or(Vec::new(), |p| p.0.split('/').collect());
        for p in to.split(['/', '\\']) {
            match p {
                "" | "." => {}
                ".." => _ = parts.pop(),
                p => parts.push(p),
            }
        }
        parts.join("/")
    };
    leaves.iter().enumerate().map(|(i, l)| {
        let find = |link: &String| {
            let to = link.to_lowercase();
            let to = to.strip_suffix(".md").unwrap_or(&to).trim_matches('/');
            if to.starts_with("./") || to.starts_with("../") {
                whole.get(&beside(&l.path.to_lowercase(), to)).or_else(|| whole.get(to.trim_start_matches("./"))).copied()
            } else {
                whole.get(to).copied().or_else(|| {
                    let same = named.get(to.rsplit('/').next()?)?;
                    let fits = |k: &&usize| !to.contains('/') || bare(&leaves[**k].path).ends_with(&format!("/{to}"));
                    same.iter().filter(fits).min_by_key(|k| (group_of(&leaves[**k].path) != group_of(&l.path), leaves[**k].path.len(), &leaves[**k].path)).copied()
                })
            }
        };
        let to: HashSet<usize> = l.links.iter().filter_map(find).filter(|k| *k != i).collect();
        to.into_iter().collect()
    }).collect()
}

fn build(place: Place, leaves: Vec<Leaf>, left: usize, places: &Places) -> Atlas {
    let mut groups: Vec<Group> = places.groups.iter().map(|(name, pos)| Group { name: name.clone(), pos: *pos, radius: 0.0, notes: 0 }).collect();
    let index: HashMap<String, usize> = groups.iter().enumerate().map(|(i, g)| (g.name.clone(), i)).collect();
    let links = resolve(&leaves);
    let mut linked = vec![0; leaves.len()];
    links.iter().flatten().for_each(|k| linked[*k] += 1);
    let mut tags: HashMap<String, usize> = HashMap::new();
    leaves.iter().flat_map(|l| &l.tags).for_each(|t| *tags.entry(t.clone()).or_default() += 1);
    let nodes: Vec<Node> = leaves.into_iter().zip(linked).map(|(l, linked)| {
        let name = group_of(&l.path);
        let (group, slot) = (index[name], places.notes[&l.path]);
        let g = &mut groups[group];
        (g.radius, g.notes) = (g.radius.max(ball(slot + 1)), g.notes + 1);
        Node { group, pos: g.pos + spot(seed(name), slot), path: l.path, tags: l.tags, linked, pinned: l.pinned, at: l.at }
    }).collect();
    let mut between: HashMap<(usize, usize), u32> = HashMap::new();
    for (i, to) in links.iter().enumerate() {
        for k in to {
            let (a, b) = (nodes[i].group, nodes[*k].group);
            if a != b {
                *between.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let mut lines: Vec<(usize, usize, u32)> = between.into_iter().map(|((a, b), n)| (a, b, n)).collect();
    lines.sort_unstable_by_key(|l| (std::cmp::Reverse(l.2), l.0, l.1));
    lines.truncate(MOST_LINES);
    let mut tags: Vec<(String, usize)> = tags.into_iter().collect();
    tags.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Atlas { place, nodes, groups, lines, tags, left }
}

fn load(hub: &vault::Shared, place: &Place, mask: &Mask, file: Option<&Path>) -> Result<Atlas, String> {
    let (leaves, left) = vault::leaves(hub, place, mask)?;
    let mut all = file.and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
    let key = place.root.to_string_lossy().into_owned();
    let before = Places::read(&all[&key]);
    let mut places = before.clone();
    places.settle(&leaves);
    if let Some(f) = file.filter(|_| places != before && !leaves.is_empty()) {
        all[&key] = places.json();
        let part = f.with_extension("part");
        _ = f.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(&part, all.to_string()).and_then(|()| std::fs::rename(&part, f));
    }
    Ok(build(place.clone(), leaves, left, &places))
}

pub fn ask(shared: &Shared, hub: &vault::Shared, place: Place, mask: Mask, file: Option<PathBuf>) {
    let mut l = lock(shared);
    l.asked = Some(place);
    if std::mem::replace(&mut l.busy, true) {
        return;
    }
    drop(l);
    let (shared, hub) = (shared.clone(), hub.clone());
    std::thread::spawn(move || {
        loop {
            let Some(place) = lock(&shared).asked.clone() else { break };
            let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load(&hub, &place, &mask, file.as_deref()))).unwrap_or_else(|_| Err("Nova could not lay out these notes".into()));
            let mut l = lock(&shared);
            if l.asked.as_ref() != Some(&place) {
                continue;
            }
            match got {
                Ok(a) => (l.atlas, l.failed) = (Arc::new(a), None),
                Err(e) => (l.atlas, l.failed) = (Arc::default(), Some(e)),
            }
            (l.shown, l.busy) = (Some(place), false);
            return;
        }
        lock(&shared).busy = false;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(path: &str, links: &[&str]) -> Leaf {
        Leaf { path: path.into(), links: links.iter().map(|l| l.to_string()).collect(), ..Leaf::default() }
    }

    fn atlas(leaves: &[Leaf], places: &mut Places) -> Atlas {
        places.settle(leaves);
        build(Place::default(), leaves.to_vec(), 0, places)
    }

    #[test]
    fn links_find_their_note_by_name_path_and_neighbour() {
        let leaves = [
            leaf("projects/nova/nova.md", &["nova-build", "me", "./../halo/build.md", "gone", "nova"]),
            leaf("projects/nova/build.md", &[]),
            leaf("projects/nova/nova-build.md", &["build"]),
            leaf("projects/halo/build.md", &["../nova/build", "Projects/Nova/Nova.md"]),
            leaf("me.md", &["./projects/nova/nova.md"]),
        ];
        let a = atlas(&leaves, &mut Places::default());
        let linked: Vec<u32> = a.nodes.iter().map(|n| n.linked).collect();
        assert_eq!(linked, [2, 2, 1, 1, 1]);
        let named = |i: usize| a.groups[i].name.as_str();
        let mut lines: Vec<(&str, &str, u32)> = a.lines.iter().map(|l| (named(l.0), named(l.1), l.2)).collect();
        lines.sort_unstable();
        assert_eq!(lines, [("", "projects/nova", 2), ("projects/halo", "projects/nova", 3)]);
        assert!(a.nodes[0].weight() > a.nodes[2].weight() && Node { pinned: true, ..a.nodes[2].clone() }.weight() == 1.0);
        assert_eq!((group_of("a/b/c/d.md"), group_of("a/b.md"), group_of("a.md"), a.nodes[4].name()), ("a/b", "a", "", "me"));
    }

    #[test]
    fn a_star_keeps_its_place_when_notes_come_and_go_and_after_a_restart() {
        let mut leaves: Vec<Leaf> = (0..300).map(|i| leaf(&format!("{}/{}/n{i}.md", ["a", "b", "c"][i % 3], i % 7), &[])).collect();
        let mut places = Places::default();
        let first = atlas(&leaves, &mut places);
        let at = |a: &Atlas| a.nodes.iter().map(|n| (n.path.clone(), n.pos)).collect::<HashMap<_, _>>();
        let mut places = Places::read(&serde_json::from_str(&places.json().to_string()).unwrap());
        assert_eq!(at(&atlas(&leaves, &mut places)), at(&first), "the same after a restart");
        leaves.retain(|l| !l.path.ends_with("5.md"));
        leaves.extend((0..200).map(|i| leaf(&format!("new{}/x{i}.md", i % 9), &[])));
        leaves.insert(0, leaf("a/0/0.md", &[]));
        let after = at(&atlas(&leaves, &mut places));
        assert!(at(&first).iter().filter_map(|(p, at)| Some((at, after.get(p)?))).all(|(a, b)| a == b), "nothing that stays moves");
        let mut seen: Vec<Vec3> = after.values().copied().collect();
        seen.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert!(seen.windows(2).all(|w| w[0] != w[1]), "no two stars share a place");
    }

    #[test]
    fn folders_stand_apart_and_stars_inside_do_not_touch() {
        let leaves: Vec<Leaf> = (0..5000).map(|i| leaf(&format!("f{}/s{}/n{i}.md", i % 13, (i * i) % 17), &[])).collect();
        let from = std::time::Instant::now();
        let a = atlas(&leaves, &mut Places::default());
        println!("{} groups in {:?}, reach {}", a.groups.len(), from.elapsed(), a.reach());
        for (i, g) in a.groups.iter().enumerate() {
            assert!(a.groups[i + 1..].iter().all(|h| g.pos.distance(h.pos) > g.radius + h.radius), "{} overlaps", g.name);
        }
        let near = (0..400).flat_map(|i| (0..i).map(move |k| (i, k))).map(|(i, k)| spot(7, i).distance(spot(7, k))).fold(f32::MAX, f32::min);
        assert!(near > SPACE * 0.3, "{near}");
    }

    #[test]
    fn a_broken_places_file_is_ignored() {
        let bad = json!({"groups": {"a": ["x", 1, 2], "b": [1, 2]}, "notes": {"a/n.md": -4, "b/n.md": "x"}});
        assert_eq!(Places::read(&bad), Places::default());
        assert_eq!(Places::read(&json!([1])), Places::default());
        let twice = json!({"groups": {}, "notes": {"a/n.md": 3, "a/m.md": 3}});
        let a = atlas(&[leaf("a/n.md", &[]), leaf("a/m.md", &[])], &mut Places::read(&twice));
        assert_ne!(a.nodes[0].pos, a.nodes[1].pos);
    }
}
