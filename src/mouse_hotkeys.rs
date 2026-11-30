use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::thread;

use global_hotkey::hotkey::Modifiers;

use crate::scripting::Callback;

pub type MouseSink = Arc<dyn Fn(MouseInput) + Send + Sync>;

#[cfg(target_os = "linux")]
#[path = "mouse_hotkeys/linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "mouse_hotkeys/macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "mouse_hotkeys/windows.rs"]
mod platform;

#[derive(Copy, Clone, Debug, Eq, Hash, PartialEq)]
pub enum MouseButton {
  Left,
  Middle,
  Right,
  Back,
  Forward,
}

#[derive(Copy, Clone, Debug, Eq, Hash, PartialEq)]
struct MouseHotkey {
  button: MouseButton,
  modifiers: Modifiers,
}

impl MouseHotkey {
  fn parse(binding: &str) -> Result<Self, String> {
    let mut tokens = binding.rsplit('+').map(str::trim);
    let button = match tokens
      .next()
      .unwrap_or_default()
      .to_ascii_lowercase()
      .as_str()
    {
      "mouseleft" => MouseButton::Left,
      "mousemiddle" => MouseButton::Middle,
      "mouseright" => MouseButton::Right,
      "mouseback" => MouseButton::Back,
      "mouseforward" => MouseButton::Forward,
      other => return Err(format!("invalid mouse button {other:?} in {binding:?}")),
    };
    let mut modifiers = Modifiers::empty();
    for token in tokens {
      let modifier = match token.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Modifiers::CONTROL,
        "alt" | "option" => Modifiers::ALT,
        "shift" => Modifiers::SHIFT,
        "super" | "cmd" | "command" | "win" => Modifiers::META,
        _ => return Err(format!("invalid mouse hotkey modifier {token:?}")),
      };
      if modifiers.contains(modifier) {
        return Err(format!("duplicate mouse hotkey modifier {token:?}"));
      }
      modifiers.insert(modifier);
    }
    Ok(Self {
      button,
      modifiers,
    })
  }
}

pub enum MouseInput {
  Pressed(MouseButton, Modifiers),
  Released(MouseButton),
}

#[derive(Default)]
struct FilterState {
  active: HashSet<MouseHotkey>,
  swallowed: HashSet<MouseButton>,
}

/// Fast, lock-minimal filter shared with the OS mouse hook thread so matched
/// mouse hotkey clicks (both press and paired release) can be swallowed before
/// reaching the focused application.
#[derive(Clone, Default)]
pub(super) struct MouseFilter(Arc<Mutex<FilterState>>);

impl MouseFilter {
  fn insert(&self, hotkey: MouseHotkey) {
    self.0.lock().unwrap().active.insert(hotkey);
  }

  fn remove(&self, hotkey: &MouseHotkey) {
    let mut state = self.0.lock().unwrap();
    state.active.remove(hotkey);
  }

  fn clear(&self) {
    let mut state = self.0.lock().unwrap();
    state.active.clear();
    state.swallowed.clear();
  }

  #[cfg_attr(target_os = "linux", allow(dead_code))]
  pub(super) fn should_swallow(&self, input: &MouseInput) -> bool {
    let mut state = self.0.lock().unwrap();
    match *input {
      MouseInput::Pressed(button, modifiers) => {
        let matched = state.active.contains(&MouseHotkey {
          button,
          modifiers,
        });
        if matched {
          state.swallowed.insert(button);
        } else {
          state.swallowed.remove(&button);
        }
        matched
      },
      MouseInput::Released(button) => state.swallowed.remove(&button),
    }
  }
}

#[derive(Default)]
pub struct MouseHotkeys {
  bindings: HashMap<MouseHotkey, (String, Callback<String>)>,
  pressed: HashMap<MouseButton, Option<MouseHotkey>>,
  filter: MouseFilter,
  listener_started: bool,
}

impl MouseHotkeys {
  pub fn register(
    &mut self,
    name: String,
    callback: Callback<String>,
    sink: &MouseSink,
  ) -> Result<(), String> {
    let hotkey = MouseHotkey::parse(&name)?;
    if self.bindings.contains_key(&hotkey) {
      return Err(format!("mouse hotkey already registered: {name}"));
    }
    if !self.listener_started {
      start_listener(Arc::clone(sink), self.filter.clone())?;
      self.listener_started = true;
    }
    self.filter.insert(hotkey);
    self.bindings.insert(hotkey, (name, callback));
    Ok(())
  }

  pub fn clear(&mut self) {
    self.bindings.clear();
    self.pressed.clear();
    self.filter.clear();
  }

  pub fn unregister(&mut self, name: &str) -> bool {
    let Ok(hotkey) = MouseHotkey::parse(name) else {
      return false;
    };
    let removed = self.bindings.remove(&hotkey).is_some();
    if removed {
      self.filter.remove(&hotkey);
      self.pressed.retain(|_, active| *active != Some(hotkey));
    }
    removed
  }

  pub fn names(&self) -> Vec<String> {
    let mut names: Vec<String> = self.bindings.values().map(|(n, _)| n.clone()).collect();
    names.sort();
    names
  }

  pub fn on_input(&mut self, input: MouseInput) -> Option<(String, Callback<String>)> {
    match input {
      MouseInput::Pressed(button, modifiers) => {
        let hotkey = MouseHotkey {
          button,
          modifiers,
        };
        let matched = self.bindings.contains_key(&hotkey).then_some(hotkey);
        self.pressed.insert(button, matched);
        None
      },
      MouseInput::Released(button) => {
        let hotkey = self.pressed.remove(&button).flatten()?;
        self.bindings.get(&hotkey).cloned()
      },
    }
  }
}

fn start_listener(sink: MouseSink, filter: MouseFilter) -> Result<(), String> {
  let (ready_tx, ready_rx) = mpsc::channel();
  thread::Builder::new()
    .name("mouse-hotkeys".into())
    .spawn(move || {
      let mut listening = false;
      let result = platform::listen(sink, filter, || {
        listening = true;
        let _ = ready_tx.send(Ok(()));
      });
      if let Err(err) = result {
        if listening {
          tracing::error!("mouse listener stopped: {err}");
        } else {
          let _ = ready_tx.send(Err(err));
        }
      }
    })
    .map_err(|err| format!("could not start mouse listener: {err}"))?;
  ready_rx
    .recv()
    .map_err(|_| "mouse listener exited during setup".to_string())?
}

#[cfg(test)]
mod tests;
