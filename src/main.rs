#![cfg_attr(
  all(not(debug_assertions), target_os = "windows"),
  windows_subsystem = "windows"
)]

use std::collections::HashMap;
use std::io::IsTerminal;
use std::sync::Arc;
use std::sync::Mutex;

use clap::Parser;
use clap::Subcommand;
use directories::ProjectDirs;
use display_info::DisplayInfo;
use enigo::Enigo;
use enigo::Settings;
use errors::StdError;
use global_hotkey::GlobalHotKeyEvent;
use global_hotkey::GlobalHotKeyManager;
use mlua::Lua;
use nusb::MaybeFuture;
use rfd::MessageButtons;
use rfd::MessageDialog;
use rfd::MessageLevel;
use tao::event_loop::EventLoopBuilder;
use tracing::Level;
use tracing::event;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod api;
mod device;
mod errors;
mod events;
mod gui;
mod mouse_hotkeys;
mod runtime;
mod state;
use device::commands;
use state::AppState;

// Returns "n", "s", "w", "e", "ne", "nw", "se", "sw" if the mouse is at a
// screen edge/corner where it cannot move further in that direction across
// any of the displays. Returns None otherwise.
fn find_screen_edge(displays: &[DisplayInfo], x: i32, y: i32) -> Option<&'static str> {
  let in_display = |px: i32, py: i32| -> bool {
    displays.iter().any(|d| {
      let dw = d.width as i32;
      let dh = d.height as i32;
      px >= d.x && px < d.x + dw && py >= d.y && py < d.y + dh
    })
  };

  if !in_display(x, y) {
    return None;
  }

  let at_left = !in_display(x - 1, y);
  let at_right = !in_display(x + 1, y);
  let at_top = !in_display(x, y - 1);
  let at_bottom = !in_display(x, y + 1);

  match (at_top, at_bottom, at_left, at_right) {
    (true, _, true, _) => Some("nw"),
    (true, _, _, true) => Some("ne"),
    (_, true, true, _) => Some("sw"),
    (_, true, _, true) => Some("se"),
    (true, ..) => Some("n"),
    (_, true, ..) => Some("s"),
    (_, _, true, _) => Some("w"),
    (_, _, _, true) => Some("e"),
    _ => None,
  }
}

#[derive(Parser, Debug, PartialEq, Eq)]
#[command(version, about, long_about = None)]
struct Args {
  /// Lua script file or inline Lua code to execute in headless CLI mode.
  /// If omitted (and no subcommand is given), launches the desktop GUI.
  #[arg(short, long)]
  cmd: Option<String>,
  #[arg(long)]
  console: bool,
  #[arg(long)]
  cwd: Option<String>,
  #[command(subcommand)]
  command: Option<CliCommand>,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
enum CliCommand {
  /// Discover connected MSI monitors and print their model, firmware, and current input/KVM.
  Probe {
    /// Output machine-readable JSON instead of a human-readable summary.
    #[arg(long)]
    json: bool,
  },
  /// List all supported MSI monitor UART commands.
  Commands {
    /// Optional category filter (e.g. display, kvm, oled, power, audio, gaming, osd, info).
    #[arg(long)]
    category: Option<String>,
    /// Output machine-readable JSON.
    #[arg(long)]
    json: bool,
  },
  /// Read any feature from the first connected MSI monitor (e.g. `get brightness`).
  Get {
    /// Command name (run `commands` to list all).
    feature: String,
  },
  /// Write any feature on the first connected MSI monitor (e.g. `set brightness 80`).
  Set {
    /// Command name (run `commands` to list all).
    feature: String,
    /// Numeric value to write.
    value: u32,
  },
}

impl Args {
  fn is_cli_mode(&self) -> bool {
    self.cmd.is_some() || self.command.is_some()
  }

