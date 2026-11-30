use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use enigo::Enigo;
use global_hotkey::GlobalHotKeyManager;
use global_hotkey::hotkey::HotKey;
use nusb::DeviceId;
use nusb::DeviceInfo;

use crate::errors::StdError;
use crate::mouse_hotkeys::MouseHotkeys;
use crate::mouse_hotkeys::MouseSink;
use crate::scripting::Callback;

pub struct WrappedHotKeyManager(pub GlobalHotKeyManager);
#[cfg(target_os = "windows")]
unsafe impl Send for WrappedHotKeyManager {}
#[cfg(target_os = "windows")]
unsafe impl Sync for WrappedHotKeyManager {}

pub struct WrappedEnigo(pub Enigo);
#[cfg(target_os = "windows")]
unsafe impl Send for WrappedEnigo {}
#[cfg(target_os = "windows")]
unsafe impl Sync for WrappedEnigo {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptEvent {
  Hotkey {
    id: usize,
    binding: String,
  },
  Mouse {
    id: usize,
    binding: String,
  },
  Hotplug {
    id: usize,
    status: &'static str,
    vendor_id: u16,
    product_id: u16,
  },
  ScreenEdge {
    id: usize,
    edge: &'static str,
  },
  Timer {
    id: usize,
  },
}

pub enum EventSubscription {
  Hotkey(HotKey),
  Mouse(String),
  Hotplug(Callback<(&'static str, u16, u16)>),
  ScreenEdge(Callback<&'static str>),
}

fn next_event_id() -> usize {
  static NEXT_EVENT_ID: AtomicUsize = AtomicUsize::new(1);
  NEXT_EVENT_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
pub struct AppState {
  pub hotkeys: Arc<Mutex<HashMap<HotKey, (String, Callback<String>)>>>,
  pub mouse_hotkeys: Arc<Mutex<MouseHotkeys>>,
  pub hk_manager: Arc<Mutex<WrappedHotKeyManager>>,
  pub hotplug: Arc<Mutex<Option<Callback<(&'static str, u16, u16)>>>>,
  pub screen_edge: Arc<Mutex<Option<Callback<&'static str>>>>,
  pub event_subscriptions: Arc<Mutex<HashMap<usize, EventSubscription>>>,
  pub event_queue: Arc<Mutex<VecDeque<ScriptEvent>>>,
  pub intervals: Arc<Intervals>,
  pub devices: Arc<Mutex<HashMap<DeviceId, DeviceInfo>>>,
  pub enigo: Arc<Mutex<WrappedEnigo>>,
}

impl AppState {
  pub fn clear_registrations(&self) {
    let registered: Vec<_> = self
      .hotkeys
      .lock()
      .unwrap()
      .drain()
      .map(|(key, _)| key)
      .collect();
    if !registered.is_empty() {
      let _ = self
        .hk_manager
        .lock()
        .unwrap()
        .0
        .unregister_all(&registered);
    }
    self.mouse_hotkeys.lock().unwrap().clear();
    *self.hotplug.lock().unwrap() = None;
    *self.screen_edge.lock().unwrap() = None;
    self.event_subscriptions.lock().unwrap().clear();
    self.event_queue.lock().unwrap().clear();
    self.intervals.clear();
  }

  pub fn drain_events(&self) -> Vec<ScriptEvent> {
    self.event_queue.lock().unwrap().drain(..).collect()
  }

  pub fn subscribe_hotkey(&self, binding: String) -> Result<usize, Box<StdError>> {
    let id = next_event_id();
    let queue = Arc::clone(&self.event_queue);
    let cb: Callback<String> = Arc::new(move |fired| {
      queue.lock().unwrap().push_back(ScriptEvent::Hotkey {
        id,
        binding: fired,
      });
      Ok(())
    });
    let hk = self.register_hotkey(binding, cb)?;
    self
      .event_subscriptions
      .lock()
      .unwrap()
      .insert(id, EventSubscription::Hotkey(hk));
    Ok(id)
  }

  pub fn subscribe_mouse(
    &self,
    binding: String,
    sink: &MouseSink,
  ) -> Result<usize, Box<StdError>> {
    let id = next_event_id();
    let queue = Arc::clone(&self.event_queue);
    let cb: Callback<String> = Arc::new(move |fired| {
      queue.lock().unwrap().push_back(ScriptEvent::Mouse {
        id,
        binding: fired,
      });
      Ok(())
    });
    self
      .mouse_hotkeys
      .lock()
      .unwrap()
      .register(binding.clone(), cb, sink)?;
    self
      .event_subscriptions
      .lock()
      .unwrap()
      .insert(id, EventSubscription::Mouse(binding));
    Ok(id)
  }

  pub fn subscribe_hotplug(&self) -> usize {
    let id = next_event_id();
    let queue = Arc::clone(&self.event_queue);
    let cb: Callback<(&'static str, u16, u16)> =
      Arc::new(move |(status, vendor_id, product_id)| {
        queue.lock().unwrap().push_back(ScriptEvent::Hotplug {
          id,
          status,
          vendor_id,
          product_id,
        });
        Ok(())
      });
    *self.hotplug.lock().unwrap() = Some(Arc::clone(&cb));
    self
      .event_subscriptions
      .lock()
      .unwrap()
      .insert(id, EventSubscription::Hotplug(cb));
    id
  }

  pub fn subscribe_screen_edge(&self) -> usize {
    let id = next_event_id();
    let queue = Arc::clone(&self.event_queue);
    let cb: Callback<&'static str> = Arc::new(move |edge| {
      queue
        .lock()
        .unwrap()
        .push_back(ScriptEvent::ScreenEdge { id, edge });
      Ok(())
    });
    *self.screen_edge.lock().unwrap() = Some(Arc::clone(&cb));
    self
      .event_subscriptions
      .lock()
      .unwrap()
      .insert(id, EventSubscription::ScreenEdge(cb));
    id
  }

  pub fn cancel_event(&self, id: usize) {
    let Some(subscription) = self.event_subscriptions.lock().unwrap().remove(&id) else {
      return;
    };
    match subscription {
      EventSubscription::Hotkey(hk) => self.unregister_hotkey(hk),
      EventSubscription::Mouse(binding) => {
        self.mouse_hotkeys.lock().unwrap().unregister(&binding);
      },
      EventSubscription::Hotplug(cb) => {
        let mut slot = self.hotplug.lock().unwrap();
        if slot.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, &cb)) {
          *slot = None;
        }
      },
      EventSubscription::ScreenEdge(cb) => {
        let mut slot = self.screen_edge.lock().unwrap();
        if slot.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, &cb)) {
          *slot = None;
        }
      },
    }
  }

