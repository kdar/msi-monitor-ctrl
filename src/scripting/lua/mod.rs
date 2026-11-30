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
use crate::state::ScriptEvent;

mod api;
mod device;

type PrintSink = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Default)]
struct LuaHooks {
  on_hotkey: Option<Function>,
  on_mouse: Option<Function>,
  on_hotplug: Option<Function>,
  on_screen_edge: Option<Function>,
  on_timer: Option<Function>,
  on_shutdown: Option<Function>,
}

impl LuaHooks {
  fn has_event_hooks(&self) -> bool {
    self.on_hotkey.is_some()
      || self.on_mouse.is_some()
      || self.on_hotplug.is_some()
      || self.on_screen_edge.is_some()
      || self.on_timer.is_some()
  }
}

pub(crate) struct Script {
  lua: Lua,
  run_loop: Arc<AtomicBool>,
  exit: ExitRequest,
  hooks: LuaHooks,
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
      hooks: LuaHooks::default(),
    })
  }

  fn load_plugin_table(&mut self, value: mlua::Value) -> mlua::Result<()> {
    let mlua::Value::Table(table) = value else {
      return Ok(());
    };
    let init: Option<Function> = table.get("init")?;
    self.hooks = LuaHooks {
      on_hotkey: table.get("on_hotkey")?,
      on_mouse: table.get("on_mouse_hotkey")?,
      on_hotplug: table.get("on_hotplug")?,
      on_screen_edge: table.get("on_screen_edge")?,
      on_timer: table.get("on_timer")?,
      on_shutdown: table.get("on_shutdown")?,
    };
    if let Some(init) = init {
      init.call::<()>(())?;
    }
    Ok(())
  }

  pub(crate) fn load_cli(
    cmd: &str,
    state: &AppState,
    mouse_sink: &MouseSink,
  ) -> Result<Self, Box<StdError>> {
    let mut script = Self::new(state, mouse_sink, None)?;
    let path = Path::new(cmd);
    let returned = if path.is_file() {
      let source = std::fs::read_to_string(path)
        .map_err(|err| mlua::Error::RuntimeError(format!("could not read '{cmd}': {err}")))?;
      let mut value = mlua::Value::Nil;
      script.exit.run(|| {
        value = script.lua.load(&source).set_name(cmd).eval()?;
        Ok::<_, mlua::Error>(())
      })?;
      value
    } else {
      let mut value = mlua::Value::Nil;
      script.exit.run(|| {
        value = script.lua.load(cmd).eval()?;
        Ok::<_, mlua::Error>(())
      })?;
      value
    };
    let exit = script.exit.clone();
    exit.run(|| script.load_plugin_table(returned))?;
    Ok(script)
  }

  pub(crate) fn run_loop_requested(&self) -> bool {
    self.run_loop.load(Ordering::Relaxed) || self.hooks.has_event_hooks()
  }

  pub(super) fn exit_code(&self) -> Option<i32> {
    self.exit.code()
  }

  pub(crate) fn dispatch_event(&self, event: &ScriptEvent) -> Result<(), String> {
    self.exit.run(|| {
      match event {
        ScriptEvent::Hotkey { id, binding } => {
          if let Some(f) = &self.hooks.on_hotkey {
            let ev = self.lua.create_table().map_err(|e| e.to_string())?;
            ev.set("id", *id).map_err(|e| e.to_string())?;
            ev.set("binding", binding.as_str())
              .map_err(|e| e.to_string())?;
            f.call::<()>(ev).map_err(|e| e.to_string())?;
          }
        },
        ScriptEvent::Mouse { id, binding } => {
          if let Some(f) = &self.hooks.on_mouse {
            let ev = self.lua.create_table().map_err(|e| e.to_string())?;
            ev.set("id", *id).map_err(|e| e.to_string())?;
            ev.set("binding", binding.as_str())
              .map_err(|e| e.to_string())?;
            f.call::<()>(ev).map_err(|e| e.to_string())?;
          }
        },
        ScriptEvent::Hotplug {
          id,
          status,
          vendor_id,
          product_id,
        } => {
          if let Some(f) = &self.hooks.on_hotplug {
            let ev = self.lua.create_table().map_err(|e| e.to_string())?;
            ev.set("id", *id).map_err(|e| e.to_string())?;
            ev.set("status", *status).map_err(|e| e.to_string())?;
            ev.set("vendor_id", *vendor_id).map_err(|e| e.to_string())?;
            ev.set("product_id", *product_id)
              .map_err(|e| e.to_string())?;
            f.call::<()>(ev).map_err(|e| e.to_string())?;
          }
        },
        ScriptEvent::ScreenEdge { id, edge } => {
          if let Some(f) = &self.hooks.on_screen_edge {
            let ev = self.lua.create_table().map_err(|e| e.to_string())?;
            ev.set("id", *id).map_err(|e| e.to_string())?;
            ev.set("edge", *edge).map_err(|e| e.to_string())?;
            f.call::<()>(ev).map_err(|e| e.to_string())?;
          }
        },
        ScriptEvent::Timer { id } => {
          if let Some(f) = &self.hooks.on_timer {
            let ev = self.lua.create_table().map_err(|e| e.to_string())?;
            ev.set("id", *id).map_err(|e| e.to_string())?;
            f.call::<()>(ev).map_err(|e| e.to_string())?;
          }
        },
      }
      Ok(())
    })
  }

  pub(crate) fn shutdown(&self) -> Result<(), String> {
    if let Some(f) = &self.hooks.on_shutdown {
      return self
        .exit
        .run(|| f.call::<()>(()).map_err(|e| e.to_string()));
    }
    Ok(())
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
    let mut script = Self::new(state, mouse_sink, Some(print))
      .map_err(|err| LoadError::reported(format!("Failed to initialize Lua API: {err}")))?;

    let exited = intercept_exit(&script.lua, output);
    let mut returned = mlua::Value::Nil;
    script
      .exit
      .run(|| {
        returned = script
          .lua
          .load(&source)
          .set_name(path.to_string_lossy())
          .eval()?;
        Ok::<_, mlua::Error>(())
      })
      .map_err(|err| {
        LoadError {
          message: err.to_string(),
          log_message: Some(format!("Script error: {err}")),
        }
      })?;
    let exit = script.exit.clone();
    exit
      .run(|| script.load_plugin_table(returned))
      .map_err(|err| {
        LoadError {
          message: err.to_string(),
          log_message: Some(format!("Script init error: {err}")),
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
mod tests;
