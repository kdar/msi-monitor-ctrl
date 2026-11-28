use std::collections::HashMap;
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

#[derive(Clone)]
pub struct AppState {
  pub hotkeys: Arc<Mutex<HashMap<HotKey, (String, Callback<String>)>>>,
  pub mouse_hotkeys: Arc<Mutex<MouseHotkeys>>,
  pub hk_manager: Arc<Mutex<WrappedHotKeyManager>>,
  pub hotplug: Arc<Mutex<Option<Callback<(&'static str, u16, u16)>>>>,
  pub screen_edge: Arc<Mutex<Option<Callback<&'static str>>>>,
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
    self.intervals.clear();
  }

  pub fn register_hotkey(
    &self,
    binding: String,
    callback: Callback<String>,
  ) -> Result<(), Box<StdError>> {
    let hotkey = binding.parse::<HotKey>()?;
    self.hk_manager.lock().unwrap().0.register(hotkey)?;
    self
      .hotkeys
      .lock()
      .unwrap()
      .insert(hotkey, (binding, callback));
    Ok(())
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
    static NEXT_ID: AtomicUsize = AtomicUsize::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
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
mod tests {
  use super::*;

  #[test]
  fn interval_callback_can_remove_itself() {
    let intervals = Arc::new(Intervals::default());
    let timer_id = Arc::new(AtomicUsize::new(0));
    let callback = {
      let intervals = Arc::downgrade(&intervals);
      let timer_id = Arc::clone(&timer_id);
      Arc::new(move |()| {
        intervals
          .upgrade()
          .unwrap()
          .remove(timer_id.load(Ordering::Relaxed));
        Ok(())
      })
    };
    timer_id.store(
      intervals.register(0, 0, callback).unwrap(),
      Ordering::Relaxed,
    );
    assert!(intervals.poll(|err| panic!("{err}")).is_none());
    assert_eq!(intervals.len(), 0);
  }
}
