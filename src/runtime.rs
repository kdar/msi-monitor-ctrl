use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use device_query::DeviceQuery;
use display_info::DisplayInfo;
use enigo::Direction;
use enigo::Enigo;
use enigo::Key;
use enigo::Keyboard;
use enigo::Settings;
use global_hotkey::GlobalHotKeyEvent;
use global_hotkey::GlobalHotKeyManager;
use global_hotkey::HotKeyState;
use mlua::Lua;
use mouse_position::mouse_position::Mouse as MousePos;
use nusb::MaybeFuture;
use nusb::hotplug::HotplugEvent;

use crate::api;
use crate::find_screen_edge;
use crate::mouse_hotkeys::MouseInput;
use crate::mouse_hotkeys::MouseSink;
use crate::state::AppState;
use crate::state::WrappedEnigo;
use crate::state::WrappedHotKeyManager;

const SCREEN_EDGE_INTERVAL: Duration = Duration::from_millis(50);
const AUTO_RELOAD_INTERVAL: Duration = Duration::from_millis(750);
const MAX_LOGS: usize = 500;

const MODIFIER_RELEASES: &[(device_query::Keycode, Key)] = &[
  (device_query::Keycode::LAlt, Key::Alt),
  #[cfg(target_os = "windows")]
  (device_query::Keycode::RAlt, Key::RMenu),
  #[cfg(target_os = "macos")]
  (device_query::Keycode::RAlt, Key::ROption),
  #[cfg(all(unix, not(target_os = "macos")))]
  (device_query::Keycode::RAlt, Key::Alt),
  (device_query::Keycode::LControl, Key::LControl),
  (device_query::Keycode::RControl, Key::RControl),
  (device_query::Keycode::LShift, Key::LShift),
  (device_query::Keycode::RShift, Key::RShift),
  (device_query::Keycode::LMeta, Key::Meta),
  #[cfg(target_os = "windows")]
  (device_query::Keycode::RMeta, Key::RWin),
  #[cfg(target_os = "macos")]
  (device_query::Keycode::RMeta, Key::RCommand),
  #[cfg(all(unix, not(target_os = "macos")))]
  (device_query::Keycode::RMeta, Key::Meta),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
  Event,
  Lua,
  Error,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
  pub timestamp_secs: u64,
  pub kind: LogKind,
  pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptStatus {
  NoScript,
  Running,
  Paused,
  Error(String),
}

#[derive(Clone, Debug)]
pub struct RuntimeSnapshot {
  pub script_path: Option<PathBuf>,
  pub status: ScriptStatus,
  pub hotkeys: Vec<String>,
  pub mouse_hotkeys: Vec<String>,
  pub has_hotplug: bool,
  pub has_screen_edge: bool,
  pub interval_count: usize,
  pub last_usb_event: Option<String>,
  pub revision: u64,
}

impl Default for RuntimeSnapshot {
  fn default() -> Self {
    Self {
      script_path: None,
      status: ScriptStatus::NoScript,
      hotkeys: Vec::new(),
      mouse_hotkeys: Vec::new(),
      has_hotplug: false,
      has_screen_edge: false,
      interval_count: 0,
      last_usb_event: None,
      revision: 0,
    }
  }
}

pub enum RuntimeCommand {
  Load(Option<PathBuf>),
  Reload,
  SetPaused(bool),
  SetAutoReload(bool),
  Shutdown,
}

enum WorkerMsg {
  Command(RuntimeCommand),
  Hotkey(GlobalHotKeyEvent),
  Mouse(MouseInput),
  Hotplug(HotplugEvent),
}

#[derive(Clone)]
pub struct RuntimeHandle {
  tx: mpsc::Sender<WorkerMsg>,
  snapshot: Arc<Mutex<RuntimeSnapshot>>,
  logs: Arc<Mutex<VecDeque<LogEntry>>>,
}

impl RuntimeHandle {
  pub fn start(
    initial_script: Option<PathBuf>,
    auto_reload: bool,
  ) -> Result<Self, Box<crate::errors::StdError>> {
    // On non-Windows platforms, GlobalHotKeyManager must be created on the main
    // thread. On Windows, RegisterHotKey is thread-affine, so we create it on
    // the worker thread and pump its Win32 message queue there.
    #[cfg(not(target_os = "windows"))]
    let hk_manager = Some(Arc::new(Mutex::new(WrappedHotKeyManager(
      GlobalHotKeyManager::new()?,
    ))));
    #[cfg(target_os = "windows")]
    let hk_manager: Option<Arc<Mutex<WrappedHotKeyManager>>> = None;

    let (tx, rx) = mpsc::channel::<WorkerMsg>();

    let hotkey_tx = tx.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event| {
      let _ = hotkey_tx.send(WorkerMsg::Hotkey(event));
    }));

    let hotplug_tx = tx.clone();
    thread::Builder::new()
      .name("msi-hotplug".into())
      .spawn(move || {
        if let Ok(watch) = nusb::watch_devices() {
          for event in futures_lite::stream::block_on(watch) {
            if hotplug_tx.send(WorkerMsg::Hotplug(event)).is_err() {
              break;
            }
          }
        }
      })?;

    let snapshot = Arc::new(Mutex::new(RuntimeSnapshot::default()));
    let logs = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOGS)));

    let worker_tx = tx.clone();
    let worker_snapshot = Arc::clone(&snapshot);
    let worker_logs = Arc::clone(&logs);

    thread::Builder::new()
      .name("msi-lua-runtime".into())
      .spawn(move || {
        run_worker(
          rx,
          worker_tx,
          hk_manager,
          worker_snapshot,
          worker_logs,
          initial_script,
          auto_reload,
        );
      })?;

    Ok(Self {
      tx,
      snapshot,
      logs,
    })
  }

  pub fn load_script(&self, path: Option<PathBuf>) {
    let _ = self.tx.send(WorkerMsg::Command(RuntimeCommand::Load(path)));
  }

  pub fn reload(&self) {
    let _ = self.tx.send(WorkerMsg::Command(RuntimeCommand::Reload));
  }

  pub fn set_paused(&self, paused: bool) {
    let _ = self
      .tx
      .send(WorkerMsg::Command(RuntimeCommand::SetPaused(paused)));
  }

  pub fn set_auto_reload(&self, enabled: bool) {
    let _ = self
      .tx
      .send(WorkerMsg::Command(RuntimeCommand::SetAutoReload(enabled)));
  }

  pub fn shutdown(&self) {
    let _ = self.tx.send(WorkerMsg::Command(RuntimeCommand::Shutdown));
  }

  pub fn snapshot(&self) -> RuntimeSnapshot {
    self.snapshot.lock().unwrap().clone()
  }

  pub fn logs(&self) -> Vec<LogEntry> {
    self.logs.lock().unwrap().iter().cloned().collect()
  }

  pub fn clear_logs(&self) {
    self.logs.lock().unwrap().clear();
    let mut snap = self.snapshot.lock().unwrap();
    snap.revision = snap.revision.wrapping_add(1);
  }

  pub fn push_log(&self, kind: LogKind, message: impl Into<String>) {
    record_log(&self.logs, &self.snapshot, kind, message.into());
  }
}

