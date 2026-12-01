use global_hotkey::hotkey::HotKey;

use super::*;

#[test]
#[ignore = "requires a Windows desktop to register global hotkeys"]
fn execute_and_exit_work_from_lua_and_javascript_callbacks() {
  const HOTKEY: &str = "ctrl+alt+shift+F12";
  let runtime = RuntimeHandle::start(None, false).unwrap();
  struct Worker(RuntimeHandle);
  impl Drop for Worker {
    fn drop(&mut self) {
      self.0.shutdown();
    }
  }
  let worker = Worker(runtime);
  let runtime = &worker.0;
  let wait_for = |condition: &dyn Fn() -> bool| {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
      assert!(Instant::now() < deadline, "{:?}", crate::logging::entries());
      thread::sleep(Duration::from_millis(20));
    }
  };
  let programs = [
    (
      "lua",
      r#"
      assert(execute("cmd.exe", {"/d", "/c", "exit", "0"}) == 0)
      assert(not pcall(execute, "msi-monitor-test-missing-program.exe"))
      register_interval(60000, 60000, function() end)
      register_hotkey("ctrl+alt+shift+F12", function()
        exit(execute("cmd.exe", {"/d", "/c", "exit", "7"}))
        print("continued after exit")
      end)
    "#,
    ),
    (
      "js",
      r#"
      if (execute("cmd.exe", ["/d", "/c", "exit", "0"]) !== 0) throw Error("unexpected status");
      let failed = false;
      try { execute("msi-monitor-test-missing-program.exe"); } catch { failed = true; }
      if (!failed) throw Error("expected launch failure");
      register_interval(60000, 60000, () => {});
      register_hotkey("ctrl+alt+shift+F12", () => {
        exit(execute("cmd.exe", ["/d", "/c", "exit", "7"]));
        print("continued after exit");
      });
    "#,
    ),
  ];
  for (extension, source) in programs {
    let path = std::env::temp_dir().join(format!(
      "msi-script-exit-{}.{}",
      std::process::id(),
      extension
    ));
    std::fs::write(&path, source).unwrap();
    runtime.load_script(Some(path.clone()));
    wait_for(&|| runtime.snapshot().hotkeys == [HOTKEY]);
    assert_eq!(runtime.snapshot().interval_count, 1);
    runtime
      .tx
      .send(WorkerMsg::Hotkey(GlobalHotKeyEvent {
        id: HOTKEY.parse::<HotKey>().unwrap().id(),
        state: HotKeyState::Released,
      }))
      .unwrap();
    wait_for(&|| runtime.snapshot().status == ScriptStatus::Exited(7));
    assert!(runtime.snapshot().hotkeys.is_empty());
    assert_eq!(runtime.snapshot().interval_count, 0);
    assert!(
      !crate::logging::entries()
        .iter()
        .any(|entry| entry.message == "continued after exit")
    );
    std::fs::remove_file(&path).unwrap();
  }
}
