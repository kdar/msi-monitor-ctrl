use super::*;

#[test]
fn callback_keeps_state_and_reports_errors_until_unload() {
  let vm = Vm::new().unwrap();
  let callback = vm.context.with(|ctx| {
    let function = ctx
      .eval::<Function, _>(
        r#"
        (() => {
          let count = 0;
          return async (name) => {
            await Promise.resolve();
            if (++count === 2) throw new Error(`second event: ${name}`);
          };
        })()
      "#,
      )
      .unwrap();
    vm.callback(&ctx, function, |name: String| (name,))
  });

  callback("first".into()).unwrap();
  assert!(
    callback("second".into())
      .unwrap_err()
      .contains("second event: second")
  );
  let unused = vm.context.with(|ctx| {
    let function = ctx.eval::<Function, _>("() => {}").unwrap();
    vm.callback(&ctx, function, |()| ())
  });
  drop(unused);
  assert_eq!(vm.callbacks.borrow().len(), 1);
  drop(vm);
  assert!(
    callback("third".into())
      .unwrap_err()
      .contains("no longer active")
  );
}

#[test]
fn v2_api_exposes_camelcase_namespaces() {
  let state = AppState {
    hotkeys: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
    mouse_hotkeys: Default::default(),
    hk_manager: Arc::new(std::sync::Mutex::new(crate::state::WrappedHotKeyManager(
      global_hotkey::GlobalHotKeyManager::new().unwrap(),
    ))),
    hotplug: Arc::new(std::sync::Mutex::new(None)),
    screen_edge: Arc::new(std::sync::Mutex::new(None)),
    event_subscriptions: Default::default(),
    event_queue: Default::default(),
    intervals: Default::default(),
    devices: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
    enigo: Arc::new(std::sync::Mutex::new(crate::state::WrappedEnigo(
      enigo::Enigo::new(&enigo::Settings::default()).unwrap(),
    ))),
  };
  let mouse_sink: MouseSink = Arc::new(|_| {});

  let source = br#"
    import ctrl, { monitor, events, timers, process, host } from "ctrl:v2";
    if (ctrl !== api.v2) throw new Error("ctrl:v2 default export must match api.v2");
    if (
      monitor !== ctrl.monitor ||
      events !== ctrl.events ||
      timers !== ctrl.timers ||
      process !== ctrl.process ||
      host !== ctrl.host ||
      typeof process.exec !== "function"
    ) {
      throw new Error("ctrl:v2 named exports mismatch");
    }
    if (!ctrl || typeof ctrl.host.os !== "string") throw new Error("missing host.os");
    if (ctrl.monitor.commands().length <= 100) throw new Error("missing commands");
    if (typeof ctrl.monitor.isConnected() !== "boolean") throw new Error("bad isConnected");

    let hpId;

    export default {
      init() {
        hpId = ctrl.events.hotplug();
        if (typeof hpId !== "number" || hpId < 1) throw new Error("bad hotplug id");
        const edgeId = ctrl.events.screenEdge();
        if (typeof edgeId !== "number" || edgeId === hpId) throw new Error("bad edge id");
        ctrl.events.cancel(edgeId);
        ctrl.events.cancel(edgeId); // idempotent no-op
        const timerId = ctrl.timers.every(5000);
        ctrl.timers.cancel(timerId);
        globalThis.__initCalled = true;
      },
      onHotplug(ev) {
        if (ev.id !== hpId || ev.status !== "connected" || ev.vendorId !== 0x1462 || ev.productId !== 0x3fa4) {
          throw new Error("bad hotplug payload");
        }
        globalThis.__gotHotplug = true;
        ctrl.events.cancel(hpId);
      },
      onShutdown() {
        globalThis.__shutdownCalled = true;
      },
    };
  "#;

  let script = Script::load_source(
    "test.js".into(),
    source.to_vec(),
    false,
    &state,
    &mouse_sink,
    None,
  )
  .map_err(|e| e.message)
  .unwrap();

  assert!(script.run_loop_requested());
  let init_called: bool = script
    .vm
    .context
    .with(|ctx| ctx.eval("globalThis.__initCalled === true"))
    .unwrap();
  assert!(init_called);
  assert!(state.screen_edge.lock().unwrap().is_none());

  let hp = state.hotplug.lock().unwrap().clone().unwrap();
  hp(("connected", 0x1462, 0x3fa4)).unwrap();
  for event in state.drain_events() {
    script.dispatch_event(&event).unwrap();
  }
  let got_hp: bool = script
    .vm
    .context
    .with(|ctx| ctx.eval("globalThis.__gotHotplug === true"))
    .unwrap();
  assert!(got_hp);
  assert!(state.hotplug.lock().unwrap().is_none());

  script.shutdown().unwrap();
  let shutdown_called: bool = script
    .vm
    .context
    .with(|ctx| ctx.eval("globalThis.__shutdownCalled === true"))
    .unwrap();
  assert!(shutdown_called);
}
