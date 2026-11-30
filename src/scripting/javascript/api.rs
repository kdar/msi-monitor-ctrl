use std::collections::HashMap;
use std::rc::Rc;
use std::rc::Weak;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use rquickjs::Coerced;
use rquickjs::Ctx;
use rquickjs::Exception;
use rquickjs::Function;
use rquickjs::Object;
use rquickjs::Result;
use rquickjs::function::Func;
use rquickjs::function::Opt;
use rquickjs::function::Rest;

use super::super::Output;
use super::super::host;
use super::Vm;
use crate::device::MSIDevice;
use crate::device::commands;
use crate::device::discover_monitors;
use crate::mouse_hotkeys::MouseSink;
use crate::state::AppState;

pub(super) fn register<'js>(
  ctx: &Ctx<'js>,
  vm: Weak<Vm>,
  state: &AppState,
  mouse_sink: &MouseSink,
  output: Option<Output>,
) -> Result<()> {
  let globals = ctx.globals();
  globals.set(
    "execute",
    Func::from(
      |ctx: Ctx<'js>, program: String, args: Opt<Option<Vec<String>>>| {
        host::execute(&program, args.0.flatten().as_deref().unwrap_or_default())
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;
  let script = vm.clone();
  globals.set(
    "exit",
    Func::from(move |ctx: Ctx<'js>, code: Opt<Option<f64>>| -> Result<()> {
      let code = code.0.flatten().unwrap_or_default();
      if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&code) || code.fract() != 0.0 {
        return Err(Exception::throw_range(
          &ctx,
          "exit code must be a signed 32-bit integer",
        ));
      }
      active(&ctx, &script)?.exit.request(code as i32);
      Err(error_at(&ctx, "Script exited"))
    }),
  )?;

  let keyboard_state = state.clone();
  let script = vm.clone();
  globals.set(
    "register_hotkey",
    Func::from(
      move |ctx: Ctx<'js>, binding: String, callback: Function<'js>| {
        let callback = active(&ctx, &script)?.callback(&ctx, callback, |name| (name,));
        keyboard_state
          .register_hotkey(binding, callback)
          .map(|_| ())
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;

  let mouse_hotkeys = state.mouse_hotkeys.clone();
  let v1_mouse_sink = Arc::clone(mouse_sink);
  let script = vm.clone();
  globals.set(
    "register_mouse_hotkey",
    Func::from(
      move |ctx: Ctx<'js>, binding: String, callback: Function<'js>| {
        let callback = active(&ctx, &script)?.callback(&ctx, callback, |name| (name,));
        mouse_hotkeys
          .lock()
          .unwrap()
          .register(binding, callback, &v1_mouse_sink)
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;

  let hotplug = state.hotplug.clone();
  let script = vm.clone();
  globals.set(
    "register_hotplug",
    Func::from(
      move |ctx: Ctx<'js>, callback: Function<'js>| -> Result<()> {
        *hotplug.lock().unwrap() =
          Some(active(&ctx, &script)?.callback(&ctx, callback, |args| args));
        Ok(())
      },
    ),
  )?;

  let screen_edge = state.screen_edge.clone();
  let script = vm.clone();
  globals.set(
    "register_screen_edge",
    Func::from(
      move |ctx: Ctx<'js>, callback: Function<'js>| -> Result<()> {
        *screen_edge.lock().unwrap() =
          Some(active(&ctx, &script)?.callback(&ctx, callback, |edge| (edge,)));
        Ok(())
      },
    ),
  )?;

  let intervals = state.intervals.clone();
  let script = vm.clone();
  globals.set(
    "register_interval",
    Func::from(
      move |ctx: Ctx<'js>, min: f64, max: f64, callback: Function<'js>| {
        let min = unsigned(&ctx, min)?;
        let max = unsigned(&ctx, max)?;
        let callback = active(&ctx, &script)?.callback(&ctx, callback, |()| ());
        intervals
          .register(min, max, callback)
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;

  let intervals = state.intervals.clone();
  globals.set(
    "unregister_interval",
    Func::from(move |ctx: Ctx<'js>, id: f64| -> Result<()> {
      intervals.remove(unsigned(&ctx, id)?);
      Ok(())
    }),
  )?;

  let script = vm.clone();
  globals.set(
    "main_loop",
    Func::from(move |ctx: Ctx<'js>| -> Result<()> {
      active(&ctx, &script)?.run_loop.set(true);
      Ok(())
    }),
  )?;

  let script = vm.clone();
  globals.set(
    "sleep_ms",
    Func::from(move |ctx: Ctx<'js>, ms: f64| -> Result<()> {
      let interval = Duration::from_millis(unsigned(&ctx, ms)?);
      let deadline = active(&ctx, &script)?.deadline.get();
      if deadline
        .is_some_and(|deadline| interval > deadline.saturating_duration_since(Instant::now()))
      {
        return Err(error_at(
          &ctx,
          "sleep exceeds the JavaScript execution time limit",
        ));
      }
      std::thread::sleep(interval);
      Ok(())
    }),
  )?;

  globals.set("device_open", Func::from(open_device))?;
  globals.set(
    "device_is_connected",
    Func::from(|ctx: Ctx<'js>, vendor: f64, product: f64| {
      MSIDevice::is_connected(unsigned(&ctx, vendor)?, unsigned(&ctx, product)?)
        .map_err(|error| error_at(&ctx, error))
    }),
  )?;
  globals.set("device_discover", Func::from(discover))?;
  globals.set("device_commands", Func::from(device_commands))?;

  let enigo = state.enigo.clone();
  globals.set(
    "screen_size",
    Func::from(move |ctx: Ctx<'js>| {
      use enigo::Mouse;
      let (width, height) = enigo
        .lock()
        .unwrap()
        .0
        .main_display()
        .map_err(|error| error_at(&ctx, error))?;
      Ok::<_, rquickjs::Error>(vec![width, height])
    }),
  )?;

  let enigo = state.enigo.clone();
  globals.set(
    "move_mouse",
    Func::from(
      move |ctx: Ctx<'js>, x: i64, y: i64, seconds: f32, mode: String| {
        if !seconds.is_finite() {
          return Err(error_at(&ctx, "mouse movement duration must be finite"));
        }
        host::move_mouse(&enigo, x, y, seconds, &mode).map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;

  let enigo = state.enigo.clone();
  globals.set(
    "key",
    Func::from(move |ctx: Ctx<'js>, key: String, direction: String| {
      host::key(&enigo, &key, &direction).map_err(|error| error_at(&ctx, error))
    }),
  )?;

  globals.set(
    "autorun",
    Func::from(
      |ctx: Ctx<'js>, path: Opt<Option<String>>, args: Opt<Option<Vec<String>>>| {
        host::autorun(path.0.flatten(), args.0.flatten()).map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;

  let sink = output.clone();
  globals.set(
    "msgbox",
    Func::from(
      move |ctx: Ctx<'js>,
            title: String,
            message: String,
            level: Opt<String>,
            buttons: Opt<HashMap<String, Vec<String>>>| {
        let level = level.0.unwrap_or_else(|| "info".into());
        if let Some(sink) = &sink {
          sink(
            format!("[msgbox:{level}] {title}: {message}"),
            level.eq_ignore_ascii_case("error"),
          );
          return Ok(());
        }
        host::msgbox(title, message, level, buttons.0.unwrap_or_default())
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;

  let console = Object::new(ctx.clone())?;
  console.set("log", printer(output.clone(), false))?;
  console.set("info", printer(output.clone(), false))?;
  console.set("warn", printer(output.clone(), false))?;
  console.set("error", printer(output.clone(), true))?;
  globals.set("console", console)?;
  globals.set("print", printer(output.clone(), false))?;
  globals.set("host_os", std::env::consts::OS)?;
  globals.set("host_arch", std::env::consts::ARCH)?;
  globals.set("host_family", std::env::consts::FAMILY)?;

  // --- v2 namespaced API (`api.v2`, idiomatic camelCase) ---
  register_v2(ctx, &globals, vm, state, mouse_sink, output)?;
  Ok(())
}

fn register_v2<'js>(
  ctx: &Ctx<'js>,
  globals: &Object<'js>,
  vm: Weak<Vm>,
  state: &AppState,
  mouse_sink: &MouseSink,
  output: Option<Output>,
) -> Result<()> {
  let v2 = Object::new(ctx.clone())?;

  // v2.monitor
  let monitor = Object::new(ctx.clone())?;
  monitor.set(
    "open",
    Func::from(
      |ctx: Ctx<'js>, vendor: Opt<Option<f64>>, product: Opt<Option<f64>>| {
        let device = match (vendor.0.flatten(), product.0.flatten()) {
          (Some(v), Some(p)) => MSIDevice::open(unsigned(&ctx, v)?, unsigned(&ctx, p)?)
            .map_err(|error| error_at(&ctx, error))?,
          (None, None) => crate::device::open_first_monitor()
            .map_err(|error| error_at(&ctx, error))?,
          _ => {
            return Err(error_at(
              &ctx,
              "monitor.open expects either (vendorId, productId) or no arguments",
            ));
          },
        };
        wrap_device_v2(ctx, device)
      },
    ),
  )?;
  monitor.set("discover", Func::from(discover_v2))?;
  monitor.set(
    "isConnected",
    Func::from(
      |ctx: Ctx<'js>, vendor: Opt<Option<f64>>, product: Opt<Option<f64>>| match (
        vendor.0.flatten(),
        product.0.flatten(),
      ) {
        (Some(v), Some(p)) => MSIDevice::is_connected(unsigned(&ctx, v)?, unsigned(&ctx, p)?)
          .map_err(|error| error_at(&ctx, error)),
        (None, None) => Ok(crate::device::any_monitor_connected()),
        _ => Err(error_at(
          &ctx,
          "monitor.isConnected expects either (vendorId, productId) or no arguments",
        )),
      },
    ),
  )?;
  monitor.set("commands", Func::from(device_commands))?;
  v2.set("monitor", monitor)?;

  // v2.events (subscriptions return a numeric id; host dispatches to exported plugin hooks)
  let events = Object::new(ctx.clone())?;
  let kb_state = state.clone();
  events.set(
    "hotkey",
    Func::from(move |ctx: Ctx<'js>, binding: String| {
      kb_state
        .subscribe_hotkey(binding)
        .map_err(|error| error_at(&ctx, error))
    }),
  )?;
  let mh_state = state.clone();
  let mh_sink = Arc::clone(mouse_sink);
  events.set(
    "mouseHotkey",
    Func::from(move |ctx: Ctx<'js>, binding: String| {
      mh_state
        .subscribe_mouse(binding, &mh_sink)
        .map_err(|error| error_at(&ctx, error))
    }),
  )?;
  let hp_state = state.clone();
  events.set(
    "hotplug",
    Func::from(move || hp_state.subscribe_hotplug()),
  )?;
  let se_state = state.clone();
  events.set(
    "screenEdge",
    Func::from(move || se_state.subscribe_screen_edge()),
  )?;
  let cancel_state = state.clone();
  events.set(
    "cancel",
    Func::from(move |ctx: Ctx<'js>, id: f64| -> Result<()> {
      cancel_state.cancel_event(unsigned(&ctx, id)?);
      Ok(())
    }),
  )?;
  v2.set("events", events)?;

  // v2.timers
  let timers = Object::new(ctx.clone())?;
  let intervals = state.intervals.clone();
  let timer_queue = Arc::clone(&state.event_queue);
  timers.set(
    "every",
    Func::from(move |ctx: Ctx<'js>, lo: f64, hi: Opt<Option<f64>>| {
      let min = unsigned(&ctx, lo)?;
      let max = match hi.0.flatten() {
        Some(v) => unsigned(&ctx, v)?,
        None => min,
      };
      intervals
        .register_event(min, max, Arc::clone(&timer_queue))
        .map_err(|error| error_at(&ctx, error))
    }),
  )?;
  let intervals = state.intervals.clone();
  timers.set(
    "cancel",
    Func::from(move |ctx: Ctx<'js>, id: f64| -> Result<()> {
      intervals.remove(unsigned(&ctx, id)?);
      Ok(())
    }),
  )?;
  let script = vm.clone();
  timers.set(
    "sleep",
    Func::from(move |ctx: Ctx<'js>, ms: f64| -> Result<()> {
      let interval = Duration::from_millis(unsigned(&ctx, ms)?);
      let deadline = active(&ctx, &script)?.deadline.get();
      if deadline
        .is_some_and(|deadline| interval > deadline.saturating_duration_since(Instant::now()))
      {
        return Err(error_at(
          &ctx,
          "sleep exceeds the JavaScript execution time limit",
        ));
      }
      std::thread::sleep(interval);
      Ok(())
    }),
  )?;
  v2.set("timers", timers)?;

  // v2.input
  let input = Object::new(ctx.clone())?;
  let enigo_key = state.enigo.clone();
  input.set(
    "key",
    Func::from(
      move |ctx: Ctx<'js>, key: String, direction: Opt<Option<String>>| {
        let dir = direction.0.flatten().unwrap_or_else(|| "click".into());
        host::key(&enigo_key, &key, &dir).map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;
  let enigo_mouse = state.enigo.clone();
  input.set(
    "moveMouse",
    Func::from(
      move |ctx: Ctx<'js>,
            x: i64,
            y: i64,
            seconds: Opt<Option<f32>>,
            mode: Opt<Option<String>>| {
        let seconds = seconds.0.flatten().unwrap_or(0.0);
        if !seconds.is_finite() {
          return Err(error_at(&ctx, "mouse movement duration must be finite"));
        }
        let mode = mode.0.flatten().unwrap_or_else(|| "abs".into());
        host::move_mouse(&enigo_mouse, x, y, seconds, &mode)
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;
  let enigo_size = state.enigo.clone();
  input.set(
    "screenSize",
    Func::from(move |ctx: Ctx<'js>| {
      use enigo::Mouse;
      let (width, height) = enigo_size
        .lock()
        .unwrap()
        .0
        .main_display()
        .map_err(|error| error_at(&ctx, error))?;
      let obj = Object::new(ctx.clone())?;
      obj.set("width", width)?;
      obj.set("height", height)?;
      Ok::<_, rquickjs::Error>(obj)
    }),
  )?;
  v2.set("input", input)?;

  // v2.app
  let app = Object::new(ctx.clone())?;
  let script = vm.clone();
  app.set(
    "exit",
    Func::from(move |ctx: Ctx<'js>, code: Opt<Option<f64>>| -> Result<()> {
      let code = code.0.flatten().unwrap_or_default();
      if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&code) || code.fract() != 0.0 {
        return Err(Exception::throw_range(
          &ctx,
          "exit code must be a signed 32-bit integer",
        ));
      }
      active(&ctx, &script)?.exit.request(code as i32);
      Err(error_at(&ctx, "Script exited"))
    }),
  )?;
  app.set(
    "autorun",
    Func::from(
      |ctx: Ctx<'js>, path: Opt<Option<String>>, args: Opt<Option<Vec<String>>>| {
        host::autorun(path.0.flatten(), args.0.flatten()).map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;
  let alert_sink = output;
  app.set(
    "alert",
    Func::from(
      move |ctx: Ctx<'js>, title: String, message: String, level: Opt<Option<String>>| {
        let level = level.0.flatten().unwrap_or_else(|| "info".into());
        if let Some(sink) = &alert_sink {
          sink(
            format!("[alert:{level}] {title}: {message}"),
            level.eq_ignore_ascii_case("error"),
          );
          return Ok(());
        }
        host::msgbox(title, message, level, HashMap::new())
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;
  v2.set("app", app)?;

  // v2.process
  let process = Object::new(ctx.clone())?;
  process.set(
    "exec",
    Func::from(
      |ctx: Ctx<'js>, program: String, args: Opt<Option<Vec<String>>>| {
        host::execute(&program, args.0.flatten().as_deref().unwrap_or_default())
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;
  v2.set("process", process)?;

  // v2.host
  let host_obj = Object::new(ctx.clone())?;
  host_obj.set("os", std::env::consts::OS)?;
  host_obj.set("arch", std::env::consts::ARCH)?;
  host_obj.set("family", std::env::consts::FAMILY)?;
  v2.set("host", host_obj)?;

  let api = Object::new(ctx.clone())?;
  api.set("v2", v2)?;
  globals.set("api", api)?;
  Ok(())
}

fn wrap_device_v2<'js>(ctx: Ctx<'js>, device: MSIDevice) -> Result<Object<'js>> {
  let device = Rc::new(std::cell::RefCell::new(device));
  let object = Object::new(ctx.clone())?;
  macro_rules! getter {
    ($js_name:literal, $method:ident) => {{
      let device = Rc::clone(&device);
      object.set(
        $js_name,
        Func::from(move |ctx: Ctx<'js>| {
          device
            .borrow_mut()
            .$method()
            .map_err(|error| error_at(&ctx, error))
        }),
      )?;
    }};
  }
  macro_rules! setter {
    ($js_name:literal, $method:ident) => {{
      let device = Rc::clone(&device);
      object.set(
        $js_name,
        Func::from(move |ctx: Ctx<'js>, position: f64| {
          device
            .borrow_mut()
            .$method(unsigned(&ctx, position)?)
            .map_err(|error| error_at(&ctx, error))
        }),
      )?;
    }};
  }
  getter!("getInput", get_input);
  getter!("getKvm", get_kvm);
  getter!("getModelId", get_model_id);
  getter!("getModelName", get_model_name);
  getter!("getFwVersion", get_fw_version);
  getter!("getUartVersion", get_uart_version);
  getter!("getPanelName", get_panel_name);
  setter!("setInput", set_input);
  setter!("setKvm", set_kvm);

  let reader = Rc::clone(&device);
  object.set(
    "get",
    Func::from(move |ctx: Ctx<'js>, feature: String| {
      use rquickjs::IntoJs;
      match reader
        .borrow_mut()
        .get_feature(&feature)
        .map_err(|error| error_at(&ctx, error))?
      {
        commands::CommandValue::Int(value) => value.into_js(&ctx),
        commands::CommandValue::Text(value) => value.into_js(&ctx),
      }
    }),
  )?;
  let writer = Rc::clone(&device);
  object.set(
    "set",
    Func::from(move |ctx: Ctx<'js>, feature: String, value: f64| {
      writer
        .borrow_mut()
        .set_feature(&feature, unsigned(&ctx, value)?)
        .map_err(|error| error_at(&ctx, error))
    }),
  )?;
  object.set(
    "info",
    Func::from(move |ctx: Ctx<'js>| {
      let info = device.borrow_mut().info();
      let row = Object::new(ctx)?;
      row.set("modelId", info.model_id)?;
      row.set("modelName", info.model_name)?;
      row.set("fwVersion", info.fw_version)?;
      row.set("uartVersion", info.uart_version)?;
      row.set("panelName", info.panel_name)?;
      row.set("currentInput", info.current_input)?;
      row.set("currentInputLabel", info.current_input_label)?;
      row.set("currentKvm", info.current_kvm)?;
      row.set("currentKvmLabel", info.current_kvm_label)?;
      row.set("supportsKvm", info.supports_kvm)?;
      Ok::<_, rquickjs::Error>(row)
    }),
  )?;
  Ok(object)
}

fn discover_v2(ctx: Ctx<'_>) -> Result<Vec<Object<'_>>> {
  discover_monitors()
    .into_iter()
    .map(|monitor| {
      let row = Object::new(ctx.clone())?;
      row.set("vendorId", monitor.vendor_id)?;
      row.set("productId", monitor.product_id)?;
      row.set("productName", monitor.product_name)?;
      row.set("manufacturer", monitor.manufacturer)?;
      row.set("modelId", monitor.model_id)?;
      row.set("modelName", monitor.model_name)?;
      row.set("fwVersion", monitor.fw_version)?;
      row.set("uartVersion", monitor.uart_version)?;
      row.set("panelName", monitor.panel_name)?;
      row.set("currentInput", monitor.current_input)?;
      row.set("currentInputLabel", monitor.current_input_label)?;
      row.set("currentKvm", monitor.current_kvm)?;
      row.set("currentKvmLabel", monitor.current_kvm_label)?;
      row.set("supported", monitor.supported)?;
      row.set(
        "supportsKvm",
        monitor
          .capabilities
          .is_some_and(|capabilities| capabilities.supports_kvm),
      )?;
      Ok(row)
    })
    .collect()
}

fn printer(
  output: Option<Output>,
  is_error: bool,
) -> Func<impl Fn(Rest<Coerced<String>>), (Rest<Coerced<String>>,)> {
  Func::from(move |Rest(parts): Rest<Coerced<String>>| {
    let message = parts
      .into_iter()
      .map(|part| part.0)
      .collect::<Vec<_>>()
      .join(" ");
    match &output {
      Some(output) => output(message, is_error),
      None if is_error => eprintln!("{message}"),
      None => println!("{message}"),
    }
  })
}

fn active(ctx: &Ctx<'_>, script: &Weak<Vm>) -> Result<Rc<Vm>> {
  script
    .upgrade()
    .ok_or_else(|| error_at(ctx, "JavaScript script is no longer active"))
}

fn error_at(ctx: &Ctx<'_>, error: impl std::fmt::Display) -> rquickjs::Error {
  Exception::throw_message(ctx, &error.to_string())
}

fn unsigned<T: TryFrom<u64>>(ctx: &Ctx<'_>, number: f64) -> Result<T> {
  if (0.0..=9_007_199_254_740_991.0).contains(&number)
    && number.fract() == 0.0
    && let Ok(value) = T::try_from(number as u64)
  {
    return Ok(value);
  }
  Err(Exception::throw_range(
    ctx,
    "expected a nonnegative integer in range",
  ))
}

fn open_device<'js>(ctx: Ctx<'js>, vendor: f64, product: f64) -> Result<Object<'js>> {
  let device = MSIDevice::open(unsigned(&ctx, vendor)?, unsigned(&ctx, product)?)
    .map_err(|error| error_at(&ctx, error))?;
  let device = Rc::new(std::cell::RefCell::new(device));
  let object = Object::new(ctx.clone())?;
  macro_rules! getter {
    ($name:ident) => {{
      let device = Rc::clone(&device);
      object.set(
        stringify!($name),
        Func::from(move |ctx: Ctx<'js>| {
          device
            .borrow_mut()
            .$name()
            .map_err(|error| error_at(&ctx, error))
        }),
      )?;
    }};
  }
  macro_rules! setter {
    ($name:ident) => {{
      let device = Rc::clone(&device);
      object.set(
        stringify!($name),
        Func::from(move |ctx: Ctx<'js>, position: f64| {
          device
            .borrow_mut()
            .$name(unsigned(&ctx, position)?)
            .map_err(|error| error_at(&ctx, error))
        }),
      )?;
    }};
  }
  getter!(get_input);
  getter!(get_kvm);
  getter!(get_model_id);
  getter!(get_model_name);
  getter!(get_fw_version);
  getter!(get_uart_version);
  getter!(get_panel_name);
  setter!(set_input);
  setter!(set_kvm);

  let reader = Rc::clone(&device);
  object.set(
    "get",
    Func::from(move |ctx: Ctx<'js>, feature: String| {
      use rquickjs::IntoJs;
      match reader
        .borrow_mut()
        .get_feature(&feature)
        .map_err(|error| error_at(&ctx, error))?
      {
        commands::CommandValue::Int(value) => value.into_js(&ctx),
        commands::CommandValue::Text(value) => value.into_js(&ctx),
      }
    }),
  )?;
  let writer = Rc::clone(&device);
  object.set(
    "set",
    Func::from(move |ctx: Ctx<'js>, feature: String, value: f64| {
      writer
        .borrow_mut()
        .set_feature(&feature, unsigned(&ctx, value)?)
        .map_err(|error| error_at(&ctx, error))
    }),
  )?;
  object.set(
    "info",
    Func::from(move |ctx: Ctx<'js>| {
      let info = device.borrow_mut().info();
      let row = Object::new(ctx)?;
      row.set("modelId", info.model_id)?;
      row.set("modelName", info.model_name)?;
      row.set("fwVersion", info.fw_version)?;
      row.set("uartVersion", info.uart_version)?;
      row.set("panelName", info.panel_name)?;
      row.set("currentInput", info.current_input)?;
      row.set("currentInputLabel", info.current_input_label)?;
      row.set("currentKvm", info.current_kvm)?;
      row.set("currentKvmLabel", info.current_kvm_label)?;
      row.set("supportsKvm", info.supports_kvm)?;
      Ok::<_, rquickjs::Error>(row)
    }),
  )?;
  Ok(object)
}

