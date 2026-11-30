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

static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn shutdown_requested() -> bool {
  SHUTDOWN_REQUESTED.load(Ordering::Relaxed)
}

pub fn install_ctrlc_handler() {
  install_ctrlc_handler_with_wake(None);
}

fn install_ctrlc_handler_with_wake(wake_tx: Option<mpsc::Sender<WorkerMsg>>) {
  let _ = ctrlc::set_handler(move || {
    if SHUTDOWN_REQUESTED.swap(true, Ordering::SeqCst) {
      std::process::exit(130);
    }
    if let Some(tx) = &wake_tx {
      let _ = tx.send(WorkerMsg::Command(RuntimeCommand::Shutdown));
    }
  });
}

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
  pub usb_revision: u64,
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
      usb_revision: 0,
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
    && last_usb_event.is_none()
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
    snap.usb_revision = snap.usb_revision.wrapping_add(1);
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
  use std::ffi::c_void;
  use std::ptr;

  use core_foundation::runloop::CFRunLoopRunInMode;
  use core_foundation::runloop::kCFRunLoopDefaultMode;

  #[link(name = "Carbon", kind = "framework")]
  unsafe extern "C" {
    fn ReceiveNextEvent(
      in_num_types: usize,
      in_list: *const c_void,
      in_timeout: f64,
      in_pull_event: u8,
      out_event: *mut *mut c_void,
    ) -> i32;
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn SendEventToEventTarget(in_event: *mut c_void, in_target: *mut c_void) -> i32;
    fn ReleaseEvent(in_event: *mut c_void);
  }

  unsafe {
    // Pump CFRunLoop sources (e.g. CGEventTap for media keys).
    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.0, 1);

    // Pump Carbon's HIToolbox event queue so global-hotkey's
    // InstallEventHandler(GetApplicationEventTarget(), ...) receives
    // kEventHotKeyPressed / kEventHotKeyReleased in headless CLI mode.
    let target = GetEventDispatcherTarget();
    let mut event: *mut c_void = ptr::null_mut();
    while ReceiveNextEvent(0, ptr::null(), 0.0, 1, &mut event) == 0 && !event.is_null() {
      let _ = SendEventToEventTarget(event, target);
      ReleaseEvent(event);
      event = ptr::null_mut();
    }
  }
}

struct CliLoopState {
  rx: mpsc::Receiver<WorkerMsg>,
  last_screen_edge: Option<&'static str>,
  last_edge_check: Instant,
  cached_displays: Vec<DisplayInfo>,
  last_displays_refresh: Option<Instant>,
}

