import ctrl from "ctrl:v2";

const monitor = ctrl.monitor.open();

monitor.setInput(monitor.getInput() === 2 ? 3 : 2);
// ctrl.timers.sleep(500);
monitor.setKvm(monitor.getKvm() === 1 ? 2 : 1);
