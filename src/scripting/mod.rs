use std::sync::Arc;

mod lua;

pub(crate) use lua::Script;

pub(crate) type Callback<Args> = Arc<dyn Fn(Args) -> Result<(), String> + Send + Sync>;
type Output = Arc<dyn Fn(String, bool) + Send + Sync>;

pub(crate) struct LoadError {
  pub message: String,
  pub log_message: Option<String>,
}

impl LoadError {
  fn reported(message: String) -> Self {
    Self {
      log_message: Some(message.clone()),
      message,
    }
  }
}