fn pump_cli_once(loop_state: &mut CliLoopState, state: &AppState, wait: Duration) -> bool {
  #[cfg(target_os = "windows")]
  pump_windows_messages();
  #[cfg(target_os = "macos")]
  pump_macos_events();

  match loop_state.rx.recv_timeout(wait) {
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
    Ok(WorkerMsg::Command(RuntimeCommand::Shutdown)) => return false,
    Ok(WorkerMsg::Command(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {},
    Err(mpsc::RecvTimeoutError::Disconnected) => return false,
  }

  if state.screen_edge.lock().unwrap().is_some()
    && loop_state.last_edge_check.elapsed() >= SCREEN_EDGE_INTERVAL
  {
    loop_state.last_edge_check = Instant::now();
    let needs_refresh = loop_state
      .last_displays_refresh
      .is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
    if needs_refresh {
      if let Ok(d) = DisplayInfo::all() {
        loop_state.cached_displays = d;
      }
      loop_state.last_displays_refresh = Some(Instant::now());
    }
    let edge = match MousePos::get_mouse_position() {
      MousePos::Position {
        x,
        y,
      } => find_screen_edge(&loop_state.cached_displays, x, y),
      MousePos::Error => None,
    };
    if edge != loop_state.last_screen_edge {
      let callback = state.screen_edge.lock().unwrap().clone();
      if let Some(e) = edge
        && let Some(cb) = callback
        && let Err(err) = cb(e)
      {
        tracing::error!("screen_edge callback: {err}");
      }
      loop_state.last_screen_edge = edge;
    }
  }

  let _ = state.intervals.poll(|err| {
    tracing::error!("interval callback: {err}");
  });
  true
}

pub fn run_cli(cmd: &str) -> Result<(), Box<crate::errors::StdError>> {
  let (tx, rx) = mpsc::channel::<WorkerMsg>();
  install_ctrlc_handler_with_wake(Some(tx.clone()));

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
    event_subscriptions: Default::default(),
    event_queue: Default::default(),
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

  let mut cli_loop = CliLoopState {
    rx,
    last_screen_edge: None,
    last_edge_check: Instant::now(),
    cached_displays: Vec::new(),
    last_displays_refresh: None,
  };

  let mouse_tx = tx.clone();
  let mouse_sink: MouseSink = Arc::new(move |input| {
    let _ = mouse_tx.send(WorkerMsg::Mouse(input));
  });

  let script = crate::scripting::load_cli(cmd, &state, &mouse_sink)?;
  if let Some(code) = script.exit_code() {
    let _ = script.shutdown();
    state.clear_registrations();
    drop(script);
    std::process::exit(code);
  }
  if !script.run_loop_requested() {
    let _ = script.shutdown();
    state.clear_registrations();
    return Ok(());
  }

  tracing::info!("starting main loop");
  while !shutdown_requested() {
    if !pump_cli_once(&mut cli_loop, &state, Duration::from_millis(50)) {
      break;
    }

    for event in state.drain_events() {
      if let Err(err) = script.dispatch_event(&event) {
        tracing::error!("plugin event error: {err}");
      }
    }

    if let Some(code) = script.exit_code() {
      let _ = script.shutdown();
      state.clear_registrations();
      drop(script);
      std::process::exit(code);
    }
  }

  let _ = script.shutdown();
  state.clear_registrations();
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

struct WorkerLoopState {
  rx: mpsc::Receiver<WorkerMsg>,
  paused: bool,
  auto_reload: bool,
  script_path: Option<PathBuf>,
  status: ScriptStatus,
  last_mtime: Option<SystemTime>,
  last_screen_edge: Option<&'static str>,
  last_edge_check: Instant,
  last_reload_check: Instant,
  cached_displays: Vec<DisplayInfo>,
  last_displays_refresh: Option<Instant>,
  pending_cmd: Option<RuntimeCommand>,
}

fn pump_worker_once(
  w: &mut WorkerLoopState,
  state: &AppState,
  logs: &Arc<Mutex<VecDeque<LogEntry>>>,
  snapshot: &Arc<Mutex<RuntimeSnapshot>>,
  wait: Duration,
) -> bool {
  #[cfg(target_os = "windows")]
  pump_windows_messages();

  match w.rx.recv_timeout(wait) {
    Ok(WorkerMsg::Command(cmd)) => match cmd {
      RuntimeCommand::SetPaused(p) => {
        w.paused = p;
        if matches!(w.status, ScriptStatus::Running | ScriptStatus::Paused) {
          w.status = if w.paused {
            ScriptStatus::Paused
          } else {
            ScriptStatus::Running
          };
        }
        record_log(
          logs,
          snapshot,
          LogKind::Event,
          if w.paused {
            "Script paused".into()
          } else {
            "Script resumed".into()
          },
        );
        sync_snapshot(snapshot, state, &w.script_path, w.status.clone(), None);
      },
      RuntimeCommand::SetAutoReload(enabled) => {
        w.auto_reload = enabled;
      },
      other => {
        w.pending_cmd = Some(other);
        return false;
      },
    },
    Ok(WorkerMsg::Hotkey(hk_event)) => {
      if !w.paused && hk_event.state == HotKeyState::Released {
        let matched = {
          let hk = state.hotkeys.lock().unwrap();
          hk.iter()
            .find(|(k, _)| k.id() == hk_event.id())
            .map(|(k, (name, cb))| (k.to_string(), name.clone(), cb.clone()))
        };
        if let Some((hk_str, name, cb)) = matched {
          record_log(logs, snapshot, LogKind::Event, format!("Hotkey: {name}"));
          if let Err(err) = cb(hk_str) {
            record_log(
              logs,
              snapshot,
              LogKind::Error,
              format!("Hotkey callback error ({name}): {err}"),
            );
          }
        }
      }
    },
    Ok(WorkerMsg::Mouse(input)) => {
      if !w.paused {
        let binding = state.mouse_hotkeys.lock().unwrap().on_input(input);
        if let Some((name, cb)) = binding {
          record_log(
            logs,
            snapshot,
            LogKind::Event,
            format!("Mouse hotkey: {name}"),
          );
          if let Err(err) = cb(name.clone()) {
            record_log(
              logs,
              snapshot,
              LogKind::Error,
              format!("Mouse hotkey error ({name}): {err}"),
            );
          }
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
      record_log(logs, snapshot, LogKind::Event, summary.clone());

      let cb = if w.paused {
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
              logs,
              snapshot,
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
              logs,
              snapshot,
              LogKind::Error,
              format!("Hotplug disconnected error: {err}"),
            );
          }
        },
      }
      sync_snapshot(
        snapshot,
        state,
        &w.script_path,
        w.status.clone(),
        Some(summary),
      );
    },
    Err(mpsc::RecvTimeoutError::Timeout) => {},
    Err(mpsc::RecvTimeoutError::Disconnected) => {
      w.pending_cmd = Some(RuntimeCommand::Shutdown);
      return false;
    },
  }

  if !w.paused {
    if state.screen_edge.lock().unwrap().is_some()
      && w.last_edge_check.elapsed() >= SCREEN_EDGE_INTERVAL
    {
      w.last_edge_check = Instant::now();
      let needs_refresh = w
        .last_displays_refresh
        .is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
      if needs_refresh {
        if let Ok(d) = DisplayInfo::all() {
          w.cached_displays = d;
        }
        w.last_displays_refresh = Some(Instant::now());
      }

      let edge = match MousePos::get_mouse_position() {
        MousePos::Position {
          x,
          y,
        } => find_screen_edge(&w.cached_displays, x, y),
        MousePos::Error => None,
      };
      if edge != w.last_screen_edge {
        let callback = state.screen_edge.lock().unwrap().clone();
        if let Some(e) = edge
          && let Some(cb) = callback
        {
          record_log(logs, snapshot, LogKind::Event, format!("Screen edge: {e}"));
          if let Err(err) = cb(e) {
            record_log(
              logs,
              snapshot,
              LogKind::Error,
              format!("Screen edge error: {err}"),
            );
          }
        }
        w.last_screen_edge = edge;
      }
    }

    state.intervals.poll(|err| {
      record_log(
        logs,
        snapshot,
        LogKind::Error,
        format!("Interval callback error: {err}"),
      );
    });
  }

  if w.auto_reload
    && w.last_reload_check.elapsed() >= AUTO_RELOAD_INTERVAL
    && let Some(path) = &w.script_path
  {
    w.last_reload_check = Instant::now();
    let current_mtime = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
    if current_mtime.is_some() && current_mtime != w.last_mtime {
      record_log(
        logs,
        snapshot,
        LogKind::Event,
        "Detected script change — auto-reloading".into(),
      );
      w.pending_cmd = Some(RuntimeCommand::Reload);
      return false;
    }
  }

  sync_snapshot(snapshot, state, &w.script_path, w.status.clone(), None);
  true
}

fn run_worker(
  rx: mpsc::Receiver<WorkerMsg>,
  tx: mpsc::Sender<WorkerMsg>,
  hk_manager: Option<Arc<Mutex<WrappedHotKeyManager>>>,
  snapshot: Arc<Mutex<RuntimeSnapshot>>,
  logs: Arc<Mutex<VecDeque<LogEntry>>>,
  script_path: Option<PathBuf>,
  auto_reload: bool,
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
    event_subscriptions: Default::default(),
    event_queue: Default::default(),
    intervals: Default::default(),
    devices: Arc::new(Mutex::new(devices)),
    enigo: Arc::new(Mutex::new(WrappedEnigo(enigo))),
  };

  let mouse_tx = tx.clone();
  let mouse_sink: MouseSink = Arc::new(move |input| {
    let _ = mouse_tx.send(WorkerMsg::Mouse(input));
  });

  let mut worker = WorkerLoopState {
    rx,
    paused: false,
    auto_reload,
    script_path,
    status: ScriptStatus::NoScript,
    last_mtime: None,
    last_screen_edge: None,
    last_edge_check: Instant::now(),
    last_reload_check: Instant::now(),
    cached_displays: Vec::new(),
    last_displays_refresh: None,
    pending_cmd: None,
  };

  let unload_script = |script: &mut Option<Script>| {
    if let Some(active) = script.take() {
      if let Err(err) = active.shutdown() {
        record_log(
          &logs,
          &snapshot,
          LogKind::Error,
          format!("Plugin shutdown error: {err}"),
        );
      }
      drop(active);
    }
  };

  let run_load = |w: &mut WorkerLoopState| -> Option<Script> {
    let (loaded, new_status, mtime) = load_script(
      &w.script_path,
      &state,
      &mouse_sink,
      &logs,
      &snapshot,
      w.paused,
    );
    w.status = new_status;
    w.last_mtime = mtime;
    sync_snapshot(&snapshot, &state, &w.script_path, w.status.clone(), None);
    loaded
  };

  let mut script = run_load(&mut worker);

  loop {
    if let Some(cmd) = worker.pending_cmd.take() {
      match cmd {
        RuntimeCommand::Load(new_path) => {
          worker.script_path = new_path;
          unload_script(&mut script);
          script = run_load(&mut worker);
          continue;
        },
        RuntimeCommand::Reload => {
          unload_script(&mut script);
          script = run_load(&mut worker);
          continue;
        },
        RuntimeCommand::Shutdown => {
          unload_script(&mut script);
          state.clear_registrations();
          break;
        },
        RuntimeCommand::SetPaused(_) | RuntimeCommand::SetAutoReload(_) => {},
      }
    }

    pump_worker_once(&mut worker, &state, &logs, &snapshot, Duration::from_millis(50));

    if !worker.paused
      && let Some(active) = &script
    {
      for event in state.drain_events() {
        if let Err(err) = active.dispatch_event(&event) {
          record_log(
            &logs,
            &snapshot,
            LogKind::Error,
            format!("Plugin event error: {err}"),
          );
        }
      }
    }

    if let Some(code) = script.as_ref().and_then(Script::exit_code)
      && let Some(finished) = script.take()
    {
      let _ = finished.shutdown();
      worker.status = finish_script(finished, code, &state, &logs, &snapshot);
      sync_snapshot(
        &snapshot,
        &state,
        &worker.script_path,
        worker.status.clone(),
        None,
      );
    }
  }
}
