mod app;
mod config;
mod editor;
mod runner;
mod ui;

use std::io;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;

use crate::app::{AppState, TreeRow};
use crate::config::{load_or_create_config, save_config, CommandItem, ExecMode, Group};
use crate::editor::{DeleteTarget, GroupCreator, GroupModalMode, ItemEditor};
use crate::runner::{run_interactive, spawn_capture, RunnerEvent};

#[derive(Debug, Clone)]
enum PendingAction {
    ConfirmRun(CommandItem),
    Delete(DeleteTarget),
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let (config, config_path) = load_or_create_config()?;
    let mut app = AppState::new(config, config_path);

    enable_raw_mode().map_err(|e| format!("Failed to enable raw mode: {e}"))?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)
        .map_err(|e| format!("Failed to enter alternate screen: {e}"))?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal =
        Terminal::new(backend).map_err(|e| format!("Failed to initialize terminal: {e}"))?;

    let (tx, mut rx) = mpsc::unbounded_channel::<RunnerEvent>();
    let mut active_editor: Option<ItemEditor> = None;
    let mut active_group_creator: Option<GroupCreator> = None;
    let mut pending_confirm: Option<PendingAction> = None;

    let result = run_app(
        &mut terminal,
        &mut app,
        &tx,
        &mut rx,
        &mut active_editor,
        &mut active_group_creator,
        &mut pending_confirm,
    )
    .await;

    disable_raw_mode().map_err(|e| format!("Failed to disable raw mode: {e}"))?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)
        .map_err(|e| format!("Failed to leave alternate screen: {e}"))?;
    terminal
        .show_cursor()
        .map_err(|e| format!("Failed to show cursor: {e}"))?;

    result
}

async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut AppState,
    tx: &mpsc::UnboundedSender<RunnerEvent>,
    rx: &mut mpsc::UnboundedReceiver<RunnerEvent>,
    active_editor: &mut Option<ItemEditor>,
    active_group_creator: &mut Option<GroupCreator>,
    pending_confirm: &mut Option<PendingAction>,
) -> Result<(), String> {
    loop {
        while let Ok(ev) = rx.try_recv() {
            match ev {
                RunnerEvent::Bytes(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    for line in text.lines() {
                        app.push_status(line.to_string());
                    }
                }
                RunnerEvent::Finished { exit_code } => {
                    let code_str = exit_code
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "-".to_string());
                    app.push_status(format!("[exit {code_str}]"));
                }
                RunnerEvent::Error(err) => {
                    app.push_status(err);
                }
            }
        }

        terminal
            .draw(|frame| {
                ui::draw(frame, app);

                if let Some(creator) = active_group_creator.as_ref() {
                    editor::draw_group_modal(frame, creator);
                } else if let Some(editor) = active_editor.as_ref() {
                    editor::draw_editor_modal(frame, editor);
                } else if let Some(action) = pending_confirm.as_ref() {
                    match action {
                        PendingAction::Delete(target) => {
                            editor::draw_delete_modal(frame, target);
                        }
                        PendingAction::ConfirmRun(item) => {
                            let target = DeleteTarget::Item {
                                group_idx: 0,
                                item_idx: 0,
                                name: format!("run: {}", item.name),
                            };
                            editor::draw_delete_modal(frame, &target);
                        }
                    }
                }
            })
            .map_err(|e| format!("Failed to draw UI: {e}"))?;

        let has_event = event::poll(Duration::from_millis(50))
            .map_err(|e| format!("Failed to poll events: {e}"))?;

        if !has_event {
            continue;
        }

        let Event::Key(key) = event::read().map_err(|e| format!("Failed to read key: {e}"))?
        else {
            continue;
        };

        if let Some(mut creator) = active_group_creator.take() {
            match creator.handle_key(key) {
                Some(Ok(group_name)) => {
                    match creator.mode {
                        GroupModalMode::Create => app.add_group(group_name),
                        GroupModalMode::Rename { group_idx } => {
                            app.rename_group(group_idx, group_name);
                        }
                    }
                    save_config(&app.config_path, &app.config)?;
                }
                Some(Err(())) => {}
                None => {
                    *active_group_creator = Some(creator);
                }
            }
            continue;
        }

        if let Some(action) = pending_confirm.take() {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => match action {
                    PendingAction::Delete(DeleteTarget::Item {
                        group_idx,
                        item_idx,
                        ..
                    }) => {
                        if let Some(group) = app.config.groups.get_mut(group_idx) {
                            if item_idx < group.items.len() {
                                group.items.remove(item_idx);
                                app.rebuild_visible_rows();
                                save_config(&app.config_path, &app.config)?;
                            }
                        }
                    }
                    PendingAction::Delete(DeleteTarget::Group { group_idx, .. }) => {
                        app.delete_group(group_idx);
                        save_config(&app.config_path, &app.config)?;
                    }
                    PendingAction::ConfirmRun(item) => {
                        execute_item(terminal, app, tx, item)?;
                    }
                },
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {}
                _ => {
                    *pending_confirm = Some(action);
                }
            }
            continue;
        }

        if let Some(editor) = active_editor.as_mut() {
            if let Some(outcome) = editor.handle_key(key) {
                match outcome {
                    Ok((target_group_idx, new_item)) => {
                        let edit_mode = editor.mode;
                        *active_editor = None;
                        apply_editor_save(app, edit_mode, target_group_idx, new_item)?;
                    }
                    Err(()) => {
                        *active_editor = None;
                    }
                }
            }
            continue;
        }

        if app.filter_active {
            app.handle_key(key);
            continue;
        }

        match key.code {
            KeyCode::Char('g') => {
                *active_group_creator = Some(GroupCreator::new_create());
            }
            KeyCode::Char('G') => {
                if let Some(group_idx) = app.current_group_index() {
                    if let Some(group) = app.config.groups.get(group_idx) {
                        *active_group_creator =
                            Some(GroupCreator::new_rename(group_idx, &group.name));
                    }
                }
            }
            KeyCode::Char('D') => {
                if let Some(group_idx) = app.current_group_index() {
                    if let Some(group) = app.config.groups.get(group_idx) {
                        *pending_confirm = Some(PendingAction::Delete(DeleteTarget::Group {
                            group_idx,
                            name: group.name.clone(),
                        }));
                    }
                }
            }
            KeyCode::Char('a') => {
                if app.config.groups.is_empty() {
                    *active_group_creator = Some(GroupCreator::new_create());
                } else {
                    let group_names: Vec<String> =
                        app.config.groups.iter().map(|g| g.name.clone()).collect();
                    let default_group = app.current_group_index().unwrap_or(0);
                    *active_editor = Some(ItemEditor::new_add(group_names, default_group));
                }
            }
            KeyCode::Char('e') => {
                if let Some(TreeRow::Item {
                    group_idx,
                    item_idx,
                }) = app.visible_rows.get(app.selected_row).copied()
                {
                    if let Some(item) = app
                        .config
                        .groups
                        .get(group_idx)
                        .and_then(|g| g.items.get(item_idx))
                    {
                        let group_names: Vec<String> =
                            app.config.groups.iter().map(|g| g.name.clone()).collect();
                        *active_editor = Some(ItemEditor::new_edit(
                            group_names,
                            group_idx,
                            item_idx,
                            item,
                        ));
                    }
                }
            }
            KeyCode::Char('d') => {
                if let Some(TreeRow::Item {
                    group_idx,
                    item_idx,
                }) = app.visible_rows.get(app.selected_row).copied()
                {
                    if let Some(item) = app
                        .config
                        .groups
                        .get(group_idx)
                        .and_then(|g| g.items.get(item_idx))
                    {
                        *pending_confirm = Some(PendingAction::Delete(DeleteTarget::Item {
                            group_idx,
                            item_idx,
                            name: item.name.clone(),
                        }));
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(TreeRow::Item {
                    group_idx,
                    item_idx,
                }) = app.visible_rows.get(app.selected_row).copied()
                {
                    if let Some(item) = app
                        .config
                        .groups
                        .get(group_idx)
                        .and_then(|g| g.items.get(item_idx))
                        .cloned()
                    {
                        if item.confirm {
                            *pending_confirm = Some(PendingAction::ConfirmRun(item));
                        } else {
                            execute_item(terminal, app, tx, item)?;
                        }
                    }
                } else {
                    app.handle_key(key);
                }
            }
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.should_quit = true;
            }
            _ => {
                app.handle_key(key);
            }
        }

        if app.should_quit {
            break;
        }
    }

    Ok(())
}

