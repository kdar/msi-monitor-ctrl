use std::path::Path;
use std::sync::Arc;

use crate::errors::StdError;
use crate::mouse_hotkeys::MouseSink;
use crate::state::AppState;

mod lua;

pub(crate) type Callback<Args> = Arc<dyn Fn(Args) -> Result<(), String> + Send + Sync>;
type Output = Arc<dyn Fn(String, bool) + Send + Sync>;

pub(crate) enum Script {
  Lua { _script: lua::Script },
}

impl Script {
  pub(crate) fn load_desktop(
    path: &Path,
    state: &AppState,
    mouse_sink: &MouseSink,
    output: Output,
  ) -> Result<Self, LoadError> {
    lua::Script::load_desktop(path, state, mouse_sink, output).map(|script| {
      Self::Lua {
        _script: script,
      }
    })
  }
}

pub(crate) fn load_cli(
  cmd: &str,
  state: &AppState,
  mouse_sink: &MouseSink,
) -> Result<lua::Script, Box<StdError>> {
  lua::Script::load_cli(cmd, state, mouse_sink)
}

pub(crate) struct LoadError {
  pub message: String,
  pub log_message: Option<String>,
}

impl LoadError {
  fn reported(message: String) -> Self {
    Self {
      log_message: Some(message.clone()),
      message,
    }
  }
}
