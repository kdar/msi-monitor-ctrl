import ctrl from "ctrl:v2";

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

let hotkeyId;
let hotplugId = null;

export default {
  init() {
    const modifiers = ctrl.host.os === "macos" ? "shift+super+alt" : "shift+control+alt";
    hotkeyId = ctrl.events.hotkey(`${modifiers}+ArrowRight`);
    if (ctrl.host.os === "macos") {
      hotplugId = ctrl.events.hotplug();
    }
    ctrl.app.autorun();
  },

  onHotkey(ev) {
    if (ev.id !== hotkeyId) return;

    const monitor = ctrl.monitor.open(vendorId, productId);
    // Windows uses USB-C. The other computer uses DisplayPort and the upstream USB connection.
    monitor.setInput(ctrl.host.os === "windows" ? 3 : 2);
    monitor.setKvm(ctrl.host.os === "windows" ? 2 : 1);
  },

  onHotplug(ev) {
    if (ev.id !== hotplugId || ev.vendorId !== vendorId || ev.productId !== productId) {
      return;
    }

    const connected = ev.status === "connected";
    console.log(connected ? "Monitor connected" : "Monitor disconnected");
    ctrl.process.exec("displayplacer", connected ? extended : mirrored);
  },
};
