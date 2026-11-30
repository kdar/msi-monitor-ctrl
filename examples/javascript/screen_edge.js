import ctrl from "ctrl:v2";

let edgeId;

// Fires when the pointer enters an edge or corner ("n", "s", "w", "e", "ne", "nw", "se", "sw").
export default {
  init() {
    edgeId = ctrl.events.screenEdge();
  },

  onScreenEdge(ev) {
    if (ev.id === edgeId && ev.edge === "e" && ctrl.monitor.isConnected()) {
      ctrl.monitor.open().setKvm(2);
    }
  },
};
