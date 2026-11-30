import ctrl from "ctrl:v2";

// Omit arguments to open the first detected monitor, or pass (vendorId, productId).
const monitor = ctrl.monitor.open();
const info = monitor.info();
console.log(`Switching ${info.modelName ?? "monitor"} (FW ${info.fwVersion ?? "?"})`);

// Set the input first. Switching KVM can disconnect the monitor's USB control.
monitor.setInput(3);
monitor.setKvm(2);
