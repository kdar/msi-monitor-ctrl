use super::*;

#[test]
fn classifies_log_kinds_and_formats_source_locations() {
  assert_eq!(
    classify_kind(&Level::ERROR, "msi_monitor_ctrl::runtime"),
    LogKind::Error
  );
  assert_eq!(
    classify_kind(&Level::WARN, "msi_monitor_ctrl::script"),
    LogKind::Error
  );
  assert_eq!(
    classify_kind(&Level::INFO, SCRIPT_TARGET),
    LogKind::Script
  );
  assert_eq!(
    classify_kind(&Level::INFO, "msi_monitor_ctrl::runtime"),
    LogKind::Event
  );

  assert_eq!(
    format_source(Some("src/runtime.rs"), Some(42)),
    Some("runtime.rs:42".into())
  );
  assert_eq!(format_source(None, Some(42)), None);
}
