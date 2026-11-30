use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use directories::ProjectDirs;
use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
  pub script_path: Option<PathBuf>,
  pub last_script_dir: Option<PathBuf>,
  pub auto_reload: bool,
  pub close_to_tray: bool,
  pub start_minimized: bool,
  pub launch_at_login: bool,
  pub theme: String,
  pub frosted_glass: bool,
  pub glass_opacity: u8,
  pub custom_input_labels: BTreeMap<u8, String>,
  pub custom_kvm_labels: BTreeMap<u8, String>,
}

impl Default for Preferences {
  fn default() -> Self {
    Self {
      script_path: detect_default_script(),
      last_script_dir: None,
      auto_reload: true,
      close_to_tray: true,
      start_minimized: false,
      launch_at_login: false,
      theme: super::theme::DEFAULT_THEME.to_string(),
      frosted_glass: true,
      glass_opacity: 90,
      custom_input_labels: BTreeMap::new(),
      custom_kvm_labels: BTreeMap::new(),
    }
  }
}

pub fn config_dir() -> PathBuf {
  ProjectDirs::from("com", "kdar", env!("CARGO_CRATE_NAME"))
    .map(|d| d.config_dir().to_path_buf())
    .unwrap_or_else(|| PathBuf::from("."))
}

pub fn preferences_path() -> PathBuf {
  config_dir().join("preferences.json")
}

fn detect_default_script() -> Option<PathBuf> {
  let config_dir = config_dir();
  for candidate in ["config.lua", "config.js"] {
    let path = config_dir.join(candidate);
    if path.is_file() {
      return Some(path);
    }
  }
  if let Ok(cwd) = std::env::current_dir() {
    for candidate in ["config.lua", "config.js"] {
      let path = cwd.join(candidate);
      if path.is_file() {
        return Some(path);
      }
    }
  }
  None
}

impl Preferences {
  pub fn load() -> Self {
    Self::load_from(&preferences_path())
  }

  pub fn load_from(path: &Path) -> Self {
    let Ok(raw) = std::fs::read_to_string(path) else {
      return Self::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
  }

  pub fn save(&self) -> Result<(), String> {
    self.save_to(&preferences_path())
  }

  pub fn save_to(&self, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
      std::fs::create_dir_all(parent)
        .map_err(|e| format!("could not create config directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(self)
      .map_err(|e| format!("could not serialize preferences: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("could not save preferences: {e}"))
  }
}

pub fn apply_launch_at_login(enabled: bool) -> Result<(), String> {
  let exe = std::env::current_exe().map_err(|e| format!("could not find executable: {e}"))?;
  let exe_str = exe
    .to_str()
    .ok_or_else(|| "executable path is not valid UTF-8".to_string())?;
  let mut builder = auto_launch::AutoLaunchBuilder::new();
  builder
    .set_app_name(env!("CARGO_CRATE_NAME"))
    .set_app_path(exe_str)
    .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
  let autolaunch = builder
    .build()
    .map_err(|e| format!("could not configure auto-launch: {e}"))?;
  if enabled {
    autolaunch
      .enable()
      .map_err(|e| format!("could not enable launch at login: {e}"))
  } else {
    let _ = autolaunch.disable();
    Ok(())
  }
}

#[cfg(test)]
mod tests;
