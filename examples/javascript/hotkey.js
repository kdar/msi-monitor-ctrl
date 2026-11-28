function switchMonitor() {
  const monitor = device_open(0x1462, 0x3fa4);
  monitor.set_input(3);
  monitor.set_kvm(2);
}

try {
  register_hotkey("shift+control+alt+ArrowRight", switchMonitor);
  // To also switch from a mouse side button, uncomment this line.
  // register_mouse_hotkey("ctrl+shift+MouseBack", switchMonitor);
} catch (error) {
  console.error(error);
  msgbox("Error", String(error), "error", { Ok: [] });
  exit(1);
}

main_loop();
