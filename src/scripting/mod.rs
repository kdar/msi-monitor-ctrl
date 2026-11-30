use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;

use crate::errors::StdError;
use crate::mouse_hotkeys::MouseSink;
use crate::state::AppState;
use crate::state::ScriptEvent;

mod host;
mod javascript;
mod lua;

pub(crate) type Callback<Args> = Arc<dyn Fn(Args) -> Result<(), String> + Send + Sync>;
type Output = Arc<dyn Fn(String, bool) + Send + Sync>;

#[derive(Clone)]
struct ExitRequest(Arc<AtomicI64>);

impl Default for ExitRequest {
  fn default() -> Self {
    Self(Arc::new(AtomicI64::new(i64::MIN)))
  }
}

impl ExitRequest {
  fn request(&self, code: i32) {
    let _ = self.0.compare_exchange(
      i64::MIN,
      i64::from(code),
      Ordering::Relaxed,
      Ordering::Relaxed,
    );
  }

  fn code(&self) -> Option<i32> {
    i32::try_from(self.0.load(Ordering::Relaxed)).ok()
  }

  fn run<E>(&self, run: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
    if self.code().is_some() {
      return Ok(());
    }
    let result = run();
    if self.code().is_some() {
      Ok(())
    } else {
      result
    }
  }
}

pub(crate) enum Script {
  Lua(lua::Script),
  JavaScript(javascript::Script),
}

impl Script {
  pub(crate) fn load_desktop(
    path: &Path,
    state: &AppState,
    mouse_sink: &MouseSink,
    output: Output,
  ) -> Result<Self, LoadError> {
    if is_javascript(path) {
      javascript::Script::load(path, state, mouse_sink, Some(output)).map(Self::JavaScript)
    } else {
      lua::Script::load_desktop(path, state, mouse_sink, output).map(Self::Lua)
    }
  }

  pub(crate) fn run_loop_requested(&self) -> bool {
    match self {
      Self::Lua(script) => script.run_loop_requested(),
      Self::JavaScript(script) => script.run_loop_requested(),
    }
  }

  pub(crate) fn exit_code(&self) -> Option<i32> {
    match self {
      Self::Lua(script) => script.exit_code(),
      Self::JavaScript(script) => script.exit_code(),
    }
  }

  pub(crate) fn dispatch_event(&self, event: &ScriptEvent) -> Result<(), String> {
    match self {
      Self::Lua(script) => script.dispatch_event(event),
      Self::JavaScript(script) => script.dispatch_event(event),
    }
  }

  pub(crate) fn shutdown(&self) -> Result<(), String> {
    match self {
      Self::Lua(script) => script.shutdown(),
      Self::JavaScript(script) => script.shutdown(),
    }
  }
}

fn is_javascript(path: &Path) -> bool {
  path
    .extension()
    .is_some_and(|ext| ext.eq_ignore_ascii_case("js") || ext.eq_ignore_ascii_case("mjs"))
}

pub(crate) fn load_cli(
  cmd: &str,
  state: &AppState,
  mouse_sink: &MouseSink,
) -> Result<Script, Box<StdError>> {
  let path = Path::new(cmd);
  if is_javascript(path) && path.is_file() {
    javascript::Script::load(path, state, mouse_sink, None)
      .map(Script::JavaScript)
      .map_err(|error| error.message.into())
  } else {
    lua::Script::load_cli(cmd, state, mouse_sink).map(Script::Lua)
  }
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
