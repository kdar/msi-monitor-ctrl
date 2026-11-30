use super::*;

#[test]
fn preferences_round_trip() {
  let dir = std::env::temp_dir().join("msi-monitor-ctrl-prefs-test");
  let _ = std::fs::remove_dir_all(&dir);
  let path = dir.join("preferences.json");

  let mut prefs = Preferences {
    script_path: Some(PathBuf::from("C:/scripts/monitor.lua")),
    last_script_dir: Some(PathBuf::from("C:/scripts")),
    auto_reload: false,
    close_to_tray: true,
    start_minimized: true,
    launch_at_login: false,
    theme: "Tokyo Night".into(),
    frosted_glass: true,
    glass_opacity: 82,
    custom_input_labels: BTreeMap::new(),
    custom_kvm_labels: BTreeMap::new(),
  };
  prefs.custom_input_labels.insert(3, "MacBook USB-C".into());
  prefs.save_to(&path).unwrap();

  let loaded = Preferences::load_from(&path);
  assert_eq!(loaded, prefs);

  let _ = std::fs::remove_dir_all(&dir);
}
