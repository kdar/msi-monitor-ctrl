use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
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
use mouse_position::mouse_position::Mouse as MousePos;
use nusb::MaybeFuture;
use nusb::hotplug::HotplugEvent;

use crate::find_screen_edge;
use crate::mouse_hotkeys::MouseInput;
use crate::mouse_hotkeys::MouseSink;
use crate::scripting::Script;
use crate::state::AppState;
use crate::state::WrappedEnigo;
use crate::state::WrappedHotKeyManager;

const SCREEN_EDGE_INTERVAL: Duration = Duration::from_millis(50);
const AUTO_RELOAD_INTERVAL: Duration = Duration::from_millis(750);
const MAX_LOGS: usize = 500;

#[cfg(all(test, target_os = "windows"))]
mod script_tests;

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
  Script,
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
  Exited(i32),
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
      .name("msi-script-runtime".into())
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
  let interval_count = state.intervals.len();

  let mut snap = snapshot.lock().unwrap();
  if snap.script_path == *script_path
    && snap.status == status
    && snap.hotkeys == hotkeys
    && snap.mouse_hotkeys == mouse_hotkeys
    && snap.has_hotplug == has_hotplug
    && snap.has_screen_edge == has_screen_edge
    && snap.interval_count == interval_count
    && last_usb_event.as_ref().is_none_or(|event| snap.last_usb_event.as_ref() == Some(event))
  {
    return;
  }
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

fn finish_script(
  script: Script,
  code: i32,
  state: &AppState,
  logs: &Arc<Mutex<VecDeque<LogEntry>>>,
  snapshot: &Arc<Mutex<RuntimeSnapshot>>,
) -> ScriptStatus {
  state.clear_registrations();
  drop(script);
  let kind = if code == 0 { LogKind::Event } else { LogKind::Error };
  record_log(logs, snapshot, kind, format!("Script exited with code {code}"));
  ScriptStatus::Exited(code)
}

fn load_script(
  path: &Option<PathBuf>,
  state: &AppState,
  mouse_sink: &MouseSink,
  logs: &Arc<Mutex<VecDeque<LogEntry>>>,
  snapshot: &Arc<Mutex<RuntimeSnapshot>>,
  paused: bool,
) -> (Option<Script>, ScriptStatus, Option<SystemTime>) {
  state.clear_registrations();

  let Some(path) = path else {
    return (None, ScriptStatus::NoScript, None);
  };

  if !path.is_file() {
    let msg = format!("Script file not found: {}", path.display());
    record_log(logs, snapshot, LogKind::Error, msg.clone());
    return (None, ScriptStatus::Error(msg), None);
  }

  let mtime = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
  let logs_clone = Arc::clone(logs);
  let snap_clone = Arc::clone(snapshot);
  let script = match Script::load_desktop(
    path,
    state,
    mouse_sink,
    Arc::new(move |message, is_error| {
      let kind = if is_error {
        LogKind::Error
      } else {
        LogKind::Script
      };
      record_log(&logs_clone, &snap_clone, kind, message);
    }),
  ) {
    Ok(script) => script,
    Err(error) => {
      state.clear_registrations();
      if let Some(message) = error.log_message {
        record_log(logs, snapshot, LogKind::Error, message);
      }
      return (None, ScriptStatus::Error(error.message), mtime);
    },
  };

  record_log(
    logs,
    snapshot,
    LogKind::Event,
    format!("Loaded script: {}", path.display()),
  );
  if let Some(code) = script.exit_code() {
    let status = finish_script(script, code, state, logs, snapshot);
    return (None, status, mtime);
  }
  let status = if paused {
    ScriptStatus::Paused
  } else {
    ScriptStatus::Running
  };
  (Some(script), status, mtime)
}

#[cfg(target_os = "macos")]
fn pump_macos_events() {
  use core_foundation::runloop::CFRunLoopRunInMode;
  use core_foundation::runloop::kCFRunLoopDefaultMode;
  unsafe {
    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.0, 1);
  }
}

