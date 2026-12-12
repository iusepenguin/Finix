use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;
use tui_textarea::TextArea;

use crate::config::{CommandItem, ExecMode, ItemKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Add,
    Edit { group_idx: usize, item_idx: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorField {
    Group,
    Name,
    Description,
    Kind,
    Mode,
    Confirm,
    Code,
}

impl EditorField {
    pub fn next(self) -> Self {
        match self {
            Self::Group => Self::Name,
            Self::Name => Self::Description,
            Self::Description => Self::Kind,
            Self::Kind => Self::Mode,
            Self::Mode => Self::Confirm,
            Self::Confirm => Self::Code,
            Self::Code => Self::Group,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Group => Self::Code,
            Self::Name => Self::Group,
            Self::Description => Self::Name,
            Self::Kind => Self::Description,
            Self::Mode => Self::Kind,
            Self::Confirm => Self::Mode,
            Self::Code => Self::Confirm,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupModalMode {
    Create,
    Rename { group_idx: usize },
}

pub struct GroupCreator {
    pub mode: GroupModalMode,
    pub area: TextArea<'static>,
    pub error_msg: Option<String>,
}

impl GroupCreator {
    pub fn new_create() -> Self {
        let mut area = TextArea::default();
        area.set_block(
            Block::default()
                .title(" Group name ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan)),
        );
        area.set_cursor_line_style(Style::default().add_modifier(Modifier::UNDERLINED));
        Self {
            mode: GroupModalMode::Create,
            area,
            error_msg: None,
        }
    }

    pub fn new_rename(group_idx: usize, current_name: &str) -> Self {
        let mut area = TextArea::from([current_name.to_string()]);
        area.set_block(
            Block::default()
                .title(" Group name ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan)),
        );
        area.set_cursor_line_style(Style::default().add_modifier(Modifier::UNDERLINED));
        Self {
            mode: GroupModalMode::Rename { group_idx },
            area,
            error_msg: None,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Result<String, ()>> {
        match key.code {
            KeyCode::Esc => Some(Err(())),
            KeyCode::Enter => {
                let name = self.area.lines().join(" ").trim().to_string();
                if name.is_empty() {
                    self.error_msg = Some("Group name cannot be empty.".to_string());
                    None
                } else {
                    Some(Ok(name))
                }
            }
            _ => {
                self.area.input(key);
                None
            }
        }
    }
}

pub fn draw_group_modal(frame: &mut Frame, creator: &GroupCreator) {
    let area = centered_rect(54, 24, frame.area());
    frame.render_widget(Clear, area);

    let title = match creator.mode {
        GroupModalMode::Create => " New group ",
        GroupModalMode::Rename { .. } => " Rename group ",
    };

    let outer = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));

    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(2)])
        .split(inner);

    frame.render_widget(&creator.area, rows[0]);

    let footer = if let Some(err) = &creator.error_msg {
        Line::styled(err.as_str(), Style::default().fg(Color::Red))
    } else {
        Line::styled("Enter: save | Esc: cancel", Style::default().fg(Color::DarkGray))
    };
    frame.render_widget(Paragraph::new(footer), rows[1]);
}

pub struct ItemEditor {
    pub mode: EditorMode,
    pub active_field: EditorField,
    pub group_names: Vec<String>,
    pub selected_group_idx: usize,
    pub name_area: TextArea<'static>,
    pub desc_area: TextArea<'static>,
    pub kind: ItemKind,
    pub exec_mode: ExecMode,
    pub confirm: bool,
    pub code_area: TextArea<'static>,
    pub error_msg: Option<String>,
}

impl ItemEditor {
    fn single_line_area(initial: &str, title: &str, focused: bool) -> TextArea<'static> {
        let mut area = TextArea::from(initial.lines());
        area.set_block(
            Block::default()
                .title(format!(" {title} "))
                .borders(Borders::ALL)
                .border_style(field_border(focused)),
        );
        if focused {
            area.set_cursor_line_style(Style::default().add_modifier(Modifier::UNDERLINED));
        } else {
            area.set_cursor_line_style(Style::default());
        }
        area
    }

    fn code_text_area(initial: &str, focused: bool) -> TextArea<'static> {
        let lines: Vec<String> = if initial.is_empty() {
            vec![String::new()]
        } else {
            initial.lines().map(ToString::to_string).collect()
        };
        let mut area = TextArea::from(lines);
        area.set_line_number_style(Style::default().fg(Color::DarkGray));
        area.set_block(
            Block::default()
                .title(" Code ")
                .borders(Borders::ALL)
                .border_style(field_border(focused)),
        );
        if focused {
            area.set_cursor_line_style(Style::default().add_modifier(Modifier::UNDERLINED));
        } else {
            area.set_cursor_line_style(Style::default());
        }
        area
    }

    pub fn new_add(group_names: Vec<String>, default_group_idx: usize) -> Self {
        let groups = if group_names.is_empty() {
            vec!["General".to_string()]
        } else {
            group_names
        };
        let idx = default_group_idx.min(groups.len().saturating_sub(1));

        let mut editor = Self {
            mode: EditorMode::Add,
            active_field: EditorField::Name,
            group_names: groups,
            selected_group_idx: idx,
            name_area: TextArea::default(),
            desc_area: TextArea::default(),
            kind: ItemKind::Script,
            exec_mode: ExecMode::Capture,
            confirm: false,
            code_area: TextArea::default(),
            error_msg: None,
        };
        editor.refresh_styles();
        editor
    }

    pub fn new_edit(
        group_names: Vec<String>,
        group_idx: usize,
        item_idx: usize,
        item: &CommandItem,
    ) -> Self {
        let groups = if group_names.is_empty() {
            vec!["General".to_string()]
        } else {
            group_names
        };
        let safe_group_idx = group_idx.min(groups.len().saturating_sub(1));

        let mut editor = Self {
            mode: EditorMode::Edit {
                group_idx,
                item_idx,
            },
            active_field: EditorField::Name,
            group_names: groups,
            selected_group_idx: safe_group_idx,
            name_area: TextArea::from(item.name.lines()),
            desc_area: TextArea::from(item.description.lines()),
            kind: item.kind,
            exec_mode: item.mode,
            confirm: item.confirm,
            code_area: TextArea::from(
                item.code
                    .lines()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>(),
            ),
            error_msg: None,
        };
        editor.refresh_styles();
        editor
    }

    fn refresh_styles(&mut self) {
        let name_val = self.name_area.lines().join("\n");
        let desc_val = self.desc_area.lines().join("\n");
        let code_val = self.code_area.lines().join("\n");

        self.name_area =
            Self::single_line_area(&name_val, "Name", self.active_field == EditorField::Name);
        self.desc_area = Self::single_line_area(
            &desc_val,
            "Description",
            self.active_field == EditorField::Description,
        );
        self.code_area = Self::code_text_area(&code_val, self.active_field == EditorField::Code);
    }

    fn cycle_kind(&mut self) {
        self.kind = match self.kind {
            ItemKind::Alias => ItemKind::Script,
            ItemKind::Script => ItemKind::Function,
            ItemKind::Function => ItemKind::Alias,
        };
    }

    fn cycle_mode(&mut self) {
        self.exec_mode = match self.exec_mode {
            ExecMode::Capture => ExecMode::Interactive,
            ExecMode::Interactive => ExecMode::Capture,
        };
    }

    fn cycle_group(&mut self, forward: bool) {
        if self.group_names.is_empty() {
            return;
        }
        let len = self.group_names.len();
        if forward {
            self.selected_group_idx = (self.selected_group_idx + 1) % len;
        } else {
            self.selected_group_idx = (self.selected_group_idx + len - 1) % len;
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Result<(usize, CommandItem), ()>> {
        if key.code == KeyCode::Esc {
            return Some(Err(()));
        }

        if key.code == KeyCode::Char('s') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Some(self.build_item());
        }

        if key.code == KeyCode::Tab {
            self.active_field = self.active_field.next();
            self.refresh_styles();
            return None;
        }

        if key.code == KeyCode::BackTab {
            self.active_field = self.active_field.prev();
            self.refresh_styles();
            return None;
        }

        match self.active_field {
            EditorField::Group => match key.code {
                KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => self.cycle_group(true),
                KeyCode::Left | KeyCode::Char('h') => self.cycle_group(false),
                _ => {}
            },
            EditorField::Kind => match key.code {
                KeyCode::Right | KeyCode::Left | KeyCode::Char(' ') | KeyCode::Enter => {
                    self.cycle_kind();
                }
                _ => {}
            },
            EditorField::Mode => match key.code {
                KeyCode::Right | KeyCode::Left | KeyCode::Char(' ') | KeyCode::Enter => {
                    self.cycle_mode();
                }
                _ => {}
            },
            EditorField::Confirm => match key.code {
                KeyCode::Right | KeyCode::Left | KeyCode::Char(' ') | KeyCode::Enter => {
                    self.confirm = !self.confirm;
                }
                _ => {}
            },
            EditorField::Name => {
                if key.code == KeyCode::Enter {
                    self.active_field = self.active_field.next();
                    self.refresh_styles();
                } else {
                    self.name_area.input(key);
                }
            }
            EditorField::Description => {
                if key.code == KeyCode::Enter {
                    self.active_field = self.active_field.next();
                    self.refresh_styles();
                } else {
                    self.desc_area.input(key);
                }
            }
            EditorField::Code => {
                self.code_area.input(key);
            }
        }

        None
    }

    fn build_item(&mut self) -> Result<(usize, CommandItem), ()> {
        let name = self.name_area.lines().join(" ").trim().to_string();
        if name.is_empty() {
            self.error_msg = Some("Name cannot be empty.".to_string());
            return Err(());
        }

        let code = self.code_area.lines().join("\n");
        if code.trim().is_empty() {
            self.error_msg = Some("Code cannot be empty.".to_string());
            return Err(());
        }

        let description = self.desc_area.lines().join(" ").trim().to_string();

        Ok((
            self.selected_group_idx,
            CommandItem {
                name,
                description,
                kind: self.kind,
                mode: self.exec_mode,
                confirm: self.confirm,
                code,
            },
        ))
    }
}

fn field_border(focused: bool) -> Style {
    if focused {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    }
}

pub fn draw_editor_modal(frame: &mut Frame, editor: &ItemEditor) {
    let area = centered_rect(78, 82, frame.area());
    frame.render_widget(Clear, area);

    let title = match editor.mode {
        EditorMode::Add => " New item ",
        EditorMode::Edit { .. } => " Edit item ",
    };

    let outer_block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));

    let inner = outer_block.inner(area);
    frame.render_widget(outer_block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(2),
        ])
        .split(inner);

    let current_group = editor
        .group_names
        .get(editor.selected_group_idx)
        .map(String::as_str)
        .unwrap_or("General");

    let group_widget = Paragraph::new(Line::from(vec![
        Span::styled(
            format!("◀  {current_group}  ▶"),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("   (h/l or ←/→)", Style::default().fg(Color::DarkGray)),
    ]))
    .block(
        Block::default()
            .title(" Group ")
            .borders(Borders::ALL)
            .border_style(field_border(editor.active_field == EditorField::Group)),
    );
    frame.render_widget(group_widget, rows[0]);

    frame.render_widget(&editor.name_area, rows[1]);
    frame.render_widget(&editor.desc_area, rows[2]);

    let meta_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(34),
            Constraint::Percentage(33),
            Constraint::Percentage(33),
        ])
        .split(rows[3]);

    let kind_widget = Paragraph::new(format!("{} {}", editor.kind.tag(), editor.kind.label())).block(
        Block::default()
            .title(" Type [Space] ")
            .borders(Borders::ALL)
            .border_style(field_border(editor.active_field == EditorField::Kind)),
    );
    let mode_widget = Paragraph::new(editor.exec_mode.label()).block(
        Block::default()
            .title(" Mode [Space] ")
            .borders(Borders::ALL)
            .border_style(field_border(editor.active_field == EditorField::Mode)),
    );
    let confirm_widget =
        Paragraph::new(if editor.confirm { "yes" } else { "no" }).block(
            Block::default()
                .title(" Confirm [Space] ")
                .borders(Borders::ALL)
                .border_style(field_border(editor.active_field == EditorField::Confirm)),
        );

    frame.render_widget(kind_widget, meta_cols[0]);
    frame.render_widget(mode_widget, meta_cols[1]);
    frame.render_widget(confirm_widget, meta_cols[2]);

    frame.render_widget(&editor.code_area, rows[4]);

    let footer_line = if let Some(err) = &editor.error_msg {
        Line::from(Span::styled(
            err.as_str(),
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        ))
    } else {
        Line::from(Span::styled(
            "Tab/Shift+Tab: field | Ctrl+S: save | Esc: cancel",
            Style::default().fg(Color::DarkGray),
        ))
    };
    frame.render_widget(Paragraph::new(footer_line), rows[5]);
}

#[derive(Debug, Clone)]
pub enum DeleteTarget {
    Item {
        group_idx: usize,
        item_idx: usize,
        name: String,
    },
    Group {
        group_idx: usize,
        name: String,
    },
}

pub fn draw_delete_modal(frame: &mut Frame, target: &DeleteTarget) {
    let area = centered_rect(54, 24, frame.area());
    frame.render_widget(Clear, area);

    let name = match target {
        DeleteTarget::Item { name, .. } | DeleteTarget::Group { name, .. } => name.as_str(),
    };

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::raw("Delete \""),
            Span::styled(
                name,
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("\"? "),
            Span::styled("[y/n]", Style::default().fg(Color::DarkGray)),
        ]),
    ];

    let modal = Paragraph::new(text).block(
        Block::default()
            .title(" Confirm ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Red)),
    );

    frame.render_widget(modal, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}