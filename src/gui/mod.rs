pub mod preferences;
mod theme;
pub mod tray;

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Disableable;
use gpui_kit::component::Icon;
use gpui_kit::component::IndexPath;
use gpui_kit::component::Selectable;
use gpui_kit::component::Sizable;
use gpui_kit::component::TitleBar;
use gpui_kit::component::button::Button;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::menu::DropdownMenu;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::select::SearchableVec;
use gpui_kit::component::select::Select;
use gpui_kit::component::select::SelectEvent;
use gpui_kit::component::select::SelectState;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::slider::SliderEvent;
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use preferences::Preferences;
use theme::Palette;
use tray::TrayAction;
use tray::TrayController;

use crate::device;
use crate::device::MonitorProbe;
use crate::device::UsbDeviceSummary;
use crate::device::commands;
use crate::device::models;
use crate::logging;
use crate::logging::LogEntry;
use crate::logging::LogKind;
use crate::runtime::RuntimeHandle;
use crate::runtime::RuntimeSnapshot;
use crate::runtime::ScriptStatus;

const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/msi-monitor-ctrl.png");
const DEFINITIONS_LUA: &str = include_str!("../../definitions.lua");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
  Overview,
  Inspector,
  Logs,
  Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LogFilter {
  All,
  Events,
  Script,
  Errors,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordMode {
  None,
  Keyboard,
  Mouse,
}

struct AsyncResults {
  monitors: Option<Vec<MonitorProbe>>,
  usb_devices: Option<Vec<UsbDeviceSummary>>,
  status_banner: Option<String>,
  watch_update: Option<(u32, Option<u32>)>,
  feature_read: Option<(&'static str, String)>,
}

struct MonitorApp {
  tab: Tab,
  scroll: [ScrollHandle; 4],
  log_filter: LogFilter,
  log_auto_scroll: bool,
  pending_log_scroll: bool,
  prefs: Preferences,
  runtime: RuntimeHandle,
  snapshot: RuntimeSnapshot,
  logs: Vec<LogEntry>,
  log_revision: u64,
  monitors: Vec<MonitorProbe>,
  usb_devices: Vec<UsbDeviceSummary>,
  show_all_usb: bool,
  probing: bool,
  watching_osd: bool,
  watch_history: Vec<String>,
  last_watched: Option<(u32, Option<u32>)>,
  command_category: commands::CommandCategory,
  feature_values: std::collections::BTreeMap<&'static str, String>,
  record_mode: RecordMode,
  recorded_binding: Option<(String, bool)>, // (binding_str, is_mouse)
  status_banner: Option<String>,
  async_results: Arc<Mutex<AsyncResults>>,
  tray: Option<TrayController>,
  app_icon: Arc<Image>,
  theme_select: Entity<SelectState<SearchableVec<SharedString>>>,
  glass_opacity: Entity<SliderState>,
  focus_handle: FocusHandle,
}

impl MonitorApp {
  fn new(
    prefs: Preferences,
    runtime: RuntimeHandle,
    tray: Option<TrayController>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> Self {
    let snapshot = runtime.snapshot();
    let logs = logging::entries();
    let log_revision = logging::revision();
    let async_results = Arc::new(Mutex::new(AsyncResults {
      monitors: None,
      usb_devices: None,
      status_banner: None,
      watch_update: None,
      feature_read: None,
    }));

    let theme_names = theme::names(cx);
    let theme_index = theme_names
      .iter()
      .position(|name| name.as_ref() == prefs.theme)
      .unwrap_or(0);
    let theme_select = cx.new(|cx| {
      SelectState::new(
        SearchableVec::new(theme_names),
        Some(IndexPath::new(theme_index)),
        window,
        cx,
      )
      .searchable(true)
    });
    cx.subscribe_in(&theme_select, window, |this, _, event, _, cx| {
      if let SelectEvent::Confirm(Some(name)) = event {
        let selected = theme::apply(name, cx);
        this.prefs.theme = selected.to_string();
        let _ = this.prefs.save();
        cx.notify();
      }
    })
    .detach();

    let glass_opacity = cx.new(|_| {
      SliderState::new()
        .min(50.0)
        .max(100.0)
        .step(1.0)
        .default_value(f32::from(prefs.glass_opacity.clamp(50, 100)))
    });
    cx.subscribe_in(&glass_opacity, window, |this, _, event, _, cx| {
      match event {
        SliderEvent::Change(value) => {
          this.prefs.glass_opacity = value.end().round().clamp(50.0, 100.0) as u8;
          theme::set_glass_opacity(this.prefs.glass_opacity, cx);
        },
        SliderEvent::Release(_) => {
          let _ = this.prefs.save();
        },
      }
      cx.notify();
    })
    .detach();

    let mut app = Self {
      tab: Tab::Overview,
      scroll: std::array::from_fn(|_| ScrollHandle::new()),
      log_filter: LogFilter::All,
      log_auto_scroll: true,
      pending_log_scroll: true,
      prefs,
      runtime,
      snapshot,
      logs,
      log_revision,
      monitors: Vec::new(),
      usb_devices: Vec::new(),
      show_all_usb: false,
      probing: false,
      watching_osd: false,
      watch_history: Vec::new(),
      last_watched: None,
      command_category: commands::CommandCategory::Display,
      feature_values: std::collections::BTreeMap::new(),
      record_mode: RecordMode::None,
      recorded_binding: None,
      status_banner: None,
      async_results,
      tray,
      app_icon: Arc::new(Image::from_bytes(ImageFormat::Png, APP_ICON_PNG.to_vec())),
      theme_select,
      glass_opacity,
      focus_handle: cx.focus_handle(),
    };

    app.trigger_probe();
    app.start_poller(cx);
    app
  }

  fn start_poller(&self, cx: &mut Context<Self>) {
    cx.spawn(async move |this, cx| {
      let mut tick: u64 = 0;
      let mut probe_debounce_ticks: u8 = 0;
      loop {
        cx.background_executor()
          .timer(Duration::from_millis(250))
          .await;
        tick = tick.wrapping_add(1);
        let mut show_window = false;
        let keep_going = this.update(cx, |app, cx| {
          let mut dirty = false;

          // 1. Drain tray menu actions & Ctrl+C shutdown signal
          let mut quitting = crate::runtime::shutdown_requested();
          if let Some(tray) = &app.tray {
            for action in tray.drain_actions() {
              match action {
                TrayAction::ShowWindow => {
                  show_window = true;
                },
                TrayAction::ReloadScript => {
                  app.runtime.reload();
                  app.status_banner = Some("Reloading script...".into());
                  dirty = true;
                },
                TrayAction::TogglePause => {
                  let pause = app.snapshot.status != ScriptStatus::Paused;
                  app.runtime.set_paused(pause);
                  dirty = true;
                },
                TrayAction::Quit => {
                  quitting = true;
                },
              }
            }
          }
          if quitting {
            app.quit_app(cx);
            return false;
          }

          // 2. Sync runtime snapshot & unified tracing logs
          let next_snap = app.runtime.snapshot();
          let mut usb_changed = false;
          if next_snap.revision != app.snapshot.revision {
            usb_changed = next_snap.usb_revision != app.snapshot.usb_revision;
            app.snapshot = next_snap;
            if usb_changed {
              // Debounce USB hub/device bursts (~750ms) during KVM switches so
              // OS HID drivers finish binding before we probe.
              probe_debounce_ticks = 3;
            }
            dirty = true;
          }
          let next_log_rev = logging::revision();
          if next_log_rev != app.log_revision {
            app.log_revision = next_log_rev;
            app.logs = logging::entries();
            if app.log_auto_scroll {
              app.pending_log_scroll = true;
            }
            dirty = true;
          }
          if !usb_changed && probe_debounce_ticks > 0 {
            if probe_debounce_ticks > 1 {
              probe_debounce_ticks -= 1;
            } else if !app.probing {
              probe_debounce_ticks = 0;
              app.trigger_probe();
            }
          }

          // 3. Apply background probe / switch / watch results
          {
            let mut res = app.async_results.lock().unwrap();
            if let Some(monitors) = res.monitors.take() {
              app.monitors = monitors;
              app.probing = false;
              dirty = true;
            }
            if let Some(usb) = res.usb_devices.take() {
              app.usb_devices = usb;
              dirty = true;
            }
            if let Some(banner) = res.status_banner.take() {
              app.status_banner = Some(banner);
              dirty = true;
            }
            if let Some((name, val)) = res.feature_read.take() {
              app.feature_values.insert(name, val);
              dirty = true;
            }
            if let Some((input, kvm)) = res.watch_update.take() {
              if app.last_watched != Some((input, kvm)) {
                app.last_watched = Some((input, kvm));
                let caps = app.monitors.first().and_then(|m| m.capabilities.as_ref());
                let in_label = models::input_label(caps, input);
                let line = match kvm {
                  Some(k) => {
                    format!(
                      "Input = {input} ({in_label})   |   KVM = {k} ({})",
                      models::kvm_label(caps, k)
                    )
                  },
                  None => format!("Input = {input} ({in_label})"),
                };
                app.watch_history.insert(0, line.clone());
                app.watch_history.truncate(12);
                tracing::info!("OSD Watch: {line}");
                dirty = true;
              }
            }
          }

          // 4. Periodic OSD watch poll (every ~1 second when enabled)
          if app.watching_osd && tick % 4 == 0 {
            if let Some(mon) = app.monitors.first() {
              let vid = mon.vendor_id;
              let pid = mon.product_id;
              let results = Arc::clone(&app.async_results);
              std::thread::spawn(move || {
                if let Ok(mut dev) = device::MSIDevice::open(vid, pid)
                  && let Ok(input) = dev.get_input()
                {
                  let kvm = dev.get_kvm().ok();
                  results.lock().unwrap().watch_update = Some((input, kvm));
                }
              });
            }
          }

          if dirty {
            cx.notify();
          }
          true
        });
        if show_window {
          // Run synchronous Win32 ShowWindow/SetForegroundWindow outside the
          // entity update so WndProc messages cannot re-entrantly borrow App.
          #[cfg(target_os = "windows")]
          show_main_window_win32();
          let _ = cx.update(|cx| {
            cx.activate(true);
            for win in cx.windows() {
              let _ = win.update(cx, |_, window, _| window.activate_window());
            }
          });
        }
        if !matches!(keep_going, Ok(true)) {
          break;
        }
      }
    })
    .detach();
  }

  fn trigger_probe(&mut self) {
    if self.probing {
      return;
    }
    self.probing = true;
    let results = Arc::clone(&self.async_results);
    std::thread::spawn(move || {
      let usb = device::list_usb_devices().unwrap_or_default();
      let monitors = device::discover_monitors();
      let mut guard = results.lock().unwrap();
      guard.usb_devices = Some(usb);
      guard.monitors = Some(monitors);
    });
  }

  fn send_input(&mut self, vid: u16, pid: u16, position: u8) {
    let results = Arc::clone(&self.async_results);
    std::thread::spawn(move || {
      let msg = match device::MSIDevice::open(vid, pid).and_then(|mut d| d.set_input(position)) {
        Ok(()) => {
          tracing::info!("Set monitor input -> {position}");
          format!("Switched input to {position}")
        },
        Err(err) => {
          tracing::error!("Failed to set input {position}: {err}");
          format!("Input switch failed: {err}")
        },
      };
      let monitors = device::discover_monitors();
      let mut guard = results.lock().unwrap();
      guard.status_banner = Some(msg);
      guard.monitors = Some(monitors);
    });
  }

  fn send_kvm(&mut self, vid: u16, pid: u16, position: u8) {
    let results = Arc::clone(&self.async_results);
    std::thread::spawn(move || {
      let msg = match device::MSIDevice::open(vid, pid).and_then(|mut d| d.set_kvm(position)) {
        Ok(()) => {
          tracing::info!("Set monitor KVM -> {position}");
          format!("Switched KVM to {position}")
        },
        Err(err) => {
          tracing::error!("Failed to set KVM {position}: {err}");
          format!("KVM switch failed: {err}")
        },
      };
      let monitors = device::discover_monitors();
      let mut guard = results.lock().unwrap();
      guard.status_banner = Some(msg);
      guard.monitors = Some(monitors);
    });
  }

  fn read_feature(&mut self, spec: &'static commands::CommandSpec) {
    let Some(mon) = self.monitors.first() else {
      self.status_banner = Some("No connected MSI monitor to query.".into());
      return;
    };
    let vid = mon.vendor_id;
    let pid = mon.product_id;
    let results = Arc::clone(&self.async_results);
    std::thread::spawn(move || {
      let text = match device::MSIDevice::open(vid, pid).and_then(|mut d| d.get_command(spec)) {
        Ok(val) => {
          tracing::info!("Read {} = {val}", spec.name);
          val.to_string()
        },
        Err(err) => {
          let msg = err.to_string();
          let short = if msg.contains("not supported") {
            "unsupported".to_string()
          } else {
            format!("err: {msg}")
          };
          tracing::error!("Read {} failed: {msg}", spec.name);
          short
        },
      };
      results.lock().unwrap().feature_read = Some((spec.name, text));
    });
  }

  fn open_path_externally(&mut self, path: &std::path::Path, label: &str) {
    #[cfg(target_os = "windows")]
    let res: Result<(), String> = {
      use std::os::windows::ffi::OsStrExt;

      use windows::Win32::UI::Shell::ShellExecuteW;
      use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
      use windows::core::PCWSTR;
      use windows::core::w;

      let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
      let code = unsafe {
        ShellExecuteW(
          None,
          w!("open"),
          PCWSTR(wide.as_ptr()),
          None,
          None,
          SW_SHOWNORMAL,
        )
        .0 as isize
      };
      if code > 32 {
        Ok(())
      } else if code == 31 && path.is_file() {
        // SE_ERR_NOASSOC: no default app registered for this extension; fall back to Notepad.
        Command::new("notepad.exe")
          .arg(path)
          .spawn()
          .map(|_| ())
          .map_err(|err| err.to_string())
      } else {
        Err(format!("ShellExecuteW failed with code {code}"))
      }
    };
    #[cfg(target_os = "macos")]
    let res = Command::new("open")
      .arg(path)
      .spawn()
      .map(|_| ())
      .map_err(|err| err.to_string());
    #[cfg(all(unix, not(target_os = "macos")))]
    let res = Command::new("xdg-open")
      .arg(path)
      .spawn()
      .map(|_| ())
      .map_err(|err| err.to_string());

    if let Err(err) = res {
      tracing::warn!("Could not open {label} ({}): {err}", path.display());
      self.status_banner = Some(format!("Could not open {label}: {err}"));
    }
  }

  fn open_script_in_editor(&mut self) {
    let Some(path) = self.prefs.script_path.clone() else {
      self.status_banner = Some("Choose a script in Settings first.".into());
      return;
    };
    self.open_path_externally(&path, "editor");
  }

  fn open_log_file(&mut self) {
    let Some(path) = logging::log_file_path() else {
      self.status_banner = Some("Could not locate app.log.".into());
      return;
    };
    self.open_path_externally(&path, "log file");
  }

  fn open_config_folder(&mut self) {
    let dir = preferences::config_dir();
    if let Err(err) = std::fs::create_dir_all(&dir) {
      self.status_banner = Some(format!("Could not open config folder: {err}"));
      return;
    }
    self.open_path_externally(&dir, "config folder");
  }

  fn quit_app(&mut self, cx: &mut Context<Self>) {
    self.tray = None;
    self.runtime.shutdown();
    cx.defer(|cx| cx.quit());
  }

  fn render_title_bar_left(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let entity = cx.entity().downgrade();
    let is_paused = self.snapshot.status == ScriptStatus::Paused;
    let has_script = self.prefs.script_path.is_some();
    let probing = self.probing;
    let can_hide_to_tray =
      cfg!(any(target_os = "windows", target_os = "macos")) && self.tray.is_some();

    let menu_button = Button::new("titlebar-menu")
      .ghost()
      .xsmall()
      .icon(IconName::Menu)
      .accessibility_label("Application menu")
      .tooltip("Menu")
      .dropdown_menu(move |menu, _, _| {
        let reload_entity = entity.clone();
        let pause_entity = entity.clone();
        let edit_entity = entity.clone();
        let probe_entity = entity.clone();
        let log_entity = entity.clone();
        let config_entity = entity.clone();
        let quit_entity = entity.clone();

        menu
          .item(
            PopupMenuItem::new("Reload Script")
              .icon(IconName::RefreshCw)
              .on_click(move |_, _, cx| {
                let _ = reload_entity.update(cx, |app, cx| {
                  app.runtime.reload();
                  app.status_banner = Some("Reload requested".into());
                  cx.notify();
                });
              }),
          )
          .item(
            PopupMenuItem::new(if is_paused {
              "Resume Script"
            } else {
              "Pause Script"
            })
            .icon(if is_paused {
              IconName::Play
            } else {
              IconName::Pause
            })
            .on_click(move |_, _, cx| {
              let _ = pause_entity.update(cx, |app, cx| {
                let pause = app.snapshot.status != ScriptStatus::Paused;
                app.runtime.set_paused(pause);
                cx.notify();
              });
            }),
          )
          .item(
            PopupMenuItem::new("Open Script in Editor")
              .icon(IconName::FileText)
              .disabled(!has_script)
              .on_click(move |_, _, cx| {
                let _ = edit_entity.update(cx, |app, cx| {
                  app.open_script_in_editor();
                  cx.notify();
                });
              }),
          )
          .separator()
          .item(
            PopupMenuItem::new("Refresh Monitors")
              .icon(IconName::RotateCw)
              .disabled(probing)
              .on_click(move |_, _, cx| {
                let _ = probe_entity.update(cx, |app, cx| {
                  app.trigger_probe();
                  cx.notify();
                });
              }),
          )
          .separator()
          .item(
            PopupMenuItem::new("Open Log File")
              .icon(IconName::SquareTerminal)
              .on_click(move |_, _, cx| {
                let _ = log_entity.update(cx, |app, cx| {
                  app.open_log_file();
                  cx.notify();
                });
              }),
          )
          .item(
            PopupMenuItem::new("Open Config Folder")
              .icon(IconName::FolderOpen)
              .on_click(move |_, _, cx| {
                let _ = config_entity.update(cx, |app, cx| {
                  app.open_config_folder();
                  cx.notify();
                });
              }),
          )
          .separator()
          .when(can_hide_to_tray, |menu| {
            menu.item(
              PopupMenuItem::new("Hide to Tray")
                .icon(IconName::Minimize)
                .on_click(|_, _, cx| {
                  cx.defer(|cx| {
                    #[cfg(target_os = "windows")]
                    {
                      let _ = cx;
                      hide_main_window_win32();
                    }
                    #[cfg(target_os = "macos")]
                    {
                      cx.hide();
                    }
                  });
                }),
            )
          })
          .item(
            PopupMenuItem::new("Quit")
              .icon(IconName::WindowClose)
              .on_click(move |_, _, cx| {
                let _ = quit_entity.update(cx, |app, cx| {
                  app.quit_app(cx);
                });
              }),
          )
      });

    div()
      .h_full()
      .flex()
      .items_center()
      .gap_2()
      .child(menu_button)
      .child(
        img(Arc::clone(&self.app_icon))
          .size(px(16.0))
          .object_fit(ObjectFit::Contain),
      )
      .child(
        div()
          .text_size(px(12.0))
          .font_medium()
          .text_color(Palette::Text.color(cx))
          .child("MSI Monitor Ctrl"),
      )
  }

  fn browse_script(&mut self, cx: &mut Context<Self>) {
    let initial_dir = self
      .prefs
      .last_script_dir
      .as_ref()
      .filter(|dir| dir.is_dir())
      .cloned()
      .or_else(|| {
        self
          .prefs
          .script_path
          .as_ref()
          .and_then(|p| p.parent())
          .filter(|dir| dir.is_dir())
          .map(PathBuf::from)
      })
      .or_else(|| std::env::current_dir().ok());

    cx.spawn(async move |this, cx| {
      let mut dialog = rfd::AsyncFileDialog::new()
        .set_title("Choose a Lua or JavaScript script")
        .add_filter("Lua and JavaScript scripts", &["lua", "js", "mjs"]);
      if let Some(dir) = initial_dir {
        dialog = dialog.set_directory(dir);
      }
      if let Some(handle) = dialog.pick_file().await {
        let path = handle.path().to_path_buf();
        let _ = this.update(cx, |app, cx| {
          if let Some(parent) = path.parent() {
            app.prefs.last_script_dir = Some(parent.to_path_buf());
          }
          app.prefs.script_path = Some(path.clone());
          let _ = app.prefs.save();
          app.runtime.load_script(Some(path.clone()));
          app.status_banner = Some(format!("Loaded {}", path.display()));
          cx.notify();
        });
      }
    })
    .detach();
  }

  fn export_definitions(&mut self) {
    let dir = self
      .prefs
      .script_path
      .as_ref()
      .and_then(|p| p.parent().map(PathBuf::from))
      .unwrap_or_else(preferences::config_dir);
    let dest = dir.join("definitions.lua");
    if let Err(err) =
      std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&dest, DEFINITIONS_LUA))
    {
      self.status_banner = Some(format!("Could not export definitions.lua: {err}"));
    } else {
      self.status_banner = Some(format!("Exported {}", dest.display()));
      tracing::info!("Exported LuaLS stubs to {}", dest.display());
    }
  }

  fn scroll_logs_to_bottom(&self) {
    self.scroll[Tab::Logs as usize].scroll_to_bottom();
  }

  fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    self.status_banner = Some(format!("Copied {label} to clipboard"));
    cx.notify();
  }

  fn card(&self, cx: &App) -> Div {
    div()
      .min_w_0()
      .w_full()
      .flex_shrink_0()
      .flex()
      .flex_col()
      .gap_3()
      .p_4()
      .rounded_xl()
      .bg(cx.theme().group_box)
  }

  fn section_title(icon: IconName, label: &'static str, cx: &App) -> Div {
    div()
      .min_w_0()
      .flex()
      .items_center()
      .gap_2()
      .font_semibold()
      .text_size(px(15.0))
      .child(
        Icon::new(icon)
          .size_4()
          .text_color(cx.theme().muted_foreground),
      )
      .child(div().min_w_0().child(label))
  }

  fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let (pill_label, pill_color) = match &self.snapshot.status {
      ScriptStatus::Running => ("Script running", theme.success),
      ScriptStatus::Paused => ("Script paused", theme.warning),
      ScriptStatus::Exited(0) => ("Script exited", theme.muted_foreground),
      ScriptStatus::Exited(_) => ("Script exited", theme.warning),
      ScriptStatus::Error(_) => ("Script error", theme.danger),
      ScriptStatus::NoScript => ("No script", theme.muted_foreground),
    };

    let is_paused = self.snapshot.status == ScriptStatus::Paused;

    div()
      .w_full()
      .px_5()
      .py_3()
      .flex()
      .flex_shrink_0()
      .flex_wrap()
      .gap_2()
      .items_center()
      .justify_between()
      .border_b_1()
      .border_color(theme.border)
      .child(
        div()
          .flex()
          .flex_wrap()
          .items_center()
          .gap_1()
          .p_1()
          .rounded_lg()
          .bg(theme.muted)
          .child(self.tab_button(Tab::Overview, "Overview", IconName::LayoutDashboard, cx))
          .child(self.tab_button(Tab::Inspector, "Inspector", IconName::Search, cx))
          .child(self.tab_button(Tab::Logs, "Logs", IconName::SquareTerminal, cx))
          .child(self.tab_button(Tab::Settings, "Settings", IconName::Settings, cx)),
      )
      .child(
        div()
          .flex()
          .items_center()
          .gap_2()
          .child(
            div()
              .px_2()
              .py_1()
              .rounded_md()
              .flex()
              .items_center()
              .gap_2()
              .text_size(px(12.0))
              .child(div().size(px(7.0)).rounded_full().bg(pill_color))
              .child(pill_label),
          )
          .child(
            Button::new("hdr-reload")
              .ghost()
              .small()
              .tooltip("Reload script")
              .label("Reload")
              .on_click(cx.listener(|this, _, _, cx| {
                this.runtime.reload();
                this.status_banner = Some("Reload requested".into());
                cx.notify();
              })),
          )
          .child(
            Button::new("hdr-pause")
              .ghost()
              .small()
              .label(if is_paused { "Resume" } else { "Pause" })
              .on_click(cx.listener(move |this, _, _, cx| {
                this.runtime.set_paused(!is_paused);
                cx.notify();
              })),
          ),
      )
  }

  fn tab_button(
    &self,
    tab: Tab,
    label: &'static str,
    icon: IconName,
    cx: &mut Context<Self>,
  ) -> Button {
    Button::new(SharedString::from(format!("tab-{label}")))
      .ghost()
      .small()
      .icon(icon)
      .label(label)
      .selected(self.tab == tab)
      .on_click(cx.listener(move |this, _, _, cx| {
        this.tab = tab;
        if tab == Tab::Inspector && this.usb_devices.is_empty() {
          this.trigger_probe();
        }
        if tab == Tab::Logs && this.log_auto_scroll {
          this.pending_log_scroll = true;
        }
        cx.notify();
      }))
  }

  fn render_overview(&self, cx: &mut Context<Self>) -> Div {
    let theme = cx.theme().clone();
    let has_script = self.prefs.script_path.is_some();
    let script_label = self
      .snapshot
      .script_path
      .as_ref()
      .map(|p| p.display().to_string())
      .unwrap_or_else(|| "No script configured".into());

    let mut script_card = self.card(cx).child(
      div()
        .flex()
        .flex_wrap()
        .gap_2()
        .items_center()
        .justify_between()
        .child(
          div()
            .flex_1()
            .min_w(px(190.0))
            .flex()
            .flex_col()
            .gap_1()
            .child(Self::section_title(IconName::FileText, "Script", cx))
            .child(
              div()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(script_label),
            ),
        )
        .child(
          div()
            .flex()
            .gap_2()
            .child(
              Button::new("home-browse")
                .ghost()
                .when(!has_script, |button| button.primary())
                .small()
                .label("Choose script")
                .on_click(cx.listener(|this, _, _, cx| {
                  this.browse_script(cx);
                  cx.notify();
                })),
            )
            .when(has_script, |row| {
              row.child(
                Button::new("home-edit")
                  .small()
                  .label("Open in editor")
                  .on_click(cx.listener(|this, _, _, cx| {
                    this.open_script_in_editor();
                    cx.notify();
                  })),
              )
            }),
        ),
    );

    if let ScriptStatus::Error(err) = &self.snapshot.status {
      script_card = script_card.child(
        div()
          .p_3()
          .rounded_lg()
          .bg(theme.danger.opacity(0.12))
          .border_1()
          .border_color(theme.danger.opacity(0.5))
          .text_size(px(12.0))
          .whitespace_normal()
          .child(format!("Script error: {err}")),
      );
    }

    if self.snapshot.script_path.is_some() {
      let hotplug = if self.snapshot.has_hotplug {
        "on"
      } else {
        "off"
      };
      let screen_edge = if self.snapshot.has_screen_edge {
        "on"
      } else {
        "off"
      };
      script_card = script_card.child(
        div()
          .text_size(px(12.0))
          .text_color(theme.muted_foreground)
          .child(format!(
            "Keyboard shortcuts {}  ·  Mouse bindings {}  ·  Hotplug {hotplug}  ·  Screen edge {screen_edge}  ·  Timers {}",
            self.snapshot.hotkeys.len(),
            self.snapshot.mouse_hotkeys.len(),
            self.snapshot.interval_count,
          )),
      );
    }

    if !self.snapshot.hotkeys.is_empty() || !self.snapshot.mouse_hotkeys.is_empty() {
      let mut chips = div().flex().flex_wrap().gap_2();
      for hk in &self.snapshot.hotkeys {
        chips = chips.child(
          div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(theme.muted)
            .text_size(px(11.0))
            .font_family("Consolas")
            .child(format!("Keyboard · {hk}")),
        );
      }
      for mhk in &self.snapshot.mouse_hotkeys {
        chips = chips.child(
          div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(theme.muted)
            .text_size(px(11.0))
            .font_family("Consolas")
            .child(format!("Mouse · {mhk}")),
        );
      }
      script_card = script_card.child(chips);
    }

    let mut monitors_card = self.card(cx).child(
      div()
        .flex()
        .flex_wrap()
        .gap_2()
        .items_center()
        .justify_between()
        .child(Self::section_title(
          IconName::Frame,
          "Connected monitors",
          cx,
        ))
        .child(
          Button::new("home-refresh-mon")
            .ghost()
            .small()
            .icon(IconName::RefreshCw)
            .label(if self.probing {
              "Scanning…"
            } else {
              "Refresh"
            })
            .disabled(self.probing)
            .on_click(cx.listener(|this, _, _, cx| {
              this.trigger_probe();
              cx.notify();
            })),
        ),
    );

    if self.monitors.is_empty() {
      monitors_card = monitors_card.child(
        div()
          .text_size(px(13.0))
          .text_color(theme.muted_foreground)
          .child(if self.probing {
            "Looking for MSI monitors over USB…"
          } else {
            "No supported MSI monitors found. Connect the monitor’s USB-B upstream or USB-C cable, then refresh."
          }),
      );
    } else {
      for (idx, mon) in self.monitors.iter().enumerate() {
        monitors_card = monitors_card.child(self.render_monitor_row(idx, mon, cx));
      }
    }

    div()
      .w_full()
      .flex()
      .flex_col()
      .gap_4()
      .child(monitors_card)
      .child(script_card)
  }

  fn render_monitor_row(&self, idx: usize, mon: &MonitorProbe, cx: &mut Context<Self>) -> Div {
    let theme = cx.theme().clone();
    let title = mon
      .model_name
      .as_deref()
      .or(mon.product_name.as_deref())
      .unwrap_or("MSI Monitor")
      .to_string();
    let vid = mon.vendor_id;
    let pid = mon.product_id;
    let vid_pid = format!("0x{vid:04x}:0x{pid:04x}");

    let meta_parts: Vec<String> = [
      mon.model_id.map(|id| format!("Model #{id}")),
      mon.fw_version.as_ref().map(|fw| format!("FW {fw}")),
      mon.uart_version.map(|u| format!("UART V{u}")),
      mon.panel_name.as_ref().map(|p| format!("Panel {p}")),
    ]
    .into_iter()
    .flatten()
    .collect();

    let input_text = match (mon.current_input, &mon.current_input_label) {
      (Some(v), Some(l)) => format!("{v} ({l})"),
      (Some(v), None) => format!("{v}"),
      _ => "—".into(),
    };
    let kvm_text = match (mon.current_kvm, &mon.current_kvm_label) {
      (Some(v), Some(l)) => format!("{v} ({l})"),
      (Some(v), None) => format!("{v}"),
      _ => "—".into(),
    };

    let inputs = mon
      .capabilities
      .as_ref()
      .map(|c| c.inputs.clone())
      .unwrap_or_else(models::default_inputs);
    let kvm_modes = mon
      .capabilities
      .as_ref()
      .map(|c| c.kvm_modes.clone())
      .unwrap_or_else(models::default_kvm_modes);
    let supports_kvm = mon.capabilities.as_ref().is_none_or(|c| c.supports_kvm);

    let mut input_btns = div().flex().flex_wrap().items_center().gap_2().child(
      div()
        .text_size(px(11.0))
        .text_color(theme.muted_foreground)
        .w(px(46.0))
        .child("Input:"),
    );
    for item in inputs {
      let val = item.value;
      let active = mon.current_input == Some(u32::from(val));
      let btn = Button::new(SharedString::from(format!("mon-{idx}-in-{val}")))
        .small()
        .label(format!("{val}: {}", item.label))
        .on_click(cx.listener(move |this, _, _, cx| {
          this.send_input(vid, pid, val);
          cx.notify();
        }));
      input_btns = input_btns.child(if active { btn.primary() } else { btn.ghost() });
    }

    let mut row = div()
      .min_w_0()
      .w_full()
      .p_3()
      .rounded_lg()
      .bg(theme.background)
      .border_1()
      .border_color(theme.border)
      .flex()
      .flex_col()
      .gap_2()
      .child(
        div()
          .flex()
          .flex_wrap()
          .gap_2()
          .items_center()
          .justify_between()
          .child(
            div()
              .min_w_0()
              .flex()
              .flex_wrap()
              .items_center()
              .gap_2()
              .child(
                div()
                  .size(px(8.0))
                  .flex_shrink_0()
                  .rounded_full()
                  .bg(if mon.supported {
                    theme.success
                  } else {
                    theme.warning
                  }),
              )
              .child(
                div()
                  .min_w_0()
                  .whitespace_normal()
                  .text_size(px(14.0))
                  .font_semibold()
                  .child(title),
              )
              .child(
                div()
                  .px_2()
                  .py_0p5()
                  .rounded_md()
                  .bg(theme.muted)
                  .text_size(px(11.0))
                  .font_family("Consolas")
                  .child(vid_pid),
              ),
          )
          .child(
            Button::new(SharedString::from(format!("copy-vidpid-{idx}")))
              .ghost()
              .small()
              .label("Copy VID/PID")
              .on_click(cx.listener(move |this, _, _, cx| {
                let snippet =
                  format!("local VENDOR_ID = 0x{vid:04x}\nlocal PRODUCT_ID = 0x{pid:04x}");
                this.copy_text(snippet, "VID/PID Lua snippet", cx);
              })),
          ),
      )
      .child(
        div()
          .text_size(px(11.0))
          .text_color(theme.muted_foreground)
          .child(if meta_parts.is_empty() {
            format!("Input: {input_text}  ·  KVM: {kvm_text}")
          } else {
            format!(
              "{}  ·  Input: {input_text}  ·  KVM: {kvm_text}",
              meta_parts.join("  ·  ")
            )
          }),
      )
      .child(input_btns);

    if supports_kvm {
      let mut kvm_btns = div().flex().flex_wrap().items_center().gap_2().child(
        div()
          .text_size(px(11.0))
          .text_color(theme.muted_foreground)
          .w(px(46.0))
          .child("KVM:"),
      );
      for item in kvm_modes {
        let val = item.value;
        let active = mon.current_kvm == Some(u32::from(val));
        let btn = Button::new(SharedString::from(format!("mon-{idx}-kvm-{val}")))
          .small()
          .label(format!("{val}: {}", item.label))
          .on_click(cx.listener(move |this, _, _, cx| {
            this.send_kvm(vid, pid, val);
            cx.notify();
          }));
        kvm_btns = kvm_btns.child(if active { btn.primary() } else { btn.ghost() });
      }
      row = row.child(kvm_btns);
    }

    if let Some(err) = &mon.error {
      row = row.child(
        div()
          .text_size(px(11.0))
          .text_color(theme.danger)
          .whitespace_normal()
          .child(format!("Probe error: {err}")),
      );
    }

    row
  }

  fn render_inspector(&self, cx: &mut Context<Self>) -> Div {
    let theme = cx.theme().clone();

    // 1. Input & KVM OSD Prober card
    let mut prober_card = self.card(cx).child(
      div()
        .flex()
        .flex_wrap()
        .gap_3()
        .items_center()
        .justify_between()
        .child(
          div()
            .min_w(px(220.0))
            .flex_1()
            .flex()
            .flex_col()
            .gap_1()
            .child(Self::section_title(IconName::Eye, "OSD watch", cx))
            .child(
              div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("Turn on Watch, then switch inputs with your monitor's physical OSD joystick to see the exact numbers it reports."),
            ),
        )
        .child(
          div()
            .flex()
            .gap_2()
            .child({
              let btn = Button::new("toggle-watch")
                .small()
                .label(if self.watching_osd { "Stop Watching" } else { "Watch OSD" })
                .on_click(cx.listener(|this, _, _, cx| {
                  this.watching_osd = !this.watching_osd;
                  if this.watching_osd {
                    this.last_watched = None;
                  }
                  cx.notify();
                }));
              if self.watching_osd { btn.primary() } else { btn.ghost() }
            })
            .child(
              Button::new("copy-constants")
                .ghost()
                .small()
                .label("Copy Lua Constants")
                .on_click(cx.listener(|this, _, _, cx| {
                  let mon = this.monitors.first();
                  let (vid, pid) = mon.map(|m| (m.vendor_id, m.product_id)).unwrap_or((0x1462, 0x3fa4));
                  let snippet = format!(
                    "local VENDOR_ID = 0x{vid:04x}\nlocal PRODUCT_ID = 0x{pid:04x}\nlocal INPUT = {{ HDMI1 = 0, HDMI2 = 1, DP = 2, TYPE_C = 3 }}\nlocal KVM = {{ AUTO = 0, UPSTREAM = 1, TYPE_C = 2 }}"
                  );
                  this.copy_text(snippet, "Lua monitor constants", cx);
                })),
            ),
        ),
    );

    if !self.watch_history.is_empty() {
      let mut list = div()
        .p_3()
        .rounded_lg()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap_1()
        .font_family("Consolas")
        .text_size(px(12.0));
      for line in &self.watch_history {
        list = list.child(div().child(line.clone()));
      }
      prober_card = prober_card.child(list);
    }

    // 2. Hotkey & Mouse Binding Recorder
    let record_hint = match self.record_mode {
      RecordMode::None => {
        "Click a button below, then press a keyboard shortcut or mouse button + modifiers to get the exact Lua string."
      },
      RecordMode::Keyboard => {
        "Listening for keyboard combo... press your shortcut now (Esc cancels)."
      },
      RecordMode::Mouse => {
        "Listening for mouse click... hold any modifiers and click anywhere in this box."
      },
    };

    let mut recorder_card = self
      .card(cx)
      .child(Self::section_title(
        IconName::Settings2,
        "Binding recorder",
        cx,
      ))
      .child(
        div()
          .text_size(px(12.0))
          .text_color(theme.muted_foreground)
          .child(record_hint),
      )
      .child(
        div()
          .flex()
          .flex_wrap()
          .items_center()
          .gap_2()
          .child({
            let active = self.record_mode == RecordMode::Keyboard;
            let btn = Button::new("rec-kb")
              .small()
              .label(if active {
                "Listening (Keyboard)..."
              } else {
                "Record Keyboard"
              })
              .on_click(cx.listener(move |this, _, window, cx| {
                this.record_mode = if active {
                  RecordMode::None
                } else {
                  RecordMode::Keyboard
                };
                this.focus_handle.focus(window, cx);
                cx.notify();
              }));
            if active { btn.primary() } else { btn.ghost() }
          })
          .child({
            let active = self.record_mode == RecordMode::Mouse;
            let btn = Button::new("rec-mouse")
              .small()
              .label(if active {
                "Listening (Mouse)..."
              } else {
                "Record Mouse"
              })
              .on_click(cx.listener(move |this, _, window, cx| {
                this.record_mode = if active {
                  RecordMode::None
                } else {
                  RecordMode::Mouse
                };
                this.focus_handle.focus(window, cx);
                cx.notify();
              }));
            if active { btn.primary() } else { btn.ghost() }
          }),
      );

    if self.record_mode == RecordMode::Mouse {
      recorder_card = recorder_card.child(
        div()
          .p_4()
          .rounded_lg()
          .bg(theme.muted)
          .border_1()
          .border_color(theme.warning)
          .text_size(px(12.0))
          .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
              this.finish_mouse_record("MouseLeft", ev.modifiers, cx);
            }),
          )
          .on_mouse_down(
            MouseButton::Middle,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
              this.finish_mouse_record("MouseMiddle", ev.modifiers, cx);
            }),
          )
          .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
              this.finish_mouse_record("MouseRight", ev.modifiers, cx);
            }),
          )
          .on_mouse_down(
            MouseButton::Navigate(NavigationDirection::Back),
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
              this.finish_mouse_record("MouseBack", ev.modifiers, cx);
            }),
          )
          .on_mouse_down(
            MouseButton::Navigate(NavigationDirection::Forward),
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
              this.finish_mouse_record("MouseForward", ev.modifiers, cx);
            }),
          )
          .child(
            "Click here with your mouse button + modifiers (Left, Middle, Right, Back, Forward)",
          ),
      );
    }

    if let Some((binding, is_mouse)) = &self.recorded_binding {
      let lua_call = if *is_mouse {
        format!(r#"register_mouse_hotkey("{binding}", callback)"#)
      } else {
        format!(r#"register_hotkey("{binding}", callback)"#)
      };
      let lua_call_copy = lua_call.clone();
      recorder_card = recorder_card.child(
        div()
          .p_3()
          .rounded_lg()
          .bg(theme.background)
          .border_1()
          .border_color(theme.border)
          .flex()
          .flex_wrap()
          .gap_2()
          .items_center()
          .justify_between()
          .child(
            div()
              .min_w_0()
              .whitespace_normal()
              .font_family("Consolas")
              .text_size(px(12.0))
              .child(lua_call),
          )
          .child(
            Button::new("copy-rec")
              .small()
              .ghost()
              .label("Copy")
              .on_click(cx.listener(move |this, _, _, cx| {
                this.copy_text(lua_call_copy.clone(), "binding snippet", cx);
              })),
          ),
      );
    }

    // 3. USB Device Finder card
    let mut usb_card = self.card(cx).child(
      div()
        .flex()
        .flex_wrap()
        .gap_2()
        .items_center()
        .justify_between()
        .child(Self::section_title(IconName::HardDrive, "USB devices", cx))
        .child(
          div()
            .flex()
            .items_center()
            .gap_3()
            .child(
              Switch::new("show-all-usb")
                .checked(self.show_all_usb)
                .label("Show all USB")
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                  this.show_all_usb = *checked;
                  cx.notify();
                })),
            )
            .child(
              Button::new("usb-rescan")
                .ghost()
                .small()
                .label("Rescan")
                .on_click(cx.listener(|this, _, _, cx| {
                  this.trigger_probe();
                  cx.notify();
                })),
            ),
        ),
    );

    if let Some(ev) = &self.snapshot.last_usb_event {
      usb_card = usb_card.child(
        div()
          .px_3()
          .py_2()
          .rounded_md()
          .bg(theme.muted)
          .text_size(px(11.0))
          .child(format!("Last hotplug event: {ev}")),
      );
    }

    let visible_usb: Vec<&UsbDeviceSummary> = self
      .usb_devices
      .iter()
      .filter(|d| self.show_all_usb || d.is_known_msi)
      .collect();

    if visible_usb.is_empty() {
      usb_card = usb_card.child(
        div()
          .text_size(px(12.0))
          .text_color(theme.muted_foreground)
          .child(
            "No MSI USB devices found. Toggle 'Show all USB' to inspect all connected USB devices.",
          ),
      );
    } else {
      let mut list = div().flex().flex_col().gap_1();
      for (i, d) in visible_usb.into_iter().enumerate() {
        let vid = d.vendor_id;
        let pid = d.product_id;
        let name = d
          .product_name
          .as_deref()
          .or(d.manufacturer.as_deref())
          .unwrap_or("USB Device")
          .to_string();
        let badge = if d.is_known_msi { "MSI" } else { "USB" };
        list = list.child(
          div()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .justify_between()
            .child(
              div()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                  div()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .bg(if d.is_known_msi {
                      theme.success.opacity(0.16)
                    } else {
                      theme.muted
                    })
                    .text_size(px(10.0))
                    .child(badge),
                )
                .child(
                  div()
                    .font_family("Consolas")
                    .text_size(px(12.0))
                    .child(format!("0x{vid:04x}:0x{pid:04x}")),
                )
                .child(
                  div()
                    .text_size(px(12.0))
                    .whitespace_normal()
                    .text_color(theme.muted_foreground)
                    .child(name),
                ),
            )
            .child(
              Button::new(SharedString::from(format!("copy-usb-{i}")))
                .ghost()
                .small()
                .label("Copy")
                .on_click(cx.listener(move |this, _, _, cx| {
                  this.copy_text(
                    format!("local VENDOR_ID = 0x{vid:04x}\nlocal PRODUCT_ID = 0x{pid:04x}"),
                    "USB VID/PID",
                    cx,
                  );
                })),
            ),
        );
      }
      usb_card = usb_card.child(list);
    }

    // 4. Full UART Command Explorer
    let mut cat_pills = div().flex().flex_wrap().gap_1p5();
    for &cat in commands::CommandCategory::ALL {
      let active = self.command_category == cat;
      let btn = Button::new(SharedString::from(format!("cmd-cat-{}", cat.label())))
        .small()
        .label(cat.label())
        .on_click(cx.listener(move |this, _, _, cx| {
          this.command_category = cat;
          cx.notify();
        }));
      cat_pills = cat_pills.child(if active { btn.primary() } else { btn.ghost() });
    }

    let mut cmd_rows = div().flex().flex_col().gap_1();
    for spec in commands::COMMANDS
      .iter()
      .filter(|c| c.category == self.command_category)
    {
      let rw = match (spec.is_readable(), spec.is_writable()) {
        (true, true) => "RW",
        (true, false) => "R",
        (false, true) => "W",
        (false, false) => "—",
      };
      let current_val = self.feature_values.get(spec.name).cloned();
      let lua_snippet = if spec.is_writable() {
        format!(r#"dev:set("{}", 0)"#, spec.name)
      } else {
        format!(r#"dev:get("{}")"#, spec.name)
      };

      let mut actions = div().flex().items_center().gap_1p5();
      if let Some(val) = current_val {
        actions = actions.child(
          div()
            .px_2()
            .py_0p5()
            .rounded_sm()
            .bg(theme.muted)
            .font_family("Consolas")
            .text_size(px(11.0))
            .child(val),
        );
      }
      if spec.is_readable() {
        actions = actions.child(
          Button::new(SharedString::from(format!("cmd-read-{}", spec.name)))
            .ghost()
            .small()
            .label("Read")
            .on_click(cx.listener(move |this, _, _, cx| {
              this.read_feature(spec);
              cx.notify();
            })),
        );
      }
      actions = actions.child(
        Button::new(SharedString::from(format!("cmd-copy-{}", spec.name)))
          .ghost()
          .small()
          .label("Copy Lua")
          .on_click(cx.listener(move |this, _, _, cx| {
            this.copy_text(lua_snippet.clone(), spec.name, cx);
          })),
      );

      cmd_rows = cmd_rows.child(
        div()
          .px_3()
          .py_2()
          .rounded_md()
          .bg(theme.background)
          .border_1()
          .border_color(theme.border)
          .flex()
          .flex_wrap()
          .items_center()
          .justify_between()
          .gap_2()
          .child(
            div()
              .flex()
              .items_center()
              .gap_2()
              .child(
                div()
                  .px_1p5()
                  .py_0p5()
                  .rounded_sm()
                  .bg(theme.muted)
                  .font_family("Consolas")
                  .text_size(px(10.0))
                  .child(rw),
              )
              .child(div().text_size(px(12.0)).font_medium().child(spec.label))
              .child(
                div()
                  .font_family("Consolas")
                  .text_size(px(11.0))
                  .text_color(theme.muted_foreground)
                  .child(spec.name),
              ),
          )
          .child(actions),
      );
    }

    let feature_card = self
      .card(cx)
      .child(Self::section_title(
        IconName::Settings,
        "Monitor command table (134 commands)",
        cx,
      ))
      .child(
        div()
          .text_size(px(12.0))
          .text_color(theme.muted_foreground)
          .child("Query any MSI UART command live with Read, or copy the Lua call for dev:get(...) / dev:set(...)."),
      )
      .child(cat_pills)
      .child(cmd_rows);

    div()
      .w_full()
      .flex()
      .flex_col()
      .gap_4()
      .child(prober_card)
      .child(feature_card)
      .child(recorder_card)
      .child(usb_card)
  }

  fn finish_mouse_record(&mut self, button_name: &str, mods: Modifiers, cx: &mut Context<Self>) {
    let mut parts: Vec<&str> = Vec::new();
    if mods.control {
      parts.push("ctrl");
    }
    if mods.shift {
      parts.push("shift");
    }
    if mods.alt {
      parts.push("alt");
    }
    if mods.platform {
      parts.push("super");
    }
    parts.push(button_name);
    self.recorded_binding = Some((parts.join("+"), true));
    self.record_mode = RecordMode::None;
    cx.notify();
  }

  fn handle_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
    if self.record_mode != RecordMode::Keyboard {
      return;
    }
    let key = event.keystroke.key.as_str();
    if key.eq_ignore_ascii_case("escape") {
      self.record_mode = RecordMode::None;
      cx.notify();
      return;
    }
    if matches!(
      key.to_ascii_lowercase().as_str(),
      "control" | "shift" | "alt" | "meta" | "super"
    ) {
      return;
    }
    let mut parts: Vec<String> = Vec::new();
    let mods = event.keystroke.modifiers;
    if mods.shift {
      parts.push("shift".into());
    }
    if mods.control {
      parts.push("control".into());
    }
    if mods.alt {
      parts.push("alt".into());
    }
    if mods.platform {
      parts.push("super".into());
    }
    let formatted_key = match key {
      "up" => "ArrowUp".into(),
      "down" => "ArrowDown".into(),
      "left" => "ArrowLeft".into(),
      "right" => "ArrowRight".into(),
      "enter" => "Enter".into(),
      "space" => "Space".into(),
      "tab" => "Tab".into(),
      "backspace" => "Backspace".into(),
      other if other.len() == 1 => other.to_ascii_uppercase(),
      other => other.to_string(),
    };
    parts.push(formatted_key);
    self.recorded_binding = Some((parts.join("+"), false));
    self.record_mode = RecordMode::None;
    cx.notify();
  }

  fn render_logs(&self, cx: &mut Context<Self>) -> Div {
    let theme = cx.theme().clone();
    let filtered: Vec<&LogEntry> = self
      .logs
      .iter()
      .filter(|entry| {
        match self.log_filter {
          LogFilter::All => true,
          LogFilter::Events => entry.kind == LogKind::Event,
          LogFilter::Script => entry.kind == LogKind::Script,
          LogFilter::Errors => entry.kind == LogKind::Error,
        }
      })
      .collect();

    let controls = div()
      .flex()
      .flex_wrap()
      .gap_2()
      .items_center()
      .justify_between()
      .child(
        div()
          .flex()
          .gap_1()
          .child(self.filter_btn(LogFilter::All, "All", cx))
          .child(self.filter_btn(LogFilter::Events, "Events", cx))
          .child(self.filter_btn(LogFilter::Script, "Script", cx))
          .child(self.filter_btn(LogFilter::Errors, "Errors", cx)),
      )
      .child(
        div()
          .flex()
          .items_center()
          .gap_2()
          .child(
            Switch::new("logs-auto-scroll")
              .accessibility_label("Auto-scroll to bottom")
              .checked(self.log_auto_scroll)
              .label("Auto-scroll")
              .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.log_auto_scroll = *checked;
                if *checked {
                  this.pending_log_scroll = true;
                  this.scroll_logs_to_bottom();
                }
                cx.notify();
              })),
          )
          .child(
            Button::new("logs-open-file")
              .ghost()
              .small()
              .label("Open Log File")
              .on_click(cx.listener(|this, _, _, cx| {
                this.open_log_file();
                cx.notify();
              })),
          )
          .child(
            Button::new("logs-copy")
              .ghost()
              .small()
              .label("Copy")
              .on_click(cx.listener(|this, _, _, cx| {
                let all_text = this
                  .logs
                  .iter()
                  .filter(|entry| match this.log_filter {
                    LogFilter::All => true,
                    LogFilter::Events => entry.kind == LogKind::Event,
                    LogFilter::Script => entry.kind == LogKind::Script,
                    LogFilter::Errors => entry.kind == LogKind::Error,
                  })
                  .map(|e| {
                    let tag = match e.kind {
                      LogKind::Error => "ERR",
                      LogKind::Script => "SCRIPT",
                      LogKind::Event => "EVT",
                    };
                    format!("[{}] [{tag}] {}", e.timestamp, e.message)
                  })
                  .collect::<Vec<_>>()
                  .join("\n");
                this.copy_text(all_text, "logs", cx);
              })),
          )
          .child(
            Button::new("logs-clear")
              .ghost()
              .small()
              .label("Clear")
              .on_click(cx.listener(|this, _, _, cx| {
                logging::clear();
                this.logs.clear();
                this.log_revision = logging::revision();
                cx.notify();
              })),
          ),
      );

    let log_scroll = &self.scroll[Tab::Logs as usize];
    let mut list = div()
      .w_full()
      .p_3()
      .flex()
      .flex_col()
      .gap_1()
      .font_family("Consolas")
      .text_size(px(11.5));

    if filtered.is_empty() {
      list = list.child(
        div()
          .text_color(theme.muted_foreground)
          .child("No matching log entries."),
      );
    } else {
      let start = filtered.len().saturating_sub(200);
      for entry in &filtered[start..] {
        let color = match entry.kind {
          LogKind::Error => theme.danger,
          LogKind::Script => theme.info,
          LogKind::Event => theme.success,
        };
        let tag = match entry.kind {
          LogKind::Error => "ERR",
          LogKind::Script => "SCRIPT",
          LogKind::Event => "EVT",
        };
        list = list.child(
          div()
            .flex()
            .items_start()
            .gap_2()
            .child(
              div()
                .flex_shrink_0()
                .text_color(theme.muted_foreground)
                .child(entry.timestamp.clone()),
            )
            .child(
              div()
                .flex_shrink_0()
                .text_color(color)
                .child(format!("[{tag}]")),
            )
            .child(
              div()
                .min_w_0()
                .flex_1()
                .whitespace_normal()
                .child(entry.message.clone()),
            ),
        );
      }
    }

    let log_viewport = div()
      .relative()
      .flex_1()
      .min_h_0()
      .w_full()
      .rounded_lg()
      .bg(theme.background)
      .border_1()
      .border_color(theme.border)
      .child(
        div()
          .id("logs-scroll-viewport")
          .size_full()
          .overflow_y_scroll()
          .track_scroll(log_scroll)
          .child(list),
      )
      .child(
        div().absolute().inset_0().child(
          Scrollbar::vertical(log_scroll)
            .id("logs-scrollbar")
            .mode(ScrollbarMode::Always)
            .viewport_from_layout(),
        ),
      );

    self
      .card(cx)
      .flex_1()
      .min_h_0()
      .child(Self::section_title(
        IconName::SquareTerminal,
        "Activity log",
        cx,
      ))
      .child(controls)
      .child(log_viewport)
  }

  fn filter_btn(
    &self,
    filter: LogFilter,
    label: &'static str,
    cx: &mut Context<Self>,
  ) -> impl IntoElement {
    Button::new(SharedString::from(format!("log-filter-{label}")))
      .ghost()
      .small()
      .label(label)
      .selected(self.log_filter == filter)
      .on_click(cx.listener(move |this, _, _, cx| {
        this.log_filter = filter;
        cx.notify();
      }))
  }

  fn render_settings(&self, cx: &mut Context<Self>) -> Div {
    let theme = cx.theme().clone();
    let script_display = self
      .prefs
      .script_path
      .as_ref()
      .map(|p| p.display().to_string())
      .unwrap_or_else(|| "None selected".into());

    let script_card = self
      .card(cx)
      .child(Self::section_title(IconName::FileText, "Script", cx))
      .child(
        div()
          .flex()
          .flex_wrap()
          .items_center()
          .justify_between()
          .gap_2()
          .child(
            div()
              .flex_1()
              .min_w(px(150.0))
              .text_size(px(12.0))
              .whitespace_normal()
              .text_color(theme.muted_foreground)
              .font_family("Consolas")
              .child(script_display),
          )
          .child(
            Button::new("set-browse")
              .small()
              .label("Choose script")
              .on_click(cx.listener(|this, _, _, cx| {
                this.browse_script(cx);
                cx.notify();
              })),
          )
          .child(
            Button::new("set-clear")
              .ghost()
              .small()
              .label("Clear")
              .on_click(cx.listener(|this, _, _, cx| {
                this.prefs.script_path = None;
                let _ = this.prefs.save();
                this.runtime.load_script(None);
                cx.notify();
              })),
          ),
      )
      .child(
        div()
          .flex()
          .items_center()
          .justify_between()
          .gap_3()
          .pt_3()
          .border_t_1()
          .border_color(theme.border)
          .child(
            div()
              .text_size(px(12.0))
              .child("Auto-reload script when saved"),
          )
          .child(
            Switch::new("set-auto-reload")
              .accessibility_label("Auto-reload script when saved")
              .checked(self.prefs.auto_reload)
              .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.prefs.auto_reload = *checked;
                let _ = this.prefs.save();
                this.runtime.set_auto_reload(*checked);
                cx.notify();
              })),
          ),
      )
      .child(
        div()
          .flex()
          .flex_wrap()
          .gap_2()
          .items_center()
          .justify_between()
          .pt_3()
          .border_t_1()
          .border_color(theme.border)
          .child(
            div()
              .text_size(px(12.0))
              .text_color(theme.muted_foreground)
              .child("Export LuaLS type definitions (definitions.lua) next to your script"),
          )
          .child(
            Button::new("set-export-defs")
              .small()
              .ghost()
              .label("Export definitions.lua")
              .on_click(cx.listener(|this, _, _, cx| {
                this.export_definitions();
                cx.notify();
              })),
          ),
      );

    let app_card = self
      .card(cx)
      .child(Self::section_title(
        IconName::Settings,
        "Desktop and tray",
        cx,
      ))
      .child(
        div()
          .flex()
          .items_center()
          .justify_between()
          .gap_3()
          .pt_3()
          .border_t_1()
          .border_color(theme.border)
          .child(div().text_size(px(12.0)).child("Launch at login"))
          .child(
            Switch::new("set-login")
              .accessibility_label("Launch at login")
              .checked(self.prefs.launch_at_login)
              .on_click(cx.listener(|this, checked: &bool, _, cx| {
                match preferences::apply_launch_at_login(*checked) {
                  Ok(()) => {
                    this.prefs.launch_at_login = *checked;
                    let _ = this.prefs.save();
                    this.status_banner = Some(if *checked {
                      "Enabled launch at login".into()
                    } else {
                      "Disabled launch at login".into()
                    });
                  },
                  Err(err) => {
                    this.status_banner = Some(err);
                  },
                }
                cx.notify();
              })),
          ),
      )
      .child(
        div()
          .flex()
          .items_center()
          .justify_between()
          .gap_3()
          .pt_3()
          .border_t_1()
          .border_color(theme.border)
          .child(
            div()
              .text_size(px(12.0))
              .child("Close window to system tray"),
          )
          .child(
            Switch::new("set-close-tray")
              .accessibility_label("Close window to system tray")
              .checked(self.prefs.close_to_tray)
              .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.prefs.close_to_tray = *checked;
                let _ = this.prefs.save();
                cx.notify();
              })),
          ),
      )
      .child(
        div()
          .flex()
          .items_center()
          .justify_between()
          .gap_3()
          .pt_3()
          .border_t_1()
          .border_color(theme.border)
          .child(div().text_size(px(12.0)).child("Start minimized to tray"))
          .child(
            Switch::new("set-start-min")
              .accessibility_label("Start minimized to tray")
              .checked(self.prefs.start_minimized)
              .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.prefs.start_minimized = *checked;
                let _ = this.prefs.save();
                cx.notify();
              })),
          ),
      );

    let appearance_card = self
      .card(cx)
      .child(Self::section_title(IconName::Palette, "Appearance", cx))
      .child(
        div()
          .flex()
          .items_center()
          .justify_between()
          .gap_4()
          .child(
            div()
              .flex()
              .flex_col()
              .gap_0p5()
              .child(div().text_size(px(12.0)).font_medium().child("Theme"))
              .child(
                div()
                  .text_size(px(11.0))
                  .text_color(Palette::MutedText.color(cx))
                  .child("Choose a bundled color palette."),
              ),
          )
          .child(
            div().w(px(240.0)).child(
              Select::new(&self.theme_select)
                .bg(Palette::Input.color(cx))
                .search_placeholder("Search themes…")
                .w_full(),
            ),
          ),
      )
      .child(
        div()
          .flex()
          .items_center()
          .justify_between()
          .gap_4()
          .child(
            div()
              .flex()
              .flex_col()
              .gap_0p5()
              .child(div().text_size(px(12.0)).font_medium().child("Frosted glass"))
              .child(
                div()
                  .text_size(px(11.0))
                  .text_color(Palette::MutedText.color(cx))
                  .child(if theme::glass_supported(cx) {
                    "Use translucent blurred window surfaces."
                  } else {
                    "OS transparency effects are off or unavailable. Solid surfaces are used."
                  }),
              ),
          )
          .child(
            Switch::new("set-glass")
              .checked(self.prefs.frosted_glass)
              .color(Palette::Accent.color(cx))
              .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.prefs.frosted_glass = *checked;
                theme::set_glass(*checked, cx);
                let _ = this.prefs.save();
                cx.notify();
              })),
          ),
      )
      .child(
        div()
          .flex()
          .items_center()
          .justify_between()
          .gap_4()
          .child(
            div()
              .flex()
              .flex_col()
              .gap_0p5()
              .child(div().text_size(px(12.0)).font_medium().child("Glass opacity"))
              .child(
                div()
                  .text_size(px(11.0))
                  .text_color(Palette::MutedText.color(cx))
                  .child("Adjust tint opacity behind translucent surfaces (50%–100%)."),
              ),
          )
          .child(
            div()
              .w(px(240.0))
              .flex()
              .items_center()
              .gap_3()
              .child(div().flex_1().min_w_0().child(Slider::new(&self.glass_opacity)))
              .child(
                div()
                  .w(px(38.0))
                  .text_size(px(12.0))
                  .font_family("Consolas")
                  .text_color(Palette::MutedText.color(cx))
                  .child(format!("{}%", self.prefs.glass_opacity)),
              ),
          ),
      );

    div()
      .w_full()
      .flex()
      .flex_col()
      .gap_4()
      .child(appearance_card)
      .child(script_card)
      .child(app_card)
  }
}

