use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use enigo::Mouse;
use mlua::ExternalError;
use mlua::Function;
use mlua::Lua;
use mlua::Variadic;

use super::PrintSink;
use super::callback;
use crate::device;
use crate::mouse_hotkeys::MouseSink;
use crate::scripting::ExitRequest;
use crate::scripting::host;
use crate::state::AppState;

pub(super) fn register(
  lua: &Lua,
  state: AppState,
  mouse_sink: MouseSink,
  print_sink: Option<PrintSink>,
  run_loop: Arc<AtomicBool>,
  exit: ExitRequest,
) -> Result<(), mlua::Error> {
  let device_open = lua.create_function(
    |_, (vendor_id, product_id): (u16, u16)| -> Result<device::MSIDevice, mlua::Error> {
      let dev = device::MSIDevice::open(vendor_id, product_id)
        .map_err(mlua::ExternalError::into_lua_err)?;
      Ok(dev)
    },
  )?;

  let device_is_connected = lua.create_function(
    |_, (vendor_id, product_id): (u16, u16)| -> Result<bool, mlua::Error> {
      let connected = device::MSIDevice::is_connected(vendor_id, product_id)
        .map_err(mlua::ExternalError::into_lua_err)?;
      Ok(connected)
    },
  )?;

  let device_discover = lua.create_function(|lua, ()| -> Result<mlua::Table, mlua::Error> {
    let probes = device::discover_monitors();
    let result = lua.create_table()?;
    for (idx, p) in probes.into_iter().enumerate() {
      let row = lua.create_table()?;
      row.set("vendor_id", p.vendor_id)?;
      row.set("product_id", p.product_id)?;
      row.set("product_name", p.product_name)?;
      row.set("manufacturer", p.manufacturer)?;
      row.set("model_id", p.model_id)?;
      row.set("model_name", p.model_name)?;
      row.set("fw_version", p.fw_version)?;
      row.set("uart_version", p.uart_version)?;
      row.set("panel_name", p.panel_name)?;
      row.set("current_input", p.current_input)?;
      row.set("current_input_label", p.current_input_label)?;
      row.set("current_kvm", p.current_kvm)?;
      row.set("current_kvm_label", p.current_kvm_label)?;
      row.set("supported", p.supported)?;
      row.set(
        "supports_kvm",
        p.capabilities.as_ref().is_some_and(|c| c.supports_kvm),
      )?;
      result.set(idx + 1, row)?;
    }
    Ok(result)
  })?;

  let sleep_ms = lua.create_function(|_, duration: u64| -> Result<(), mlua::Error> {
    thread::sleep(Duration::from_millis(duration));
    Ok(())
  })?;

  let hotkey_state = state.clone();
  let hotkey_exit = exit.clone();
  let register_hotkey =
    lua.create_function(move |_, (keybind, function): (String, Function)| {
      hotkey_state
        .register_hotkey(keybind, callback(function, &hotkey_exit))
        .map_err(mlua::Error::external)
    })?;

  let mouse_hotkeys = state.mouse_hotkeys.clone();
  let mouse_exit = exit.clone();
  let register_mouse_hotkey =
    lua.create_function(move |_, (binding, function): (String, Function)| {
      mouse_hotkeys
        .lock()
        .unwrap()
        .register(binding, callback(function, &mouse_exit), &mouse_sink)
        .map_err(mlua::Error::external)
    })?;

  let hotplug_clone = state.hotplug.clone();
  let hotplug_exit = exit.clone();
  let register_hotplug =
    lua.create_function(move |_, function: Function| -> Result<(), mlua::Error> {
      let mut hp = hotplug_clone.lock().unwrap();
      *hp = Some(callback(function, &hotplug_exit));
      Ok(())
    })?;

  let screen_edge_clone = state.screen_edge.clone();
  let screen_edge_exit = exit.clone();
  let register_screen_edge =
    lua.create_function(move |_, function: Function| -> Result<(), mlua::Error> {
      let mut se = screen_edge_clone.lock().unwrap();
      *se = Some(callback(function, &screen_edge_exit));
      Ok(())
    })?;

  let intervals = Arc::clone(&state.intervals);
  let interval_exit = exit.clone();
  let register_interval =
    lua.create_function(move |_, (min_ms, max_ms, function): (u64, u64, Function)| {
      intervals
        .register(min_ms, max_ms, callback(function, &interval_exit))
        .map_err(mlua::Error::external)
    })?;

  let intervals = Arc::clone(&state.intervals);
  let unregister_interval = lua.create_function(move |_, id: usize| {
    intervals.remove(id);
    Ok(())
  })?;

  let msgbox_sink = print_sink.clone();
  let msgbox = lua.create_function(
    move |_,
          (title, message, level, buttons): (
      String,
      String,
      String,
      HashMap<String, Vec<String>>,
    )| {
      if let Some(sink) = &msgbox_sink {
        sink(format!("[msgbox:{level}] {title}: {message}"));
        return Ok(());
      }
      host::msgbox(title, message, level, buttons).map_err(mlua::Error::external)
    },
  )?;

  let autorun = lua.create_function(
    |_, (app_path, args): (Option<String>, Option<Vec<String>>)| {
      host::autorun(app_path, args).map_err(mlua::Error::external)
    },
  )?;

  let enigo_clone = state.enigo.clone();
  let screen_size = lua.create_function(move |_, ()| -> Result<(i32, i32), mlua::Error> {
    let enigo_guard = enigo_clone.lock().unwrap();
    enigo_guard.0.main_display().map_err(|e| e.into_lua_err())
  })?;
  let enigo_clone = state.enigo.clone();
  let move_mouse = lua.create_function(
    move |_, (x, y, moving_time, mode): (i64, i64, f32, String)| {
      host::move_mouse(&enigo_clone, x, y, moving_time, &mode).map_err(mlua::Error::external)
    },
  )?;

  let enigo_clone = state.enigo.clone();
  let key = lua.create_function(move |_, (key, direction): (String, String)| {
    host::key(&enigo_clone, &key, &direction).map_err(mlua::Error::external)
  })?;

  let main_loop = lua.create_function(move |_, ()| -> Result<(), mlua::Error> {
    run_loop.store(true, Ordering::Relaxed);
    Ok(())
  })?;

  let device_commands = lua.create_function(|lua, ()| -> Result<mlua::Table, mlua::Error> {
    let result = lua.create_table()?;
    for (idx, cmd) in crate::device::commands::COMMANDS.iter().enumerate() {
      let row = lua.create_table()?;
      row.set("name", cmd.name)?;
      row.set("label", cmd.label)?;
      row.set("category", cmd.category.label())?;
      row.set("readable", cmd.is_readable())?;
      row.set("writable", cmd.is_writable())?;
      result.set(idx + 1, row)?;
    }
    Ok(result)
  })?;

  let globals = lua.globals();
  globals.set(
    "execute",
    lua.create_function(|_, (program, args): (String, Option<Vec<String>>)| {
      host::execute(&program, args.as_deref().unwrap_or_default()).map_err(mlua::Error::external)
    })?,
  )?;
  globals.set(
    "exit",
    lua.create_function(move |_, code: Option<i32>| -> mlua::Result<()> {
      exit.request(code.unwrap_or_default());
      Err(mlua::Error::runtime("Script exited"))
    })?,
  )?;
  globals.set("device_open", &device_open)?;
  globals.set("device_is_connected", &device_is_connected)?;
  globals.set("device_discover", &device_discover)?;
  globals.set("device_commands", &device_commands)?;
  globals.set("msgbox", &msgbox)?;
  globals.set("sleep_ms", &sleep_ms)?;
  globals.set("register_hotkey", &register_hotkey)?;
  globals.set("register_mouse_hotkey", &register_mouse_hotkey)?;
  globals.set("register_hotplug", &register_hotplug)?;
  globals.set("register_screen_edge", &register_screen_edge)?;
  globals.set("main_loop", &main_loop)?;
  globals.set("host_os", std::env::consts::OS)?;
  globals.set("host_arch", std::env::consts::ARCH)?;
  globals.set("host_family", std::env::consts::FAMILY)?;
  globals.set("autorun", autorun)?;
  globals.set("register_interval", &register_interval)?;

  globals.set("unregister_interval", &unregister_interval)?;
  globals.set("move_mouse", &move_mouse)?;
  globals.set("screen_size", &screen_size)?;
  globals.set("key", &key)?;

  if let Some(sink) = print_sink {
    let lua_print = lua.create_function(move |_, args: Variadic<mlua::Value>| {
      let parts: Vec<String> = args
        .into_iter()
        .map(|v| {
          match v {
            mlua::Value::String(s) => s.to_string_lossy(),
            mlua::Value::Nil => "nil".into(),
            mlua::Value::Boolean(b) => b.to_string(),
            mlua::Value::Integer(i) => i.to_string(),
            mlua::Value::Number(n) => n.to_string(),
            other => format!("{other:?}"),
          }
        })
        .collect();
      sink(parts.join("\t"));
      Ok(())
    })?;
    globals.set("print", lua_print)?;
  }

  Ok(())
}