  fn for_launch() -> Result<Self, Box<StdError>> {
    if cfg!(target_os = "macos")
      && std::env::args_os().len() == 1
      && std::env::current_exe()?
        .ancestors()
        .nth(3)
        .and_then(std::path::Path::extension)
        .is_some_and(|extension| extension == "app")
    {
      let cwd = format!(
        "{}/Library/Application Support/msi-monitor-ctrl",
        std::env::var("HOME")?
      );
      let config = std::path::Path::new(&cwd).join("config.lua");
      if config.is_file() {
        return Ok(Self {
          cmd: None,
          console: false,
          cwd: Some(cwd),
          command: None,
        });
      }
      return Ok(Self {
        cmd: None,
        console: false,
        cwd: Some(cwd),
        command: None,
      });
    }
    Ok(Self::try_parse()?)
  }
}

impl mlua::UserData for device::MSIDevice {
  // fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
  //   // fields.add_field_method_get("val", |_, this| Ok(this.0));
  //   fields.add_field_method_get("code", |_, this| Ok(Code));
  // }

  fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
    // methods.add_method_mut("get_volume", |_, this, ()| -> Result<u32, mlua::Error> {
    //   let val = this
    //     .get_volume()
    //     .map_err(mlua::ExternalError::into_lua_err)?;
    //   Ok(val)
    // });

    methods.add_method_mut("get_kvm", |_, this, ()| -> Result<u32, mlua::Error> {
      let val = this.get_kvm().map_err(mlua::ExternalError::into_lua_err)?;
      Ok(val)
    });

    methods.add_method_mut("get_input", |_, this, ()| -> Result<u32, mlua::Error> {
      let val = this
        .get_input()
        .map_err(mlua::ExternalError::into_lua_err)?;
      Ok(val)
    });

    // methods.add_method_mut(
    //   "set_volume",
    //   |_, this, level: u8| -> Result<(), mlua::Error> {
    //     this
    //       .set_volume(level)
    //       .map_err(mlua::ExternalError::into_lua_err)?;
    //     Ok(())
    //   },
    // );

    methods.add_method_mut(
      "set_kvm",
      |_, this, position: u8| -> Result<(), mlua::Error> {
        this
          .set_kvm(position)
          .map_err(mlua::ExternalError::into_lua_err)?;
        Ok(())
      },
    );

    methods.add_method_mut(
      "set_input",
      |_, this, position: u8| -> Result<(), mlua::Error> {
        this
          .set_input(position)
          .map_err(mlua::ExternalError::into_lua_err)?;
        Ok(())
      },
    );

    methods.add_method_mut("get_model_id", |_, this, ()| -> Result<u32, mlua::Error> {
      this
        .get_model_id()
        .map_err(mlua::ExternalError::into_lua_err)
    });