fn record_log(
  logs: &Arc<Mutex<VecDeque<LogEntry>>>,
  snapshot: &Arc<Mutex<RuntimeSnapshot>>,
  kind: LogKind,
  message: String,
) {
  let timestamp_secs = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .unwrap_or_default()
    .as_secs();
  {
    let mut guard = logs.lock().unwrap();
    guard.push_back(LogEntry {
      timestamp_secs,
      kind,
      message,
    });
    while guard.len() > MAX_LOGS {
      guard.pop_front();
    }
  }
  let mut snap = snapshot.lock().unwrap();
  snap.revision = snap.revision.wrapping_add(1);
}

fn clear_registrations(state: &AppState) {
  // Unregister all global hotkeys before dropping Lua callbacks.
  let registered: Vec<_> = {
    let mut hk = state.hotkeys.lock().unwrap();
    let keys = hk.keys().copied().collect();
    hk.clear();
    keys
  };
  if !registered.is_empty() {
    let mgr = state.hk_manager.lock().unwrap();
    let _ = mgr.0.unregister_all(&registered);
  }
  state.mouse_hotkeys.lock().unwrap().clear();
  *state.hotplug.lock().unwrap() = None;
  *state.screen_edge.lock().unwrap() = None;
  state.interval_callbacks.lock().unwrap().clear();
}

