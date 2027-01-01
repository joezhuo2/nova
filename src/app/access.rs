use crate::*;

pub(crate) const GROUPS: [(&str, Role, &str); 8] = [
    ("strand", Role::Group, "Agents"),
    ("chrome", Role::Group, "Window controls"),
    ("usage", Role::Group, "Usage"),
    ("bar", Role::Toolbar, "Launch settings"),
    ("menu", Role::Menu, "Menu"),
    ("tab", Role::TabList, "History tabs"),
    ("row", Role::List, "History"),
    ("card", Role::Group, "Agent details"),
];

impl State {
    pub(crate) fn tree(&self) -> TreeUpdate {
        State::tree_of(&self.ui, &self.shell, &self.selected)
    }

    pub(crate) fn tree_of(ui: &Ui, shell: &Shell, selected: &Option<String>) -> TreeUpdate {
        let root = NodeId(0);
        let mut nodes = vec![(root, Node::new(Role::Window))];
        let (mut kids, mut seen) = (Vec::new(), Vec::new());
        let mut groups: [Vec<NodeId>; 8] = Default::default();
        for a in &ui.access {
            let id = node_id(&a.key);
            if seen.contains(&id) {
                continue;
            }
            let mut n = Node::new(a.role);
            n.set_label(a.label.clone());
            if let Some(v) = &a.value {
                n.set_value(v.clone());
            }
            let r = a.rect;
            n.set_bounds(accesskit::Rect { x0: r.x as f64, y0: r.y as f64, x1: (r.x + r.w) as f64, y1: (r.y + r.h) as f64 });
            if matches!(a.role, Role::Button | Role::MenuItem | Role::Tab) {
                n.add_action(accesskit::Action::Click);
            }
            nodes.push((id, n));
            seen.push(id);
            let prefix = a.key.split_once(':').map_or("", |k| k.0);
            match GROUPS.iter().position(|g| g.0 == prefix) {
                Some(g) => groups[g].push(id),
                None => kids.push(id),
            }
        }
        for ((prefix, role, label), members) in GROUPS.into_iter().zip(groups).filter(|g| !g.1.is_empty()) {
            let id = node_id(&format!("group:{prefix}"));
            let mut n = Node::new(role);
            n.set_label(label);
            n.set_children(members);
            nodes.push((id, n));
            kids.push(id);
        }
        nodes[0].1.set_label("Nova");
        let focus = ui.ring.clone().or(shell.focus_key()).or(selected.as_ref().map(|id| format!("strand:{id}"))).map(|k| node_id(&k));
        let focus = focus.filter(|f| seen.contains(f)).unwrap_or(root);
        nodes[0].1.set_children(kids);
        TreeUpdate { nodes, tree: Some(Tree::new(root)), tree_id: TreeId::ROOT, focus }
    }

    pub(crate) fn access_event(&mut self, e: accesskit_winit::WindowEvent) {
        match e {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                let tree = self.tree();
                self.access.update_if_active(|| tree);
                self.read_aloud = true;
            }
            accesskit_winit::WindowEvent::ActionRequested(req) if req.action == accesskit::Action::Click => {
                let Some(a) = self.ui.access.iter().find(|a| node_id(&a.key) == req.target_node) else { return };
                self.press(a.rect);
            }
            _ => {}
        }
    }

    pub(crate) fn press(&mut self, r: ui::Rect) {
        let c = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5) / self.renderer.size();
        for step in ["up".to_string(), "down".into(), format!("move:{},{}", c.x, c.y)] {
            self.script.push_front(step);
        }
    }

    pub(crate) fn ring_key(&mut self, key: &Key) -> bool {
        let bar = !self.shell.prompt_open() && self.shell.focus_key().is_some();
        if !self.shell.wants_keys() || bar {
            return false;
        }
        let back = self.ui.input.mods.shift_key();
        let Some(at) = self.ui.ring.clone() else {
            if *key == Key::Named(NamedKey::F6) {
                self.ui.ring = self.ui.tab_from(None, back).map(|a| a.key.clone());
                return self.ui.ring.is_some();
            }
            return false;
        };
        let held = self.ui.tab_stops().into_iter().find(|a| a.key == at).map(|a| (a.role, a.rect));
        let own = held.is_some_and(|h| matches!(h.0, Role::ColorWell | Role::Slider));
        match key {
            Key::Named(NamedKey::Tab) => self.ui.ring = self.ui.tab_from(Some(&at), back).map(|a| a.key.clone()),
            Key::Named(NamedKey::F6) => self.ui.ring = None,
            _ if own => return false,
            Key::Named(NamedKey::Escape) => self.ui.ring = None,
            k if *k == Key::Named(NamedKey::Enter) || *k == Key::Text(" ".into()) => {
                let Some((role, rect)) = held else { return false };
                if matches!(role, Role::TextInput | Role::SearchInput | Role::MultilineTextInput | Role::PasswordInput) {
                    self.ui.ring = None;
                }
                self.ring_press = true;
                self.press(rect);
            }
            Key::Text(_) | Key::Preedit(_) | Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                self.ui.ring = None;
                return false;
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn draw_ring(&mut self) {
        self.ui.hold_ring();
        let tab = self.ui.spare_tab || self.ui.input.keys.contains(&Key::Named(NamedKey::Tab));
        if self.ui.ring.is_none() && tab && self.shell.wants_keys() {
            let from = self.shell.focus_key().filter(|k| k == "number-field");
            self.ui.ring = self.ui.tab_from(from.as_deref(), self.ui.input.mods.shift_key()).map(|a| a.key.clone());
        }
        let Some(at) = self.ui.ring.clone() else { return };
        let stops = self.ui.tab_stops();
        let here = stops.iter().find(|a| a.key == at);
        let found = here.or_else(|| stops.iter().find(|a| Some(&a.key) == self.ring_back.as_ref())).or(stops.first()).map(|a| (a.key.clone(), a.rect, matches!(a.role, accesskit::Role::TextInput | accesskit::Role::MultilineTextInput)));
        if here.is_none() {
            self.ring_back = Some(at);
        }
        self.ui.ring = found.as_ref().map(|f| f.0.clone());
        if let Some((_, r, field)) = found {
            let (dx, dy) = if field { (self.ui.px(6.0), self.ui.px(3.0)) } else { (0.0, 0.0) };
            let r = ui::Rect::new(r.x - dx, r.y - dy, r.w + dx * 2.0, r.h + dy * 2.0);
            let radius = self.ui.corner(r);
            self.ui.focus(r, radius);
        }
    }
}
