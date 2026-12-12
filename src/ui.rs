use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::{ActivePane, AppState, TreeRow};
use crate::config::ItemKind;

pub fn draw(frame: &mut Frame, app: &AppState) {
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(frame.area());

    draw_top_bar(frame, app, outer[0]);
    draw_panes(frame, app, outer[1]);
    draw_bottom_bar(frame, outer[2]);
}

fn draw_top_bar(frame: &mut Frame, app: &AppState, area: Rect) {
    let line = if app.filter_active {
        Line::from(vec![
            Span::styled(
                " Filter: ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(&app.filter_query),
            Span::styled("█", Style::default().fg(Color::Yellow)),
        ])
    } else if !app.filter_query.is_empty() {
        Line::from(vec![
            Span::styled(" Filter: ", Style::default().fg(Color::Cyan)),
            Span::raw(&app.filter_query),
            Span::styled("  (/ + Esc to clear)", Style::default().fg(Color::DarkGray)),
        ])
    } else {
        Line::from(vec![Span::styled(
            " Finix",
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        )])
    };

    frame.render_widget(Paragraph::new(line), area);
}

fn draw_panes(frame: &mut Frame, app: &AppState, area: Rect) {
    let stack = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(area);

    draw_list_pane(frame, app, stack[0]);
    draw_status_pane(frame, app, stack[1]);
}

fn pane_border_style(active: bool) -> Style {
    if active {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    }
}

fn draw_list_pane(frame: &mut Frame, app: &AppState, area: Rect) {
    let is_active = app.active_pane == ActivePane::List;

    let items: Vec<ListItem> = app
        .visible_rows
        .iter()
        .map(|row| match *row {
            TreeRow::Group { group_idx } => {
                let group = &app.config.groups[group_idx];
                let marker = if group.expanded || !app.filter_query.trim().is_empty() {
                    "[-]"
                } else {
                    "[+]"
                };
                ListItem::new(Line::from(vec![Span::styled(
                    format!("{marker} {}", group.name),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                )]))
            }
            TreeRow::Item {
                group_idx,
                item_idx,
            } => {
                let item = &app.config.groups[group_idx].items[item_idx];
                let kind_color = match item.kind {
                    ItemKind::Alias => Color::Green,
                    ItemKind::Script => Color::Magenta,
                    ItemKind::Function => Color::Blue,
                };
                ListItem::new(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(
                        item.kind.tag(),
                        Style::default()
                            .fg(kind_color)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(" "),
                    Span::raw(&item.name),
                ]))
            }
        })
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .title(" Groups ")
                .borders(Borders::ALL)
                .border_style(pane_border_style(is_active)),
        )
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");

    let mut state = ListState::default();
    if !app.visible_rows.is_empty() {
        state.select(Some(app.selected_row));
    }

    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_status_pane(frame: &mut Frame, app: &AppState, area: Rect) {
    let is_active = app.active_pane == ActivePane::Status;
    let block = Block::default()
        .title(" Status ")
        .borders(Borders::ALL)
        .border_style(pane_border_style(is_active));

    let inner = block.inner(area);
    let inner_height = inner.height as usize;
    let total_lines = app.status_lines.len();

    let scroll_y = if inner_height > 0 && total_lines > inner_height {
        (total_lines - inner_height).min(u16::MAX as usize) as u16
    } else {
        0
    };

    let lines: Vec<Line> = app
        .status_lines
        .iter()
        .map(|l| Line::raw(l.as_str()))
        .collect();

    let paragraph = Paragraph::new(lines)
        .block(block)
        .scroll((scroll_y, 0))
        .wrap(Wrap { trim: false });

    frame.render_widget(paragraph, area);
}

fn draw_bottom_bar(frame: &mut Frame, area: Rect) {
    let bar = Paragraph::new(Line::styled(
        " j/k: move | Enter: run/toggle | a: add | g/G/D: group +/ren/del | e: edit | d: del item | c: clear | /: filter | Tab: pane | q: quit",
        Style::default().fg(Color::DarkGray),
    ));

    frame.render_widget(bar, area);
}
