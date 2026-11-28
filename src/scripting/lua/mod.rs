use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use mlua::Function;
use mlua::IntoLuaMulti;
use mlua::Lua;
use mlua::Table;

use super::Callback;
use super::ExitRequest;
use super::LoadError;
use super::Output;
use crate::errors::StdError;
use crate::mouse_hotkeys::MouseSink;
use crate::state::AppState;

mod api;
mod device;

type PrintSink = Arc<dyn Fn(String) + Send + Sync>;

pub(crate) struct Script {
  lua: Lua,
  run_loop: Arc<AtomicBool>,
  exit: ExitRequest,
}

impl Script {
  fn new(state: &AppState, mouse_sink: &MouseSink, print: Option<PrintSink>) -> mlua::Result<Self> {
    let lua = Lua::new();
    let run_loop = Arc::new(AtomicBool::new(false));
    let exit = ExitRequest::default();
    api::register(
      &lua,
      state.clone(),
      Arc::clone(mouse_sink),
      print,
      Arc::clone(&run_loop),
      exit.clone(),
    )?;
    Ok(Self {
      lua,
      run_loop,
      exit,
    })
  }

  pub(crate) fn load_cli(
    cmd: &str,
    state: &AppState,
    mouse_sink: &MouseSink,
  ) -> Result<Self, Box<StdError>> {
    let script = Self::new(state, mouse_sink, None)?;
    let path = Path::new(cmd);
    if path.is_file() {
      let source = std::fs::read_to_string(path)
        .map_err(|err| mlua::Error::RuntimeError(format!("could not read '{cmd}': {err}")))?;
      script
        .exit
        .run(|| script.lua.load(&source).set_name(cmd).exec())?;
    } else {
      script.exit.run(|| script.lua.load(cmd).exec())?;
    }
    Ok(script)
  }

  pub(crate) fn run_loop_requested(&self) -> bool {
    self.run_loop.load(Ordering::Relaxed)
  }

  pub(super) fn exit_code(&self) -> Option<i32> {
    self.exit.code()
  }

  pub(crate) fn load_desktop(
    path: &Path,
    state: &AppState,
    mouse_sink: &MouseSink,
    output: Output,
  ) -> Result<Self, LoadError> {
    let source = std::fs::read_to_string(path)
      .map_err(|err| LoadError::reported(format!("Could not read {}: {err}", path.display())))?;
    let last_error = Arc::new(Mutex::new(None));
    let print: PrintSink = Arc::new({
      let last_error = Arc::clone(&last_error);
      let output = Arc::clone(&output);
      move |message| {
        let is_error = message.starts_with("[msgbox:error]") || message.starts_with("ERROR:");
        if is_error {
          *last_error.lock().unwrap() = Some(message.clone());
        }
        output(message, is_error);
      }
    });
    let script = Self::new(state, mouse_sink, Some(print))
      .map_err(|err| LoadError::reported(format!("Failed to initialize Lua API: {err}")))?;

    let exited = intercept_exit(&script.lua, output);
    script
      .exit
      .run(|| {
        script
          .lua
          .load(&source)
          .set_name(path.to_string_lossy())
          .exec()
      })
      .map_err(|err| {
        LoadError {
          message: err.to_string(),
          log_message: Some(format!("Script error: {err}")),
        }
      })?;

    if script.exit_code().is_none() && exited.load(Ordering::Relaxed) {
      return Err(LoadError {
        message: last_error
          .lock()
          .unwrap()
          .take()
          .unwrap_or_else(|| "Script called os.exit() during startup".into()),
        log_message: None,
      });
    }
    Ok(script)
  }
}

fn intercept_exit(lua: &Lua, output: Output) -> Arc<AtomicBool> {
  let exited = Arc::new(AtomicBool::new(false));
  let flag = Arc::clone(&exited);
  // Returning normally avoids re-entering Lua error handlers that call os.exit().
  if let Ok(os) = lua.globals().get::<Table>("os")
    && let Ok(safe_exit) = lua.create_function(move |_, code: Option<i32>| {
      flag.store(true, Ordering::Relaxed);
      output(
        format!(
          "Script called os.exit({}) (intercepted in GUI mode)",
          code.unwrap_or(0)
        ),
        true,
      );
      Ok(())
    })
  {
    let _ = os.set("exit", safe_exit);
  }
  exited
}

fn callback<Args: IntoLuaMulti + 'static>(
  function: Function,
  exit: &ExitRequest,
) -> Callback<Args> {
  let exit = exit.clone();
  Arc::new(move |args| exit.run(|| function.call::<()>(args).map_err(|err| err.to_string())))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn host_callbacks_forward_lua_arguments_and_errors() {
    let lua = Lua::new();
    let function: Function = lua
      .load(
        r#"
      return function(status, vendor, product)
        assert(status == "connected" and vendor == 0x1462 and product == 0x3fa4, "unexpected event")
      end
    "#,
      )
      .eval()
      .unwrap();
    let hotplug = callback(function, &ExitRequest::default());
    hotplug(("connected", 0x1462u16, 0x3fa4u16)).unwrap();
    assert!(
      hotplug(("disconnected", 0x1462, 0x3fa4))
        .unwrap_err()
        .contains("unexpected event")
    );
  }

  #[test]
  fn desktop_exit_is_reported_without_terminating_the_host() {
    let lua = Lua::new();
    let messages = Arc::new(Mutex::new(Vec::new()));
    let output = {
      let messages = Arc::clone(&messages);
      Arc::new(move |message, is_error| messages.lock().unwrap().push((message, is_error)))
    };
    let exited = intercept_exit(&lua, output);

    lua.load("os.exit(7)").exec().unwrap();

    assert!(exited.load(Ordering::Relaxed));
    assert_eq!(
      *messages.lock().unwrap(),
      [(
        "Script called os.exit(7) (intercepted in GUI mode)".to_string(),
        true
      )],
    );
  }
}
