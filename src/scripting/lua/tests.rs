use super::*;

#[test]
fn host_callbacks_forward_lua_arguments_and_errors() {
  let lua = Lua::new();
  let function: Function = lua
    .load(
      r#"
      return function(status, vendor, product)
        assert(status == "connected" and vendor == 0x1462 and product == 0x3fa4, "unexpected event")
      end
    "#,
    )
    .eval()
    .unwrap();
  let hotplug = callback(function, &ExitRequest::default());
  hotplug(("connected", 0x1462u16, 0x3fa4u16)).unwrap();
  assert!(
    hotplug(("disconnected", 0x1462, 0x3fa4))
      .unwrap_err()
      .contains("unexpected event")
  );
}

#[test]
fn desktop_exit_is_reported_without_terminating_the_host() {
  let lua = Lua::new();
  let messages = Arc::new(Mutex::new(Vec::new()));
  let output = {
    let messages = Arc::clone(&messages);
    Arc::new(move |message, is_error| messages.lock().unwrap().push((message, is_error)))
  };
  let exited = intercept_exit(&lua, output);

  lua.load("os.exit(7)").exec().unwrap();

  assert!(exited.load(Ordering::Relaxed));
  assert_eq!(
    *messages.lock().unwrap(),
    [(
      "Script called os.exit(7) (intercepted in GUI mode)".to_string(),
      true
    )],
  );
}

#[test]
fn v2_api_registers_via_require_and_api_global() {
  let state = AppState {
    hotkeys: Arc::new(Mutex::new(std::collections::HashMap::new())),
    mouse_hotkeys: Default::default(),
    hk_manager: Arc::new(Mutex::new(crate::state::WrappedHotKeyManager(
      global_hotkey::GlobalHotKeyManager::new().unwrap(),
    ))),
    hotplug: Arc::new(Mutex::new(None)),
    screen_edge: Arc::new(Mutex::new(None)),
    event_subscriptions: Default::default(),
    event_queue: Default::default(),
    intervals: Default::default(),
    devices: Arc::new(Mutex::new(std::collections::HashMap::new())),
    enigo: Arc::new(Mutex::new(crate::state::WrappedEnigo(
      enigo::Enigo::new(&enigo::Settings::default()).unwrap(),
    ))),
  };
  let mouse_sink: MouseSink = Arc::new(|_| {});

  let script = Script::load_cli(
    r#"
      local ctrl = require("ctrl:v2")
      assert(ctrl == api.v2, "require('ctrl:v2') must match api.v2")
      assert(type(ctrl.host.os) == "string" and #ctrl.host.os > 0)
      assert(type(ctrl.process.exec) == "function")
      assert(#ctrl.monitor.commands() > 100, "expected full command table")
      assert(type(ctrl.monitor.is_connected()) == "boolean")

      local M = {}

      function M.init()
        M.hp_id = ctrl.events.hotplug()
        assert(type(M.hp_id) == "number" and M.hp_id >= 1)
        local edge_id = ctrl.events.screen_edge()
        assert(type(edge_id) == "number" and edge_id ~= M.hp_id)
        ctrl.events.cancel(edge_id)
        ctrl.events.cancel(edge_id) -- idempotent no-op

        local timer_id = ctrl.timers.every(5000)
        ctrl.timers.cancel(timer_id)
        _G._init_called = true
      end

      function M.on_hotplug(ev)
        assert(ev.id == M.hp_id)
        assert(ev.status == "connected" and ev.vendor_id == 0x1462 and ev.product_id == 0x3fa4)
        _G._got_hotplug = true
        ctrl.events.cancel(M.hp_id)
      end

      function M.on_shutdown()
        _G._shutdown_called = true
      end

      return M
    "#,
    &state,
    &mouse_sink,
  )
  .unwrap();

  assert!(script.run_loop_requested());
  assert!(script.lua.globals().get::<bool>("_init_called").unwrap());
  assert!(state.screen_edge.lock().unwrap().is_none());

  let hp = state.hotplug.lock().unwrap().clone().unwrap();
  hp(("connected", 0x1462, 0x3fa4)).unwrap();
  for event in state.drain_events() {
    script.dispatch_event(&event).unwrap();
  }
  assert!(script.lua.globals().get::<bool>("_got_hotplug").unwrap());
  assert!(state.hotplug.lock().unwrap().is_none());

  script.shutdown().unwrap();
  assert!(script.lua.globals().get::<bool>("_shutdown_called").unwrap());
}
