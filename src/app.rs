use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::config::{Config, Group};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePane {
    List,
    Status,
}

impl ActivePane {
    pub fn next(self) -> Self {
        match self {
            ActivePane::List => ActivePane::Status,
            ActivePane::Status => ActivePane::List,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeRow {
    Group { group_idx: usize },
    Item { group_idx: usize, item_idx: usize },
}

pub struct AppState {
    pub config: Config,
    pub config_path: PathBuf,
    pub active_pane: ActivePane,
    pub visible_rows: Vec<TreeRow>,
    pub selected_row: usize,
    pub filter_active: bool,
    pub filter_query: String,
    pub status_lines: Vec<String>,
    pub should_quit: bool,
}

impl AppState {
    pub fn new(config: Config, config_path: PathBuf) -> Self {
        let mut state = Self {
            config,
            config_path,
            active_pane: ActivePane::List,
            visible_rows: Vec::new(),
            selected_row: 0,
            filter_active: false,
            filter_query: String::new(),
            status_lines: Vec::new(),
            should_quit: false,
        };
        state.rebuild_visible_rows();
        state
    }

    pub fn push_status(&mut self, line: String) {
        self.status_lines.push(line);
    }

    pub fn clear_status(&mut self) {
        self.status_lines.clear();
    }

    pub fn current_group_index(&self) -> Option<usize> {
        match self.visible_rows.get(self.selected_row).copied()? {
            TreeRow::Group { group_idx } | TreeRow::Item { group_idx, .. } => Some(group_idx),
        }
    }

    pub fn add_group(&mut self, name: String) {
        self.config.groups.push(Group {
            name,
            expanded: true,
            items: Vec::new(),
        });
        self.rebuild_visible_rows();
        if let Some(pos) = self.visible_rows.iter().position(|r| {
            matches!(
                r,
                TreeRow::Group { group_idx } if *group_idx == self.config.groups.len() - 1
            )
        }) {
            self.selected_row = pos;
        }
    }

    pub fn rename_group(&mut self, group_idx: usize, new_name: String) {
        if let Some(group) = self.config.groups.get_mut(group_idx) {
            group.name = new_name;
            self.rebuild_visible_rows();
        }
    }

    pub fn delete_group(&mut self, group_idx: usize) {
        if group_idx < self.config.groups.len() {
            self.config.groups.remove(group_idx);
            self.rebuild_visible_rows();
        }
    }

    pub fn rebuild_visible_rows(&mut self) {
        let query = self.filter_query.trim().to_lowercase();
        let has_filter = !query.is_empty();
        let mut rows = Vec::new();

        for (g_idx, group) in self.config.groups.iter().enumerate() {
            let matching_items: Vec<usize> = group
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| {
                    if !has_filter {
                        return true;
                    }
                    item.name.to_lowercase().contains(&query)
                        || item.description.to_lowercase().contains(&query)
                        || item.code.to_lowercase().contains(&query)
                        || group.name.to_lowercase().contains(&query)
                })
                .map(|(i_idx, _)| i_idx)
                .collect();

            let group_matches = has_filter && group.name.to_lowercase().contains(&query);

            if has_filter && matching_items.is_empty() && !group_matches {
                continue;
            }

            rows.push(TreeRow::Group { group_idx: g_idx });

            if group.expanded || has_filter {
                for i_idx in matching_items {
                    rows.push(TreeRow::Item {
                        group_idx: g_idx,
                        item_idx: i_idx,
                    });
                }
            }
        }

        self.visible_rows = rows;
        if self.visible_rows.is_empty() {
            self.selected_row = 0;
        } else if self.selected_row >= self.visible_rows.len() {
            self.selected_row = self.visible_rows.len() - 1;
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if self.filter_active {
            self.handle_filter_key(key);
            return;
        }

        match key.code {
            KeyCode::Char('q') => {
                self.should_quit = true;
            }
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true;
            }
            KeyCode::Char('c') => {
                self.clear_status();
            }
            KeyCode::Tab => {
                self.active_pane = self.active_pane.next();
            }
            KeyCode::Char('/') => {
                self.filter_active = true;
            }
            KeyCode::Char('j') | KeyCode::Down => {
                self.move_down();
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.move_up();
            }
            KeyCode::Char(' ') | KeyCode::Enter => {
                self.activate_selection();
            }
            KeyCode::Left | KeyCode::Char('h') => {
                self.set_current_group_expanded(false);
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.set_current_group_expanded(true);
            }
            _ => {}
        }
    }

    fn handle_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.filter_query.clear();
                self.filter_active = false;
                self.rebuild_visible_rows();
            }
            KeyCode::Enter => {
                self.filter_active = false;
                self.rebuild_visible_rows();
            }
            KeyCode::Backspace => {
                self.filter_query.pop();
                self.rebuild_visible_rows();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filter_query.push(c);
                self.rebuild_visible_rows();
            }
            _ => {}
        }
    }

    fn move_down(&mut self) {
        if !self.visible_rows.is_empty() && self.selected_row + 1 < self.visible_rows.len() {
            self.selected_row += 1;
        }
    }

    fn move_up(&mut self) {
        self.selected_row = self.selected_row.saturating_sub(1);
    }

    fn activate_selection(&mut self) {
        let Some(TreeRow::Group { group_idx }) = self.visible_rows.get(self.selected_row).copied()
        else {
            return;
        };

        if let Some(group) = self.config.groups.get_mut(group_idx) {
            group.expanded = !group.expanded;
            self.rebuild_visible_rows();
        }
    }

    fn set_current_group_expanded(&mut self, expanded: bool) {
        let Some(group_idx) = self.current_group_index() else {
            return;
        };

        if let Some(group) = self.config.groups.get_mut(group_idx) {
            if group.expanded != expanded {
                group.expanded = expanded;
                self.rebuild_visible_rows();
            }
        }
    }
}