use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use device_query::DeviceQuery;
use display_info::DisplayInfo;
use enigo::Direction;
use enigo::Key;
use enigo::Keyboard;
use global_hotkey::GlobalHotKeyEvent;
use global_hotkey::HotKeyState;
use mlua::Lua;
use mouse_position::mouse_position::Mouse as MousePos;
use nusb::hotplug::HotplugEvent;
use tao::event::Event;
use tao::event_loop::ControlFlow;
use tao::event_loop::EventLoop;
use tracing::Level;
use tracing::event;

use crate::find_screen_edge;
use crate::mouse_hotkeys::MouseInput;
use crate::state::AppState;

const SCREEN_EDGE_INTERVAL: Duration = Duration::from_millis(50);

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

pub enum AppEvent {
  Hotkey(GlobalHotKeyEvent),
  MouseInput(MouseInput),
  Hotplug(HotplugEvent),
}

fn wait_for_next_check(next_interval: Option<Instant>, next_edge: Option<Instant>) -> ControlFlow {
  next_interval
    .into_iter()
    .chain(next_edge)
    .min()
    .map_or(ControlFlow::Wait, ControlFlow::WaitUntil)
}

pub fn run_loop(
  event_loop: EventLoop<AppEvent>,
  _lua: Lua,
  state: AppState,
) -> Result<(), mlua::Error> {
  if crate::state::DO_MAIN_LOOP.load(Ordering::Relaxed) {
    event!(Level::INFO, "starting main loop");
    let hotkeys_clone = state.hotkeys.clone();
    let hotplug_clone = state.hotplug.clone();
    let devices_clone = state.devices.clone();
    let interval_callbacks_clone = state.interval_callbacks.clone();
    let screen_edge_clone = state.screen_edge.clone();
    let mut last_screen_edge: Option<&'static str> = None;
    let mut last_edge_check = Instant::now();
    let mut cached_displays: Vec<DisplayInfo> = Vec::new();
    let mut last_displays_refresh: Option<Instant> = None;
    event_loop.run(move |event, _, control_flow| {
      if let Event::MainEventsCleared = event {
        if screen_edge_clone.lock().unwrap().is_some()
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
              && let Some(cb) = screen_edge_clone.lock().unwrap().as_ref()
              && let Err(err) = cb.call::<()>((e,))
            {
              event!(Level::ERROR, "screen_edge callback: {}", err);
            }
            last_screen_edge = edge;
          }
        }

        let mut next_interval = None;
        if let Ok(mut ic) = interval_callbacks_clone.lock() {
          for (callback, (lo, hi), deadline) in ic.values_mut() {
            if Instant::now() >= *deadline {
              if let Err(err) = callback.call::<()>(()) {
                event!(Level::ERROR, "interval callback: {}", err);
              }
              let interval = rand::random_range(*lo..=*hi);
              *deadline = Instant::now() + Duration::from_millis(interval);
            }
            next_interval =
              Some(next_interval.map_or(*deadline, |next: Instant| next.min(*deadline)));
          }
        }

        let next_edge_check = screen_edge_clone
          .lock()
          .unwrap()
          .is_some()
          .then_some(last_edge_check + SCREEN_EDGE_INTERVAL);
        *control_flow = wait_for_next_check(next_interval, next_edge_check);
      } else if let Event::UserEvent(AppEvent::Hotkey(hk_event)) = event {
        let hk = hotkeys_clone.lock().unwrap();
        for (hk, (_, callback)) in hk.iter() {
          if hk.id() == hk_event.id()
            && hk_event.state == HotKeyState::Released
            && let Err(err) = callback.call::<()>((hk.to_string(),))
          {
            event!(Level::ERROR, "hotkey callback: {}", err);
          }
        }
      } else if let Event::UserEvent(AppEvent::MouseInput(input)) = event {
        let binding = state.mouse_hotkeys.lock().unwrap().on_input(input);
        if let Some((name, callback)) = binding
          && let Err(err) = callback.call::<()>(name)
        {
          event!(Level::ERROR, "mouse hotkey callback: {}", err);
        }
      } else if let Event::UserEvent(AppEvent::Hotplug(hotplug_event)) = event {
        let hp = hotplug_clone.lock().unwrap();
        if let HotplugEvent::Connected(_) = hotplug_event {
          // When we connect again, make sure all our modifier keys are not pressed down.
          let device_state = device_query::DeviceState::new();
          let keys = device_state.get_keys();
          let mut enigo = state.enigo.lock().unwrap();
          for (dq_key, enigo_key) in MODIFIER_RELEASES {
            if keys.contains(dq_key)
              && let Err(e) = enigo.0.key(*enigo_key, Direction::Release)
            {
              event!(Level::ERROR, "simulate key release {:?}: {}", enigo_key, e);
            }
          }
        }

        if let Some(cb) = hp.clone() {
          match hotplug_event {
            HotplugEvent::Connected(d) => {
              if let Err(err) = cb.call::<()>(("connected", d.vendor_id(), d.product_id())) {
                event!(Level::ERROR, "hotplug connected callback: {}", err);
              }
              let mut devices = devices_clone.lock().unwrap();
              devices.insert(d.id(), d);
            },
            HotplugEvent::Disconnected(id) => {
              let mut devices = devices_clone.lock().unwrap();
              if let Some(d) = devices.get(&id) {
                if let Err(err) = cb.call::<()>(("disconnected", d.vendor_id(), d.product_id())) {
                  event!(Level::ERROR, "hotplug disconnected callback: {}", err);
                }
                devices.remove(&id);
              }
            },
          };
        };
      }
    });
  }

  Ok(())
}
