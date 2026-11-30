import ctrl from "ctrl:v2";

function switchMonitor() {
  const monitor = ctrl.monitor.open();
  monitor.setInput(3);
  monitor.setKvm(2);
}

let hotkeyId;
// let mouseId;

export default {
  init() {
    hotkeyId = ctrl.events.hotkey("shift+control+alt+ArrowRight");
    // To also switch from a mouse side button, uncomment this line:
    // mouseId = ctrl.events.mouseHotkey("ctrl+shift+MouseBack");
  },

  onHotkey(ev) {
    if (ev.id === hotkeyId) {
      switchMonitor();
      // Unregister later if needed:
      // ctrl.events.cancel(hotkeyId);
    }
  },

  // onMouseHotkey(ev) {
  //   if (ev.id === mouseId) switchMonitor();
  // },
};
