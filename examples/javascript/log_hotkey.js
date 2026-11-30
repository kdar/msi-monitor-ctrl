import ctrl from "ctrl:v2";

let hotkeyId;

export default {
  init() {
    hotkeyId = ctrl.events.hotkey("ctrl+alt+shift+F11");
  },

  onHotkey(ev) {
    if (ev.id === hotkeyId) {
      console.log("JavaScript hotkey received", ev.binding);
      // Call ctrl.events.cancel(hotkeyId) to stop listening after the first press.
    }
  },
};