    methods.add_method_mut(
      "get_model_name",
      |_, this, ()| -> Result<String, mlua::Error> {
        this
          .get_model_name()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get_fw_version",
      |_, this, ()| -> Result<String, mlua::Error> {
        this
          .get_fw_version()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get_uart_version",
      |_, this, ()| -> Result<u32, mlua::Error> {
        this
          .get_uart_version()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get_panel_name",
      |_, this, ()| -> Result<String, mlua::Error> {
        this
          .get_panel_name()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get",
      |lua, this, feature: String| -> Result<mlua::Value, mlua::Error> {
        match this
          .get_feature(&feature)
          .map_err(mlua::ExternalError::into_lua_err)?
        {
          commands::CommandValue::Int(v) => Ok(mlua::Value::Integer(i64::from(v))),
          commands::CommandValue::Text(s) => Ok(mlua::Value::String(lua.create_string(&s)?)),
        }
      },
    );

    methods.add_method_mut(
      "set",
      |_, this, (feature, value): (String, u32)| -> Result<(), mlua::Error> {
        this
          .set_feature(&feature, value)
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );
  }
}

fn run_probe(json: bool) -> Result<(), Box<StdError>> {
  let probes = device::discover_monitors();
  if json {
    println!("{}", serde_json::to_string_pretty(&probes)?);
    return Ok(());
  }

  if probes.is_empty() {
    println!("No supported MSI USB monitors detected.");
    println!(
      "Tip: make sure the monitor's USB-B upstream or USB-C cable is connected (HDMI/DP alone does not carry USB control)."
    );
    return Ok(());
  }

  for (idx, p) in probes.iter().enumerate() {
    let title = p
      .model_name
      .as_deref()
      .or(p.product_name.as_deref())
      .unwrap_or("MSI Monitor");
    let status = if p.supported {
      "Supported"
    } else {
      "Unresponsive / Unsupported"
    };
    println!(
      "[{}] {} (0x{:04x}:0x{:04x}) — {}",
      idx + 1,
      title,
      p.vendor_id,
      p.product_id,
      status
    );
    if let Some(id) = p.model_id {
      println!("    Model ID:   {id}");
    }
    if let Some(fw) = &p.fw_version {
      println!("    Firmware:   {fw}");
    }
    if let Some(uart) = p.uart_version {
      println!("    UART Ver:   V{uart}");
    }
    if let Some(panel) = &p.panel_name {
      println!("    Panel:      {panel}");
    }
    if let Some(input) = p.current_input {
      let label = p.current_input_label.as_deref().unwrap_or("Unknown");
      println!("    Input:      {input} ({label})");
    }
    if let Some(kvm) = p.current_kvm {
      let label = p.current_kvm_label.as_deref().unwrap_or("Unknown");
      println!("    KVM:        {kvm} ({label})");
    }
    if let Some(err) = &p.error {
      println!("    Error:      {err}");
    }
  }
  Ok(())
}

fn run_cli_script(cmd: &str) -> Result<(), Box<StdError>> {
  let event_loop = EventLoopBuilder::<events::AppEvent>::with_user_event().build();
  let hotkey_proxy = event_loop.create_proxy();
  GlobalHotKeyEvent::set_event_handler(Some(move |event| {
    let _ = hotkey_proxy.send_event(events::AppEvent::Hotkey(event));
  }));

  let lua = Lua::new();

  let hotkeys_manager = GlobalHotKeyManager::new()?;
  let hotplug = Arc::new(Mutex::new(None));

  let hotplug_proxy = event_loop.create_proxy();
  std::thread::spawn(move || {
    let watch = nusb::watch_devices().unwrap();
    for event in futures_lite::stream::block_on(watch) {
      if hotplug_proxy
        .send_event(events::AppEvent::Hotplug(event))
        .is_err()
      {
        break;
      }
    }
  });

  use crate::state::WrappedEnigo;
  use crate::state::WrappedHotKeyManager;

  let state = AppState {
    hotkeys: Arc::new(Mutex::new(HashMap::new())),
    mouse_hotkeys: Default::default(),
    hk_manager: Arc::new(Mutex::new(WrappedHotKeyManager(hotkeys_manager))),
    hotplug,
    screen_edge: Arc::new(Mutex::new(None)),
    interval_callbacks: Arc::new(Mutex::new(HashMap::new())),
    devices: Arc::new(Mutex::new(
      nusb::list_devices()
        .wait()
        .map_err(|e| format!("failed to list USB devices: {e}"))?
        .map(|d| (d.id(), d))
        .collect(),
    )),
    enigo: Arc::new(Mutex::new(WrappedEnigo(
      Enigo::new(&Settings::default()).map_err(|e| format!("failed to init Enigo: {e}"))?,
    ))),
  };

  let mouse_proxy = event_loop.create_proxy();
  let mouse_sink: mouse_hotkeys::MouseSink = Arc::new(move |input| {
    let _ = mouse_proxy.send_event(events::AppEvent::MouseInput(input));
  });
  api::register(&lua, state.clone(), mouse_sink, None)?;

  let cmd_path = std::path::Path::new(cmd);
  if cmd_path.is_file() {
    let source = std::fs::read_to_string(cmd_path)
      .map_err(|e| mlua::Error::RuntimeError(format!("could not read '{}': {}", cmd, e)))?;
    lua.load(&source).set_name(cmd).exec()?;
  } else {
    lua.load(cmd).exec()?;
  }

  events::run_loop(event_loop, lua, state)?;
  Ok(())
}

fn run_commands(category: Option<String>, json: bool) -> Result<(), Box<StdError>> {
  let filter = category.map(|c| c.to_ascii_lowercase());
  let list: Vec<_> = commands::COMMANDS
    .iter()
    .filter(|cmd| {
      filter.as_ref().is_none_or(|f| {
        cmd.category.label().to_ascii_lowercase().contains(f)
          || cmd.name.contains(f.as_str())
      })
    })
    .collect();

  if json {
    #[derive(serde::Serialize)]
    struct Row<'a> {
      name: &'a str,
      label: &'a str,
      category: &'a str,
      readable: bool,
      writable: bool,
    }
    let rows: Vec<_> = list
      .iter()
      .map(|c| Row {
        name: c.name,
        label: c.label,
        category: c.category.label(),
        readable: c.is_readable(),
        writable: c.is_writable(),
      })
      .collect();
    println!("{}", serde_json::to_string_pretty(&rows)?);
    return Ok(());
  }

  for cmd in list {
    let rw = match (cmd.is_readable(), cmd.is_writable()) {
      (true, true) => "RW",
      (true, false) => "R ",
      (false, true) => " W",
      (false, false) => "  ",
    };
    println!(
      "{:<36} [{}]  {:<15}  {}",
      cmd.name,
      rw,
      cmd.category.label(),
      cmd.label
    );
  }
  Ok(())
}

fn open_first_msi_monitor() -> Result<device::MSIDevice, Box<StdError>> {
  let usb = device::list_usb_devices()?;
  let mon = usb
    .into_iter()
    .find(|d| d.is_known_msi)
    .ok_or("No supported MSI USB monitor detected")?;
  device::MSIDevice::open(mon.vendor_id, mon.product_id)
}

fn run_get(feature: &str) -> Result<(), Box<StdError>> {
  let mut dev = open_first_msi_monitor()?;
  let value = dev.get_feature(feature)?;
  println!("{value}");
  Ok(())
}

fn run_set(feature: &str, value: u32) -> Result<(), Box<StdError>> {
  let mut dev = open_first_msi_monitor()?;
  dev.set_feature(feature, value)?;
  println!("Set {feature} = {value}");
  Ok(())
}

fn run() -> Result<(), Box<StdError>> {
  let args = Args::for_launch()?;

  if let Some(cwd) = &args.cwd {
    std::env::set_current_dir(cwd)?;
  }

  #[cfg(target_os = "windows")]
  if args.console {
    unsafe {
      windows::Win32::System::Console::AllocConsole()?;
    }
  } else if args.is_cli_mode() {
    unsafe {
      let _ = windows::Win32::System::Console::AttachConsole(
        windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
      );
    }
  }

  match args.command {
    Some(CliCommand::Probe {
      json,
    }) => run_probe(json),
    Some(CliCommand::Commands {
      category,
      json,
    }) => run_commands(category, json),
    Some(CliCommand::Get {
      feature,
    }) => run_get(&feature),
    Some(CliCommand::Set {
      feature,
      value,
    }) => run_set(&feature, value),
    None => match args.cmd {
      Some(cmd) => run_cli_script(&cmd),
      None => gui::run_gui(),
    },
  }
}

fn setup_logging() -> Result<(), Box<StdError>> {
  let project_dirs = ProjectDirs::from("com", "kdar", env!("CARGO_CRATE_NAME"))
    .ok_or("could not find project dir")?;
  let config_dir = project_dirs.data_local_dir().to_path_buf();

  let file_appender = tracing_appender::rolling::never(&config_dir, "app.log");

  tracing_subscriber::registry()
    .with(
      tracing_subscriber::fmt::layer()
        .with_writer(file_appender)
        .with_file(true)
        .with_line_number(true)
        .with_ansi(false),
    )
    .with(tracing_subscriber::fmt::layer().pretty())
    .with(
      EnvFilter::builder()
        .with_default_directive(LevelFilter::WARN.into())
        .with_env_var(EnvFilter::DEFAULT_ENV)
        .from_env_lossy(),
    )
    .init();

  Ok(())
}

fn main() {
  if let Err(err) = setup_logging() {
    if std::io::stdout().is_terminal() {
      event!(
        Level::ERROR,
        error = err.to_string(),
        "Could not setup logging"
      );
    } else {
      let dialog = MessageDialog::new()
        .set_title("Error")
        .set_description(format!("Could not setup logging: {}", err))
        .set_buttons(MessageButtons::Ok)
        .set_level(MessageLevel::Error);
      dialog.show();
    }
  }

  if let Err(err) = run() {
    let dialog = MessageDialog::new()
      .set_title("Error")
      .set_description(format!("Error: {}", err))
      .set_buttons(MessageButtons::Ok)
      .set_level(MessageLevel::Error);
    dialog.show();
    event!(Level::ERROR, error = err.to_string());
  }
}

#[cfg(test)]
mod cli_tests;