fn apply_editor_save(
    app: &mut AppState,
    edit_mode: editor::EditorMode,
    target_group_idx: usize,
    new_item: CommandItem,
) -> Result<(), String> {
    if app.config.groups.is_empty() {
        app.config.groups.push(Group {
            name: "General".to_string(),
            expanded: true,
            items: Vec::new(),
        });
    }

    let safe_group_idx = target_group_idx.min(app.config.groups.len() - 1);

    match edit_mode {
        editor::EditorMode::Add => {
            app.config.groups[safe_group_idx].expanded = true;
            app.config.groups[safe_group_idx].items.push(new_item);
        }
        editor::EditorMode::Edit {
            group_idx: old_g,
            item_idx: old_i,
        } => {
            if old_g == safe_group_idx {
                if let Some(slot) = app
                    .config
                    .groups
                    .get_mut(old_g)
                    .and_then(|g| g.items.get_mut(old_i))
                {
                    *slot = new_item;
                }
            } else if let Some(removed) = app.config.groups.get_mut(old_g).and_then(|g| {
                if old_i < g.items.len() {
                    Some(g.items.remove(old_i))
                } else {
                    None
                }
            }) {
                let _ = removed;
                app.config.groups[safe_group_idx].expanded = true;
                app.config.groups[safe_group_idx].items.push(new_item);
            }
        }
    }

    app.rebuild_visible_rows();
    save_config(&app.config_path, &app.config)
}

fn execute_item(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut AppState,
    tx: &mpsc::UnboundedSender<RunnerEvent>,
    item: CommandItem,
) -> Result<(), String> {
    match item.mode {
        ExecMode::Capture => {
            spawn_capture(item, tx.clone());
        }
        ExecMode::Interactive => {
            let code = run_interactive(terminal, &item)?;
            let code_str = code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "-".to_string());
            app.push_status(format!("[exit {code_str}]"));
        }
    }

    Ok(())
}