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
        .map(|_| ())
        .map_err(mlua::Error::external)
    })?;

  let mouse_hotkeys = state.mouse_hotkeys.clone();
  let v1_mouse_sink = Arc::clone(&mouse_sink);
  let mouse_exit = exit.clone();
  let register_mouse_hotkey =
    lua.create_function(move |_, (binding, function): (String, Function)| {
      mouse_hotkeys
        .lock()
        .unwrap()
        .register(binding, callback(function, &mouse_exit), &v1_mouse_sink)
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

  let execute_fn = lua.create_function(|_, (program, args): (String, Option<Vec<String>>)| {
    host::execute(&program, args.as_deref().unwrap_or_default()).map_err(mlua::Error::external)
  })?;
  let exit_for_fn = exit.clone();
  let exit_fn = lua.create_function(move |_, code: Option<i32>| -> mlua::Result<()> {
    exit_for_fn.request(code.unwrap_or_default());
    Err(mlua::Error::runtime("Script exited"))
  })?;

  let globals = lua.globals();
  globals.set("execute", &execute_fn)?;
  globals.set("exit", &exit_fn)?;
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
  globals.set("autorun", &autorun)?;
  globals.set("register_interval", &register_interval)?;

  globals.set("unregister_interval", &unregister_interval)?;
  globals.set("move_mouse", &move_mouse)?;
  globals.set("screen_size", &screen_size)?;
  globals.set("key", &key)?;

  // --- v2 namespaced API (available via `require("v2")` and `api.v2`) ---
  let v2 = lua.create_table()?;

  let v2_monitor = lua.create_table()?;
  let v2_open = lua.create_function(
    |_, (vendor_id, product_id): (Option<u16>, Option<u16>)| -> Result<device::MSIDevice, mlua::Error> {
      match (vendor_id, product_id) {
        (Some(vid), Some(pid)) => {
          device::MSIDevice::open(vid, pid).map_err(mlua::ExternalError::into_lua_err)
        },
        (None, None) => device::open_first_monitor().map_err(mlua::ExternalError::into_lua_err),
        _ => Err(mlua::Error::external(
          "monitor.open expects either (vendor_id, product_id) or no arguments",
        )),
      }
    },
  )?;
  let v2_is_connected = lua.create_function(
    |_, (vendor_id, product_id): (Option<u16>, Option<u16>)| -> Result<bool, mlua::Error> {
      match (vendor_id, product_id) {
        (Some(vid), Some(pid)) => {
          device::MSIDevice::is_connected(vid, pid).map_err(mlua::ExternalError::into_lua_err)
        },
        (None, None) => Ok(device::any_monitor_connected()),
        _ => Err(mlua::Error::external(
          "monitor.is_connected expects either (vendor_id, product_id) or no arguments",
        )),
      }
    },
  )?;
  v2_monitor.set("open", v2_open)?;
  v2_monitor.set("discover", &device_discover)?;
  v2_monitor.set("is_connected", v2_is_connected)?;
  v2_monitor.set("commands", &device_commands)?;
  v2.set("monitor", v2_monitor)?;

  let v2_events = lua.create_table()?;
  let v2_hk_state = state.clone();
  let v2_hotkey = lua.create_function(move |_, keybind: String| -> Result<usize, mlua::Error> {
    v2_hk_state
      .subscribe_hotkey(keybind)
      .map_err(mlua::Error::external)
  })?;
  let v2_mh_state = state.clone();
  let v2_mh_sink = Arc::clone(&mouse_sink);
  let v2_mouse = lua.create_function(move |_, binding: String| -> Result<usize, mlua::Error> {
    v2_mh_state
      .subscribe_mouse(binding, &v2_mh_sink)
      .map_err(mlua::Error::external)
  })?;
  let v2_se_state = state.clone();
  let v2_screen_edge = lua.create_function(move |_, ()| Ok(v2_se_state.subscribe_screen_edge()))?;
  let v2_hp_state = state.clone();
  let v2_hotplug = lua.create_function(move |_, ()| Ok(v2_hp_state.subscribe_hotplug()))?;
  let v2_cancel_state = state.clone();
  let v2_cancel_event = lua.create_function(move |_, id: usize| {
    v2_cancel_state.cancel_event(id);
    Ok(())
  })?;
  v2_events.set("hotkey", v2_hotkey)?;
  v2_events.set("mouse_hotkey", v2_mouse)?;
  v2_events.set("screen_edge", v2_screen_edge)?;
  v2_events.set("hotplug", v2_hotplug)?;
  v2_events.set("cancel", v2_cancel_event)?;
  v2.set("events", v2_events)?;

  let v2_timers = lua.create_table()?;
  let v2_intervals = Arc::clone(&state.intervals);
  let v2_timer_queue = Arc::clone(&state.event_queue);
  let v2_every = lua.create_function(
    move |_, (lo_ms, hi_ms): (u64, Option<u64>)| -> Result<usize, mlua::Error> {
      v2_intervals
        .register_event(lo_ms, hi_ms.unwrap_or(lo_ms), Arc::clone(&v2_timer_queue))
        .map_err(mlua::Error::external)
    },
  )?;
  v2_timers.set("every", v2_every)?;
  v2_timers.set("cancel", &unregister_interval)?;
  v2_timers.set("sleep", &sleep_ms)?;
  v2.set("timers", v2_timers)?;

  let v2_input = lua.create_table()?;
  let v2_enigo_key = state.enigo.clone();
  let v2_key = lua.create_function(move |_, (key, direction): (String, Option<String>)| {
    host::key(&v2_enigo_key, &key, direction.as_deref().unwrap_or("click"))
      .map_err(mlua::Error::external)
  })?;
  let v2_enigo_mouse = state.enigo.clone();
  let v2_move_mouse = lua.create_function(
    move |_, (x, y, seconds, mode): (i64, i64, Option<f32>, Option<String>)| {
      host::move_mouse(
        &v2_enigo_mouse,
        x,
        y,
        seconds.unwrap_or(0.0),
        mode.as_deref().unwrap_or("abs"),
      )
      .map_err(mlua::Error::external)
    },
  )?;
  v2_input.set("key", v2_key)?;
  v2_input.set("move_mouse", v2_move_mouse)?;
  v2_input.set("screen_size", &screen_size)?;
  v2.set("input", v2_input)?;

  let v2_app = lua.create_table()?;
  v2_app.set("exit", &exit_fn)?;
  v2_app.set("autorun", &autorun)?;
  let v2_alert_sink = print_sink.clone();
  let v2_alert = lua.create_function(
    move |_, (title, message, level): (String, String, Option<String>)| {
      let level = level.unwrap_or_else(|| "info".into());
      if let Some(sink) = &v2_alert_sink {
        sink(format!("[alert:{level}] {title}: {message}"));
        return Ok(());
      }
      host::msgbox(title, message, level, HashMap::new()).map_err(mlua::Error::external)
    },
  )?;
  v2_app.set("alert", v2_alert)?;
  v2.set("app", v2_app)?;

  let v2_process = lua.create_table()?;
  v2_process.set("exec", &execute_fn)?;
  v2.set("process", v2_process)?;

  let v2_host = lua.create_table()?;
  v2_host.set("os", std::env::consts::OS)?;
  v2_host.set("arch", std::env::consts::ARCH)?;
  v2_host.set("family", std::env::consts::FAMILY)?;
  v2.set("host", v2_host)?;

  let api_table = lua.create_table()?;
  api_table.set("v2", &v2)?;
  globals.set("api", api_table)?;

  if let Ok(package) = globals.get::<mlua::Table>("package")
    && let Ok(loaded) = package.get::<mlua::Table>("loaded")
  {
    loaded.set("ctrl:v2", &v2)?;
  }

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
