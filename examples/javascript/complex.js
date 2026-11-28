const vendorId = 0x1462;
const productId = 0x3fa4;

// Replace these displayplacer IDs and modes with those from your Mac.
const extended = [
  "id:3FDCE03B-E3E4-24D1-82FE-C00ABF19A2B0 res:2560x1440 hz:59 color_depth:8 enabled:true scaling:off origin:(0,0) degree:0",
  "id:3145D954-9166-4630-537F-6A7A36E2B478 res:1792x1120 hz:59 color_depth:4 enabled:true scaling:on origin:(2560,0) degree:0",
];
const mirrored = [
  "id:3145D954-9166-4630-537F-6A7A36E2B478+3FDCE03B-E3E4-24D1-82FE-C00ABF19A2B0 res:1792x1120 hz:59 color_depth:8 enabled:true scaling:on origin:(0,0) degree:0",
];

function reportError(error) {
  console.error(error);
  msgbox("Error", String(error), "error", { Ok: [] });
  exit(1);
}

function switchMonitor() {
  let monitor;
  try {
    monitor = device_open(vendorId, productId);
  } catch (error) {
    reportError(error);
    return;
  }

  // Windows uses USB-C. The other computer uses DisplayPort and the upstream USB connection.
  monitor.set_input(host_os === "windows" ? 3 : 2);
  monitor.set_kvm(host_os === "windows" ? 2 : 1);
}

function updateDisplays(status, vendor, product) {
  if (vendor !== vendorId || product !== productId) {
    return;
  }

  const connected = status === "connected";
  console.log(connected ? "Monitor connected" : "Monitor disconnected");
  execute("displayplacer", connected ? extended : mirrored);
}

try {
  const modifiers = host_os === "macos" ? "shift+super+alt" : "shift+control+alt";
  register_hotkey(`${modifiers}+ArrowRight`, switchMonitor);
  if (host_os === "macos") {
    register_hotplug(updateDisplays);
  }
  autorun();
} catch (error) {
  reportError(error);
}

main_loop();