  pub fn register_hotkey(
    &self,
    binding: String,
    callback: Callback<String>,
  ) -> Result<HotKey, Box<StdError>> {
    let hotkey = binding.parse::<HotKey>()?;
    self.hk_manager.lock().unwrap().0.register(hotkey)?;
    self
      .hotkeys
      .lock()
      .unwrap()
      .insert(hotkey, (binding, callback));
    Ok(hotkey)
  }

  pub fn unregister_hotkey(&self, hotkey: HotKey) {
    if self.hotkeys.lock().unwrap().remove(&hotkey).is_some() {
      let _ = self.hk_manager.lock().unwrap().0.unregister(hotkey);
    }
  }
}

struct Interval {
  callback: Callback<()>,
  min_ms: u64,
  max_ms: u64,
  deadline: Instant,
}

#[derive(Default)]
pub struct Intervals(Mutex<HashMap<usize, Interval>>);

impl Intervals {
  pub fn register_event(
    &self,
    min_ms: u64,
    max_ms: u64,
    queue: Arc<Mutex<VecDeque<ScriptEvent>>>,
  ) -> Result<usize, &'static str> {
    if min_ms > max_ms {
      return Err("lo_interval must be <= hi_interval");
    }
    let now = Instant::now();
    if now.checked_add(Duration::from_millis(max_ms)).is_none() {
      return Err("interval exceeds the supported duration");
    }
    let id = Self::next_id();
    let deadline = now + Duration::from_millis(rand::random_range(min_ms..=max_ms));
    let callback: Callback<()> = Arc::new(move |()| {
      queue.lock().unwrap().push_back(ScriptEvent::Timer { id });
      Ok(())
    });
    self.0.lock().unwrap().insert(
      id,
      Interval {
        callback,
        min_ms,
        max_ms,
        deadline,
      },
    );
    Ok(id)
  }

  fn next_id() -> usize {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(1);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
  }

  pub fn register(
    &self,
    min_ms: u64,
    max_ms: u64,
    callback: Callback<()>,
  ) -> Result<usize, &'static str> {
    if min_ms > max_ms {
      return Err("lo_interval must be <= hi_interval");
    }
    let now = Instant::now();
    if now.checked_add(Duration::from_millis(max_ms)).is_none() {
      return Err("interval exceeds the supported duration");
    }
    let id = Self::next_id();
    let deadline = now + Duration::from_millis(rand::random_range(min_ms..=max_ms));
    self.0.lock().unwrap().insert(
      id,
      Interval {
        callback,
        min_ms,
        max_ms,
        deadline,
      },
    );
    Ok(id)
  }

  pub fn remove(&self, id: usize) {
    self.0.lock().unwrap().remove(&id);
  }

  pub fn clear(&self) {
    self.0.lock().unwrap().clear();
  }

  pub fn len(&self) -> usize {
    self.0.lock().unwrap().len()
  }

  pub fn poll(&self, mut report_error: impl FnMut(String)) -> Option<Instant> {
    let now = Instant::now();
    let due: Vec<_> = self
      .0
      .lock()
      .unwrap()
      .iter()
      .filter(|(_, interval)| interval.deadline <= now)
      .map(|(&id, _)| id)
      .collect();
    for id in due {
      // A callback can remove either its own timer or another pending timer.
      let callback = self
        .0
        .lock()
        .unwrap()
        .get(&id)
        .map(|interval| Arc::clone(&interval.callback));
      if let Some(callback) = callback {
        if let Err(err) = callback(()) {
          report_error(err);
        }
        if let Some(interval) = self.0.lock().unwrap().get_mut(&id) {
          let delay = Duration::from_millis(rand::random_range(interval.min_ms..=interval.max_ms));
          interval.deadline = Instant::now()
            .checked_add(delay)
            .unwrap_or(interval.deadline);
        }
      }
    }
    self
      .0
      .lock()
      .unwrap()
      .values()
      .map(|interval| interval.deadline)
      .min()
  }
}

#[cfg(test)]
mod tests;
