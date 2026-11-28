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
          .map_err(|error| error_at(&ctx, error))
      },
    ),
  )?;

  let mouse_hotkeys = state.mouse_hotkeys.clone();
  let mouse_sink = Arc::clone(mouse_sink);
  let script = vm.clone();
  globals.set(
    "register_mouse_hotkey",
    Func::from(
      move |ctx: Ctx<'js>, binding: String, callback: Function<'js>| {
        let callback = active(&ctx, &script)?.callback(&ctx, callback, |name| (name,));
        mouse_hotkeys
          .lock()
          .unwrap()
          .register(binding, callback, &mouse_sink)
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

  globals.set(
    "sleep_ms",
    Func::from(move |ctx: Ctx<'js>, ms: f64| -> Result<()> {
      let interval = Duration::from_millis(unsigned(&ctx, ms)?);
      let deadline = active(&ctx, &vm)?.deadline.get();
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
  globals.set("print", printer(output, false))?;
  globals.set("host_os", std::env::consts::OS)?;
  globals.set("host_arch", std::env::consts::ARCH)?;
  globals.set("host_family", std::env::consts::FAMILY)?;
  Ok(())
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
  object.set(
    "set",
    Func::from(move |ctx: Ctx<'js>, feature: String, value: f64| {
      device
        .borrow_mut()
        .set_feature(&feature, unsigned(&ctx, value)?)
        .map_err(|error| error_at(&ctx, error))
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
