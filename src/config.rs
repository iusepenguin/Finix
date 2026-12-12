use std::fs;
use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Config {
    #[serde(default)]
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    #[serde(default = "default_expanded")]
    pub expanded: bool,
    #[serde(default)]
    pub items: Vec<CommandItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandItem {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub kind: ItemKind,
    #[serde(default)]
    pub mode: ExecMode,
    #[serde(default)]
    pub confirm: bool,
    pub code: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    #[default]
    Alias,
    Script,
    Function,
}

impl ItemKind {
    pub fn tag(self) -> &'static str {
        match self {
            ItemKind::Alias => "[A]",
            ItemKind::Script => "[S]",
            ItemKind::Function => "[F]",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ItemKind::Alias => "alias",
            ItemKind::Script => "script",
            ItemKind::Function => "function",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ExecMode {
    #[default]
    Capture,
    Interactive,
}

impl ExecMode {
    pub fn label(self) -> &'static str {
        match self {
            ExecMode::Capture => "capture",
            ExecMode::Interactive => "interactive",
        }
    }
}

fn default_expanded() -> bool {
    true
}

pub fn config_path() -> Result<PathBuf, String> {
    let proj_dirs = ProjectDirs::from("", "", "finix")
        .ok_or_else(|| "Failed to resolve configuration directory.".to_string())?;
    Ok(proj_dirs.config_dir().join("config.toml"))
}

pub fn load_or_create_config() -> Result<(Config, PathBuf), String> {
    let path = config_path()?;

    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {e}"))?;
        }

        let empty = Config::default();
        save_config(&path, &empty)?;
        return Ok((empty, path));
    }

    let content = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;

    let config: Config = toml::from_str(&content)
        .map_err(|e| format!("Failed to parse TOML in {}: {e}", path.display()))?;

    Ok((config, path))
}

pub fn save_config(path: &PathBuf, config: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }

    let serialized = toml::to_string_pretty(config)
        .map_err(|e| format!("Failed to serialize TOML config: {e}"))?;

    fs::write(path, serialized)
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;

    Ok(())
}