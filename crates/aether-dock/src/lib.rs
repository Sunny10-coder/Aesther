use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockItem {
    pub name: String,
    pub target: String,
    pub pinned: bool,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dock {
    pub edge: Edge,
    pub auto_hide: bool,
    pub items: Vec<DockItem>,
}

impl Default for Dock {
    fn default() -> Self {
        Self { edge: Edge::Bottom, auto_hide: false, items: Vec::new() }
    }
}

impl Dock {
    pub fn pin(&mut self, name: String, target: String) {
        if !self.items.iter().any(|item| item.target == target) {
            self.items.push(DockItem { name, target, pinned: true, running: false });
        }
    }

    pub fn reorder(&mut self, from: usize, to: usize) {
        if from < self.items.len() && to < self.items.len() {
            let item = self.items.remove(from);
            self.items.insert(to, item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_deduplicates_targets() {
        let mut dock = Dock::default();
        dock.pin("Editor".into(), "editor.exe".into());
        dock.pin("Editor again".into(), "editor.exe".into());
        assert_eq!(dock.items.len(), 1);
    }

    #[test]
    fn reorder_moves_item() {
        let mut dock = Dock::default();
        dock.pin("One".into(), "one.exe".into());
        dock.pin("Two".into(), "two.exe".into());
        dock.reorder(0, 1);
        assert_eq!(dock.items[1].name, "One");
    }
}