fn sync_snapshot(
  snapshot: &Arc<Mutex<RuntimeSnapshot>>,
  state: &AppState,
  script_path: &Option<PathBuf>,
  status: ScriptStatus,
  last_usb_event: Option<String>,
) {
  let mut hotkeys: Vec<String> = state
    .hotkeys
    .lock()
    .unwrap()
    .values()
    .map(|(name, _)| name.clone())
    .collect();
  hotkeys.sort();

  let mouse_hotkeys = state.mouse_hotkeys.lock().unwrap().names();
  let has_hotplug = state.hotplug.lock().unwrap().is_some();
  let has_screen_edge = state.screen_edge.lock().unwrap().is_some();
  let interval_count = state.interval_callbacks.lock().unwrap().len();

  let mut snap = snapshot.lock().unwrap();
  snap.script_path = script_path.clone();
  snap.status = status;
  snap.hotkeys = hotkeys;
  snap.mouse_hotkeys = mouse_hotkeys;
  snap.has_hotplug = has_hotplug;
  snap.has_screen_edge = has_screen_edge;
  snap.interval_count = interval_count;
  if let Some(ev) = last_usb_event {
    snap.last_usb_event = Some(ev);
  }
  snap.revision = snap.revision.wrapping_add(1);
}

fn load_lua_script(
  path: &Option<PathBuf>,
  state: &AppState,
  mouse_sink: &MouseSink,
  logs: &Arc<Mutex<VecDeque<LogEntry>>>,
  snapshot: &Arc<Mutex<RuntimeSnapshot>>,
  paused: bool,
) -> (Option<Lua>, ScriptStatus, Option<SystemTime>) {
  clear_registrations(state);

  let Some(path) = path else {
    return (None, ScriptStatus::NoScript, None);
  };

  if !path.is_file() {
    let msg = format!("Script file not found: {}", path.display());
    record_log(logs, snapshot, LogKind::Error, msg.clone());
    return (None, ScriptStatus::Error(msg), None);
  }

  let mtime = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
  let source = match std::fs::read_to_string(path) {
    Ok(s) => s,
    Err(err) => {
      let msg = format!("Could not read {}: {err}", path.display());
      record_log(logs, snapshot, LogKind::Error, msg.clone());
      return (None, ScriptStatus::Error(msg), mtime);
    },
  };

  let lua = Lua::new();
  let last_lua_msg = Arc::new(Mutex::new(None::<String>));
  let logs_clone = Arc::clone(logs);
  let snap_clone = Arc::clone(snapshot);
  let last_msg_clone = Arc::clone(&last_lua_msg);
  let print_sink: api::LuaPrintSink = Arc::new(move |msg| {
    let is_error = msg.starts_with("[msgbox:error]") || msg.starts_with("ERROR:");
    if is_error {
      *last_msg_clone.lock().unwrap() = Some(msg.clone());
    }
    record_log(
      &logs_clone,
      &snap_clone,
      if is_error { LogKind::Error } else { LogKind::Lua },
      msg,
    );
  });

  if let Err(err) = api::register(&lua, state.clone(), Arc::clone(mouse_sink), Some(print_sink)) {
    let msg = format!("Failed to initialize Lua API: {err}");
    record_log(logs, snapshot, LogKind::Error, msg.clone());
    return (None, ScriptStatus::Error(msg), mtime);
  }

  // In GUI mode, prevent scripts from killing the whole GUI via os.exit().
  // Do NOT throw a Lua error here, because scripts often call os.exit() inside
  // an xpcall error handler and throwing would recurse infinitely.
  let exited = Arc::new(AtomicBool::new(false));
  let exited_flag = Arc::clone(&exited);
  let logs_exit = Arc::clone(logs);
  let snap_exit = Arc::clone(snapshot);
  if let Ok(os_table) = lua.globals().get::<mlua::Table>("os")
    && let Ok(safe_exit) = lua.create_function(move |_, code: Option<i32>| -> mlua::Result<()> {
      exited_flag.store(true, Ordering::Relaxed);
      record_log(
        &logs_exit,
        &snap_exit,
        LogKind::Error,
        format!("Script called os.exit({}) (intercepted in GUI mode)", code.unwrap_or(0)),
      );
      Ok(())
    })
  {
    let _ = os_table.set("exit", safe_exit);
  }

  let script_name = path.to_string_lossy().into_owned();
  if let Err(err) = lua.load(&source).set_name(&script_name).exec() {
    clear_registrations(state);
    let msg = format!("{err}");
    record_log(logs, snapshot, LogKind::Error, format!("Script error: {msg}"));
    return (None, ScriptStatus::Error(msg), mtime);
  }

  if exited.load(Ordering::Relaxed) {
    clear_registrations(state);
    let msg = last_lua_msg
      .lock()
      .unwrap()
      .clone()
      .unwrap_or_else(|| "Script called os.exit() during startup".into());
    return (None, ScriptStatus::Error(msg), mtime);
  }

  record_log(
    logs,
    snapshot,
    LogKind::Event,
    format!("Loaded script: {}", path.display()),
  );
  let status = if paused {
    ScriptStatus::Paused
  } else {
    ScriptStatus::Running
  };
  (Some(lua), status, mtime)
}