fn discover(ctx: Ctx<'_>) -> Result<Vec<Object<'_>>> {
  discover_monitors()
    .into_iter()
    .map(|monitor| {
      let row = Object::new(ctx.clone())?;
      row.set("vendor_id", monitor.vendor_id)?;
      row.set("product_id", monitor.product_id)?;
      row.set("product_name", monitor.product_name)?;
      row.set("manufacturer", monitor.manufacturer)?;
      row.set("model_id", monitor.model_id)?;
      row.set("model_name", monitor.model_name)?;
      row.set("fw_version", monitor.fw_version)?;
      row.set("uart_version", monitor.uart_version)?;
      row.set("panel_name", monitor.panel_name)?;
      row.set("current_input", monitor.current_input)?;
      row.set("current_input_label", monitor.current_input_label)?;
      row.set("current_kvm", monitor.current_kvm)?;
      row.set("current_kvm_label", monitor.current_kvm_label)?;
      row.set("supported", monitor.supported)?;
      row.set(
        "supports_kvm",
        monitor
          .capabilities
          .is_some_and(|capabilities| capabilities.supports_kvm),
      )?;
      Ok(row)
    })
    .collect()
}

fn device_commands(ctx: Ctx<'_>) -> Result<Vec<Object<'_>>> {
  commands::COMMANDS
    .iter()
    .map(|command| {
      let row = Object::new(ctx.clone())?;
      row.set("name", command.name)?;
      row.set("label", command.label)?;
      row.set("category", command.category.label())?;
      row.set("readable", command.is_readable())?;
      row.set("writable", command.is_writable())?;
      Ok(row)
    })
    .collect()
}