impl Render for MonitorApp {
  fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let content = match self.tab {
      Tab::Overview => self.render_overview(cx),
      Tab::Inspector => self.render_inspector(cx),
      Tab::Logs => self.render_logs(cx),
      Tab::Settings => self.render_settings(cx),
    };

    let tab_index = self.tab as usize;
    if self.tab == Tab::Logs && self.log_auto_scroll && self.pending_log_scroll {
      self.pending_log_scroll = false;
      let log_scroll = self.scroll[Tab::Logs as usize].clone();
      log_scroll.scroll_to_bottom();
      cx.defer(move |cx| {
        log_scroll.scroll_to_bottom();
        cx.refresh_windows();
      });
    }

    let body = if self.tab == Tab::Logs {
      div()
        .flex_1()
        .w_full()
        .min_h_0()
        .max_w(px(920.0))
        .mx_auto()
        .p_5()
        .flex()
        .flex_col()
        .child(content)
    } else {
      let scroll = &self.scroll[tab_index];
      div()
        .relative()
        .flex_1()
        .w_full()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
          div()
            .id(("page-scroll", tab_index))
            .min_h_0()
            .min_w_0()
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .child(
              div()
                .w_full()
                .max_w(px(920.0))
                .mx_auto()
                .p_5()
                .child(content),
            ),
        )
        .child(
          div().absolute().inset_0().child(
            Scrollbar::vertical(scroll)
              .id(("page-scrollbar", tab_index))
              .mode(ScrollbarMode::Always)
              .viewport_from_layout(),
          ),
        )
    };

    let banner = self.status_banner.as_ref().map(|message| {
      div()
        .w_full()
        .max_w(px(920.0))
        .mx_auto()
        .px_5()
        .pt_3()
        .child(
          div()
            .px_3()
            .py_2()
            .rounded_lg()
            .bg(theme.muted)
            .border_l_2()
            .border_color(theme.info)
            .flex()
            .items_center()
            .gap_2()
            .child(Icon::new(IconName::Info).size_4().text_color(theme.info))
            .child(
              div()
                .min_w_0()
                .flex_1()
                .whitespace_normal()
                .text_size(px(12.0))
                .child(message.clone()),
            )
            .child(
              Button::new("dismiss-banner")
                .ghost()
                .small()
                .icon(IconName::Close)
                .accessibility_label("Dismiss message")
                .tooltip("Dismiss message")
                .on_click(cx.listener(|this, _, _, cx| {
                  this.status_banner = None;
                  cx.notify();
                })),
            ),
        )
    });

    div()
      .track_focus(&self.focus_handle)
      .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
        this.handle_key_down(event, cx);
      }))
      .size_full()
      .flex()
      .flex_col()
      .bg(theme::window_surface(cx))
      .text_color(Palette::Text.color(cx))
      .text_size(px(14.0))
      .child(
        TitleBar::new()
          .border_0()
          .bg(Palette::TitleBar.color(cx))
          .text_color(Palette::Text.color(cx))
          .child(self.render_title_bar_left(cx)),
      )
      .child(self.render_header(cx))
      .children(banner)
      .child(body)
  }
}

