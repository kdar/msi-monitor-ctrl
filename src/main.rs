#![cfg_attr(
  all(not(debug_assertions), target_os = "windows"),
  windows_subsystem = "windows"
)]

use std::collections::HashMap;
use std::io::IsTerminal;
use std::sync::Arc;
use std::sync::Mutex;

use clap::Parser;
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
mod mouse_hotkeys;
mod state;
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

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
  #[arg(short, long)]
  cmd: String,
  #[arg(long)]
  console: bool,
  #[arg(long)]
  cwd: Option<String>,
}

impl Args {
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
      if !config.is_file() {
        return Err(format!("Create your Lua configuration at {}", config.display()).into());
      }
      return Ok(Self {
        cmd: "config.lua".into(),
        console: false,
        cwd: Some(cwd),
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
  }
}

fn run() -> Result<(), Box<StdError>> {
  // let _ = std::process::Command::new("cmd.exe")
  //   .arg("/c")
  //   .arg("pause")
  //   .status();

  // use ddc::Ddc;
  // use ddc_winapi::Monitor;
  // for mut ddc in Monitor::enumerate().unwrap() {
  //   println!("{}", ddc.description());
  //   let s = ddc.capabilities_string().unwrap();
  //   println!("{}", String::from_utf8_lossy(&s));
  //   let v = ddc.get_vcp_feature(0xe3).unwrap();
  //   println!("{:?}", v);
  // }

  // let mut dev = device::MSIDevice::open(0x1462, 0x3fa4)?;
  // dev.test()?;

  // return Ok(());

  let args = Args::for_launch()?;

  if let Some(cwd) = args.cwd {
    std::env::set_current_dir(cwd)?;
  }

  #[cfg(target_os = "windows")]
  if args.console {
    unsafe {
      windows::Win32::System::Console::AllocConsole()?;
    }
  }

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

  api::register(&lua, state.clone(), event_loop.create_proxy())?;

  let cmd_path = std::path::Path::new(&args.cmd);
  if cmd_path.is_file() {
    let source = std::fs::read_to_string(cmd_path)
      .map_err(|e| mlua::Error::RuntimeError(format!("could not read '{}': {}", args.cmd, e)))?;
    lua.load(&source).set_name(&args.cmd).exec()?;
  } else {
    lua.load(&args.cmd).exec()?;
  }

  events::run_loop(event_loop, lua, state)?;
  Ok(())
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
        .with_default_directive(LevelFilter::DEBUG.into())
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