pub fn run_cli(cmd: &str) -> Result<(), Box<crate::errors::StdError>> {
  let (tx, rx) = mpsc::channel::<WorkerMsg>();

  let hotkey_tx = tx.clone();
  GlobalHotKeyEvent::set_event_handler(Some(move |event| {
    let _ = hotkey_tx.send(WorkerMsg::Hotkey(event));
  }));

  let hotkeys_manager = GlobalHotKeyManager::new()?;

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

  let state = AppState {
    hotkeys: Arc::new(Mutex::new(HashMap::new())),
    mouse_hotkeys: Default::default(),
    hk_manager: Arc::new(Mutex::new(WrappedHotKeyManager(hotkeys_manager))),
    hotplug: Arc::new(Mutex::new(None)),
    screen_edge: Arc::new(Mutex::new(None)),
    intervals: Default::default(),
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

  let mouse_tx = tx.clone();
  let mouse_sink: MouseSink = Arc::new(move |input| {
    let _ = mouse_tx.send(WorkerMsg::Mouse(input));
  });

  let script = crate::scripting::load_cli(cmd, &state, &mouse_sink)?;
  if let Some(code) = script.exit_code() {
    state.clear_registrations();
    drop(script);
    std::process::exit(code);
  }
  if !script.run_loop_requested() {
    return Ok(());
  }

  tracing::info!("starting main loop");
  let mut last_screen_edge: Option<&'static str> = None;
  let mut last_edge_check = Instant::now();
  let mut cached_displays: Vec<DisplayInfo> = Vec::new();
  let mut last_displays_refresh: Option<Instant> = None;

  loop {
    #[cfg(target_os = "windows")]
    pump_windows_messages();
    #[cfg(target_os = "macos")]
    pump_macos_events();

    match rx.recv_timeout(Duration::from_millis(50)) {
      Ok(WorkerMsg::Hotkey(hk_event)) => {
        if hk_event.state == HotKeyState::Released {
          let binding = state
            .hotkeys
            .lock()
            .unwrap()
            .iter()
            .find(|(key, _)| key.id() == hk_event.id())
            .map(|(key, (_, callback))| (key.to_string(), callback.clone()));
          if let Some((key, callback)) = binding
            && let Err(err) = callback(key)
          {
            tracing::error!("hotkey callback: {err}");
          }
        }
      },
      Ok(WorkerMsg::Mouse(input)) => {
        let binding = state.mouse_hotkeys.lock().unwrap().on_input(input);
        if let Some((name, callback)) = binding
          && let Err(err) = callback(name)
        {
          tracing::error!("mouse hotkey callback: {err}");
        }
      },
      Ok(WorkerMsg::Hotplug(hotplug_event)) => {
        let hotplug = state.hotplug.lock().unwrap().clone();
        if let HotplugEvent::Connected(_) = hotplug_event {
          let device_state = device_query::DeviceState::new();
          let keys = device_state.get_keys();
          let mut enigo = state.enigo.lock().unwrap();
          for (dq_key, enigo_key) in MODIFIER_RELEASES {
            if keys.contains(dq_key)
              && let Err(e) = enigo.0.key(*enigo_key, Direction::Release)
            {
              tracing::error!("simulate key release {enigo_key:?}: {e}");
            }
          }
        }
        match hotplug_event {
          HotplugEvent::Connected(d) => {
            if let Some(cb) = hotplug
              && let Err(err) = cb(("connected", d.vendor_id(), d.product_id()))
            {
              tracing::error!("hotplug connected callback: {err}");
            }
            state.devices.lock().unwrap().insert(d.id(), d);
          },
          HotplugEvent::Disconnected(id) => {
            if let Some(d) = state.devices.lock().unwrap().remove(&id)
              && let Some(cb) = hotplug
              && let Err(err) = cb(("disconnected", d.vendor_id(), d.product_id()))
            {
              tracing::error!("hotplug disconnected callback: {err}");
            }
          },
        }
      },
      Ok(WorkerMsg::Command(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {},
      Err(mpsc::RecvTimeoutError::Disconnected) => break,
    }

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
        let callback = state.screen_edge.lock().unwrap().clone();
        if let Some(e) = edge
          && let Some(cb) = callback
          && let Err(err) = cb(e)
        {
          tracing::error!("screen_edge callback: {err}");
        }
        last_screen_edge = edge;
      }
    }

    let _ = state.intervals.poll(|err| {
      tracing::error!("interval callback: {err}");
    });

    if let Some(code) = script.exit_code() {
      state.clear_registrations();
      drop(script);
      std::process::exit(code);
    }
  }

  Ok(())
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
    intervals: Default::default(),
    devices: Arc::new(Mutex::new(devices)),
    enigo: Arc::new(Mutex::new(WrappedEnigo(enigo))),
  };

  let mouse_tx = tx.clone();
  let mouse_sink: MouseSink = Arc::new(move |input| {
    let _ = mouse_tx.send(WorkerMsg::Mouse(input));
  });

  let mut paused = false;
  let (mut script, mut status, mut last_mtime) =
    load_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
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
          drop(script.take());
          let (loaded, new_status, mtime) =
            load_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
          script = loaded;
          status = new_status;
          last_mtime = mtime;
          sync_snapshot(&snapshot, &state, &script_path, status.clone(), None);
        },
        RuntimeCommand::Reload => {
          drop(script.take());
          let (loaded, new_status, mtime) =
            load_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
          script = loaded;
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
          drop(script.take());
          state.clear_registrations();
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
          if let Err(err) = cb(hk_str) {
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
          if let Err(err) = cb(name.clone()) {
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
              && let Err(err) = cb(("connected", d.vendor_id(), d.product_id()))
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
              && let Err(err) = cb(("disconnected", d.vendor_id(), d.product_id()))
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
        sync_snapshot(
          &snapshot,
          &state,
          &script_path,
          status.clone(),
          Some(summary),
        );
      },
      Err(mpsc::RecvTimeoutError::Timeout) => {},
      Err(mpsc::RecvTimeoutError::Disconnected) => {
        drop(script.take());
        state.clear_registrations();
        break;
      },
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
          let callback = state.screen_edge.lock().unwrap().clone();
          if let Some(e) = edge
            && let Some(cb) = callback
          {
            record_log(
              &logs,
              &snapshot,
              LogKind::Event,
              format!("Screen edge: {e}"),
            );
            if let Err(err) = cb(e) {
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

      state.intervals.poll(|err| {
        record_log(
          &logs,
          &snapshot,
          LogKind::Error,
          format!("Interval callback error: {err}"),
        );
      });
    }
    if let Some(code) = script.as_ref().and_then(Script::exit_code)
      && let Some(script) = script.take()
    {
      status = finish_script(script, code, &state, &logs, &snapshot);
    }
    // Reload after settling any exit requested by the current script.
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
        drop(script.take());
        let (loaded, new_status, mtime) =
          load_script(&script_path, &state, &mouse_sink, &logs, &snapshot, paused);
        script = loaded;
        status = new_status;
        last_mtime = mtime;
      }
    }

    sync_snapshot(&snapshot, &state, &script_path, status.clone(), None);
  }
}