#[cfg(target_os = "windows")]
fn find_main_hwnd() -> Option<windows::Win32::Foundation::HWND> {
  use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
  use windows::core::w;
  unsafe { FindWindowW(None, w!("MSI Monitor Ctrl")).ok() }.filter(|h| !h.is_invalid())
}

#[cfg(target_os = "windows")]
fn hide_main_window_win32() -> bool {
  use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
  use windows::Win32::UI::WindowsAndMessaging::ShowWindow;
  if let Some(hwnd) = find_main_hwnd() {
    unsafe {
      let _ = ShowWindow(hwnd, SW_HIDE);
    }
    return true;
  }
  false
}

#[cfg(target_os = "windows")]
fn show_main_window_win32() {
  use windows::Win32::UI::WindowsAndMessaging::SW_RESTORE;
  use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;
  use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
  use windows::Win32::UI::WindowsAndMessaging::ShowWindow;
  if let Some(hwnd) = find_main_hwnd() {
    unsafe {
      let _ = ShowWindow(hwnd, SW_SHOW);
      let _ = ShowWindow(hwnd, SW_RESTORE);
      let _ = SetForegroundWindow(hwnd);
    }
  }
}

pub fn run_gui() -> Result<(), Box<crate::errors::StdError>> {
  crate::runtime::install_ctrlc_handler();
  let prefs = Preferences::load();
  let start_minimized = prefs.start_minimized;

  gpui_kit::application()
    .with_assets(gpui_kit::assets::Assets)
    .run(move |cx| {
      gpui_kit::init(cx);
      theme::init(cx);
      theme::init_glass(prefs.frosted_glass, prefs.glass_opacity, cx);
      theme::apply(&prefs.theme, cx);

      // Start the runtime after GPUI has initialized NSApplication on macOS so
      // Carbon's GetApplicationEventTarget() is active for global hotkeys.
      let runtime = match RuntimeHandle::start(prefs.script_path.clone(), prefs.auto_reload) {
        Ok(rt) => rt,
        Err(err) => {
          tracing::error!("Failed to start script runtime: {err}");
          cx.quit();
          return;
        },
      };

      let tray = TrayController::new().ok();
      let runtime_close = runtime.clone();
      cx.on_window_closed(move |cx, _| {
        if cx.windows().is_empty() {
          runtime_close.shutdown();
          cx.defer(|cx| cx.quit());
        }
      })
      .detach();

      let mut options = TitleBar::window_options();
      options.window_min_size = Some(size(px(440.0), px(360.0)));
      options.window_background = theme::background_appearance(cx);
      if let Some(tb) = options.titlebar.as_mut() {
        tb.title = Some("MSI Monitor Ctrl".into());
      }
      options.show = !start_minimized;
      options.focus = !start_minimized;
      options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
        None,
        size(px(800.0), px(640.0)),
        cx,
      )));

      let _ = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| MonitorApp::new(prefs, runtime, tray, window, cx));
        let weak = view.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
          let close_to_tray = weak
            .read_with(cx, |app, _| app.prefs.close_to_tray && app.tray.is_some())
            .unwrap_or(false);
          if close_to_tray {
            #[cfg(target_os = "windows")]
            if hide_main_window_win32() {
              return false;
            }
            #[cfg(target_os = "macos")]
            {
              cx.hide();
              return false;
            }
          }
          true
        });
        cx.new(|cx| gpui_kit::base::Root::new(view, window, cx).bg(transparent_black()))
      });

      if !start_minimized {
        cx.activate(true);
      }
    });

  Ok(())
}