#[cfg(target_os = "windows")]
fn pump_windows_messages() {
  use windows::Win32::UI::WindowsAndMessaging::DispatchMessageW;
  use windows::Win32::UI::WindowsAndMessaging::MSG;
  use windows::Win32::UI::WindowsAndMessaging::PM_REMOVE;
  use windows::Win32::UI::WindowsAndMessaging::PeekMessageW;
  use windows::Win32::UI::WindowsAndMessaging::TranslateMessage;

  unsafe {
    let mut msg = MSG::default();
    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
      let _ = TranslateMessage(&msg);
      DispatchMessageW(&msg);
    }
  }
}

fn run_worker(
  rx: mpsc::Receiver<WorkerMsg>,
  tx: mpsc::Sender<WorkerMsg>,
  hk_manager: Option<Arc<Mutex<WrappedHotKeyManager>>>,
  snapshot: Arc<Mutex<RuntimeSnapshot>>,
  logs: Arc<Mutex<VecDeque<LogEntry>>>,
  mut script_path: Option<PathBuf>,
  mut auto_reload: bool,
) {
  let hk_manager = match hk_manager {
    Some(m) => m,
    None => match GlobalHotKeyManager::new() {
      Ok(m) => Arc::new(Mutex::new(WrappedHotKeyManager(m))),
      Err(err) => {
        record_log(
          &logs,
          &snapshot,
          LogKind::Error,
          format!("Failed to initialize GlobalHotKeyManager: {err}"),
        );
        return;
      },
    },
  };

  let devices = nusb::list_devices()
    .wait()
    .map(|iter| iter.map(|d| (d.id(), d)).collect())
    .unwrap_or_default();

  let enigo = match Enigo::new(&Settings::default()) {
    Ok(e) => e,
    Err(err) => {
      record_log(
        &logs,
        &snapshot,
        LogKind::Error,
        format!("Failed to initialize Enigo: {err}"),
      );
      return;
    },
  };

  let state = AppState {
    hotkeys: Arc::new(Mutex::new(HashMap::new())),
    mouse_hotkeys: Default::default(),
    hk_manager,
    hotplug: Arc::new(Mutex::new(None)),
    screen_edge: Arc::new(Mutex::new(None)),
    interval_callbacks: Arc::new(Mutex::new(HashMap::new())),
    devices: Arc::new(Mutex::new(devices)),
    enigo: Arc::new(Mutex::new(WrappedEnigo(enigo))),
  };

  let mouse_tx = tx.clone();
  let mouse_sink: MouseSink = Arc::new(move |input| {
    let _ = mouse_tx.send(WorkerMsg::Mouse(input));
  });

  let mut paused = false;
  let (mut _lua, mut status, mut last_mtime) =
    load_lua_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
  sync_snapshot(&snapshot, &state, &script_path, status.clone(), None);

  let mut last_screen_edge: Option<&'static str> = None;
  let mut last_edge_check = Instant::now();
  let mut last_reload_check = Instant::now();
  let mut cached_displays: Vec<DisplayInfo> = Vec::new();
  let mut last_displays_refresh: Option<Instant> = None;

  loop {
    #[cfg(target_os = "windows")]
    pump_windows_messages();

    let wait = Duration::from_millis(50);
    match rx.recv_timeout(wait) {
      Ok(WorkerMsg::Command(cmd)) => match cmd {
        RuntimeCommand::Load(new_path) => {
          script_path = new_path;
          let (lua, new_status, mtime) =
            load_lua_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
          _lua = lua;
          status = new_status;
          last_mtime = mtime;
          sync_snapshot(&snapshot, &state, &script_path, status.clone(), None);
        },
        RuntimeCommand::Reload => {
          let (lua, new_status, mtime) =
            load_lua_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
          _lua = lua;
          status = new_status;
          last_mtime = mtime;
          sync_snapshot(&snapshot, &state, &script_path, status.clone(), None);
        },
        RuntimeCommand::SetPaused(p) => {
          paused = p;
          if matches!(status, ScriptStatus::Running | ScriptStatus::Paused) {
            status = if paused {
              ScriptStatus::Paused
            } else {
              ScriptStatus::Running
            };
          }
          record_log(
            &logs,
            &snapshot,
            LogKind::Event,
            if paused {
              "Script paused".into()
            } else {
              "Script resumed".into()
            },
          );
          sync_snapshot(&snapshot, &state, &script_path, status.clone(), None);
        },
        RuntimeCommand::SetAutoReload(enabled) => {
          auto_reload = enabled;
        },
        RuntimeCommand::Shutdown => {
          clear_registrations(&state);
          break;
        },
      },
      Ok(WorkerMsg::Hotkey(hk_event)) => {
        if paused || hk_event.state != HotKeyState::Released {
          continue;
        }
        let matched = {
          let hk = state.hotkeys.lock().unwrap();
          hk.iter()
            .find(|(k, _)| k.id() == hk_event.id())
            .map(|(k, (name, cb))| (k.to_string(), name.clone(), cb.clone()))
        };
        if let Some((hk_str, name, cb)) = matched {
          record_log(&logs, &snapshot, LogKind::Event, format!("Hotkey: {name}"));
          if let Err(err) = cb.call::<()>((hk_str,)) {
            record_log(
              &logs,
              &snapshot,
              LogKind::Error,
              format!("Hotkey callback error ({name}): {err}"),
            );
          }
        }
      },
      Ok(WorkerMsg::Mouse(input)) => {
        if paused {
          continue;
        }
        let binding = state.mouse_hotkeys.lock().unwrap().on_input(input);
        if let Some((name, cb)) = binding {
          record_log(
            &logs,
            &snapshot,
            LogKind::Event,
            format!("Mouse hotkey: {name}"),
          );
          if let Err(err) = cb.call::<()>(name.clone()) {
            record_log(
              &logs,
              &snapshot,
              LogKind::Error,
              format!("Mouse hotkey error ({name}): {err}"),
            );
          }
        }
      },
      Ok(WorkerMsg::Hotplug(hotplug_event)) => {
        if let HotplugEvent::Connected(_) = hotplug_event {
          let device_state = device_query::DeviceState::new();
          let keys = device_state.get_keys();
          let mut enigo = state.enigo.lock().unwrap();
          for (dq_key, enigo_key) in MODIFIER_RELEASES {
            if keys.contains(dq_key) {
              let _ = enigo.0.key(*enigo_key, Direction::Release);
            }
          }
        }

        let summary = match &hotplug_event {
          HotplugEvent::Connected(d) => format!(
            "USB connected: 0x{:04x}:0x{:04x} ({})",
            d.vendor_id(),
            d.product_id(),
            d.product_string().unwrap_or("Unknown")
          ),
          HotplugEvent::Disconnected(id) => {
            let devices = state.devices.lock().unwrap();
            if let Some(d) = devices.get(id) {
              format!(
                "USB disconnected: 0x{:04x}:0x{:04x} ({})",
                d.vendor_id(),
                d.product_id(),
                d.product_string().unwrap_or("Unknown")
              )
            } else {
              "USB device disconnected".into()
            }
          },
        };
        record_log(&logs, &snapshot, LogKind::Event, summary.clone());

        let cb = if paused {
          None
        } else {
          state.hotplug.lock().unwrap().clone()
        };

        match hotplug_event {
          HotplugEvent::Connected(d) => {
            if let Some(cb) = cb
              && let Err(err) = cb.call::<()>(("connected", d.vendor_id(), d.product_id()))
            {
              record_log(
                &logs,
                &snapshot,
                LogKind::Error,
                format!("Hotplug connected error: {err}"),
              );
            }
            state.devices.lock().unwrap().insert(d.id(), d);
          },
          HotplugEvent::Disconnected(id) => {
            let removed = state.devices.lock().unwrap().remove(&id);
            if let Some(d) = removed
              && let Some(cb) = cb
              && let Err(err) = cb.call::<()>(("disconnected", d.vendor_id(), d.product_id()))
            {
              record_log(
                &logs,
                &snapshot,
                LogKind::Error,
                format!("Hotplug disconnected error: {err}"),
              );
            }
          },
        }
        sync_snapshot(&snapshot, &state, &script_path, status.clone(), Some(summary));
      },
      Err(mpsc::RecvTimeoutError::Timeout) => {},
      Err(mpsc::RecvTimeoutError::Disconnected) => {
        clear_registrations(&state);
        break;
      },
    }

    // Periodic checks: auto-reload on save, screen edge, and Lua intervals.
    if auto_reload
      && last_reload_check.elapsed() >= AUTO_RELOAD_INTERVAL
      && let Some(path) = &script_path
    {
      last_reload_check = Instant::now();
      let current_mtime = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
      if current_mtime.is_some() && current_mtime != last_mtime {
        record_log(
          &logs,
          &snapshot,
          LogKind::Event,
          "Detected script change — auto-reloading".into(),
        );
        let (lua, new_status, mtime) =
          load_lua_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
        _lua = lua;
        status = new_status;
        last_mtime = mtime;
        sync_snapshot(&snapshot, &state, &script_path, status.clone(), None);
      }
    }

    if !paused {
      if state.screen_edge.lock().unwrap().is_some()
        && last_edge_check.elapsed() >= SCREEN_EDGE_INTERVAL
      {
        last_edge_check = Instant::now();
        let needs_refresh =
          last_displays_refresh.is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
        if needs_refresh {
          if let Ok(d) = DisplayInfo::all() {
            cached_displays = d;
          }
          last_displays_refresh = Some(Instant::now());
        }

        let edge = match MousePos::get_mouse_position() {
          MousePos::Position {
            x,
            y,
          } => find_screen_edge(&cached_displays, x, y),
          MousePos::Error => None,
        };
        if edge != last_screen_edge {
          if let Some(e) = edge
            && let Some(cb) = state.screen_edge.lock().unwrap().as_ref().cloned()
          {
            record_log(&logs, &snapshot, LogKind::Event, format!("Screen edge: {e}"));
            if let Err(err) = cb.call::<()>((e,)) {
              record_log(
                &logs,
                &snapshot,
                LogKind::Error,
                format!("Screen edge error: {err}"),
              );
            }
          }
          last_screen_edge = edge;
        }
      }

      if let Ok(mut ic) = state.interval_callbacks.lock() {
        for (callback, (lo, hi), deadline) in ic.values_mut() {
          if Instant::now() >= *deadline {
            if let Err(err) = callback.call::<()>(()) {
              record_log(
                &logs,
                &snapshot,
                LogKind::Error,
                format!("Interval callback error: {err}"),
              );
            }
            let interval = rand::random_range(*lo..=*hi);
            *deadline = Instant::now() + Duration::from_millis(interval);
          }
        }
      }
    }
  }
}
