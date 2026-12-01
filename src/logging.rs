use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use chrono::Local;
use directories::ProjectDirs;
use tracing::Event;
use tracing::Level;
use tracing::Subscriber;
use tracing::field::Field;
use tracing::field::Visit;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::errors::StdError;

const MAX_LOGS: usize = 500;
const CRATE_TARGET_PREFIX: &str = "msi_monitor_ctrl";
pub const SCRIPT_TARGET: &str = "msi_monitor_ctrl::script";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
  Event,
  Script,
  Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
  pub timestamp: String,
  pub kind: LogKind,
  pub target: String,
  pub source: Option<String>,
  pub message: String,
}

struct LogStore {
  entries: Mutex<VecDeque<LogEntry>>,
  revision: AtomicU64,
}

impl LogStore {
  fn new() -> Self {
    Self {
      entries: Mutex::new(VecDeque::with_capacity(MAX_LOGS)),
      revision: AtomicU64::new(0),
    }
  }

  fn push(&self, entry: LogEntry) {
    let mut guard = self.entries.lock().unwrap();
    guard.push_back(entry);
    while guard.len() > MAX_LOGS {
      guard.pop_front();
    }
    self.revision.fetch_add(1, Ordering::Relaxed);
  }

  fn snapshot(&self) -> Vec<LogEntry> {
    self.entries.lock().unwrap().iter().cloned().collect()
  }

  fn clear(&self) {
    self.entries.lock().unwrap().clear();
    self.revision.fetch_add(1, Ordering::Relaxed);
  }

  fn revision(&self) -> u64 {
    self.revision.load(Ordering::Relaxed)
  }
}

fn store() -> &'static LogStore {
  static STORE: OnceLock<LogStore> = OnceLock::new();
  STORE.get_or_init(LogStore::new)
}

pub fn entries() -> Vec<LogEntry> {
  store().snapshot()
}

pub fn revision() -> u64 {
  store().revision()
}

pub fn clear() {
  store().clear();
}

pub fn log_dir() -> Option<PathBuf> {
  ProjectDirs::from("com", "kdar", env!("CARGO_CRATE_NAME"))
    .map(|dirs| dirs.data_local_dir().to_path_buf())
}

pub fn log_file_path() -> Option<PathBuf> {
  log_dir().map(|dir| dir.join("app.log"))
}

pub fn setup() -> Result<(), Box<StdError>> {
  let dir = log_dir().ok_or("could not find project dir")?;
  let file_appender = tracing_appender::rolling::never(&dir, "app.log");

  let filter = EnvFilter::try_from_default_env()
    .unwrap_or_else(|_| EnvFilter::new("msi_monitor_ctrl=info,warn"));

  tracing_subscriber::registry()
    .with(filter)
    .with(
      tracing_subscriber::fmt::layer()
        .with_writer(file_appender)
        .with_file(true)
        .with_line_number(true)
        .with_target(true)
        .with_ansi(false),
    )
    .with(tracing_subscriber::fmt::layer().pretty())
    .with(GuiLogLayer)
    .init();

  Ok(())
}

struct GuiLogLayer;

#[derive(Default)]
struct MessageVisitor {
  message: Option<String>,
  extra: String,
}

impl Visit for MessageVisitor {
  fn record_str(&mut self, field: &Field, value: &str) {
    if field.name() == "message" {
      self.message = Some(value.to_string());
    } else {
      if !self.extra.is_empty() {
        self.extra.push_str(", ");
      }
      let _ = write!(self.extra, "{}={value}", field.name());
    }
  }

  fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
    if field.name() == "message" {
      self.message = Some(format!("{value:?}"));
    } else {
      if !self.extra.is_empty() {
        self.extra.push_str(", ");
      }
      let _ = write!(self.extra, "{}={value:?}", field.name());
    }
  }
}

impl MessageVisitor {
  fn finish(self) -> String {
    match (self.message, self.extra.is_empty()) {
      (Some(msg), true) => msg,
      (Some(msg), false) => format!("{msg} ({})", self.extra),
      (None, false) => self.extra,
      (None, true) => String::new(),
    }
  }
}

fn classify_kind(level: &Level, target: &str) -> LogKind {
  if matches!(*level, Level::ERROR | Level::WARN) {
    LogKind::Error
  } else if target == SCRIPT_TARGET || target.starts_with("msi_monitor_ctrl::script") {
    LogKind::Script
  } else {
    LogKind::Event
  }
}

fn format_source(file: Option<&str>, line: Option<u32>) -> Option<String> {
  let file_name = file.and_then(|f| Path::new(f).file_name())?.to_string_lossy();
  Some(match line {
    Some(l) => format!("{file_name}:{l}"),
    None => file_name.into_owned(),
  })
}

impl<S: Subscriber> Layer<S> for GuiLogLayer {
  fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
    let meta = event.metadata();
    let target = meta.target();
    if !target.starts_with(CRATE_TARGET_PREFIX) {
      return;
    }

    let mut visitor = MessageVisitor::default();
    event.record(&mut visitor);
    let message = visitor.finish();
    if message.is_empty() {
      return;
    }

    let kind = classify_kind(meta.level(), target);
    let source = if kind == LogKind::Script {
      None
    } else {
      format_source(meta.file(), meta.line())
    };

    store().push(LogEntry {
      timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
      kind,
      target: target.to_string(),
      source,
      message,
    });
  }
}

#[cfg(test)]
mod tests;
