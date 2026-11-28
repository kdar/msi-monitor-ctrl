const monitor = device_open(0x1462, 0x3fa4);

// Set the input first. Switching KVM can disconnect the monitor's USB control.
monitor.set_input(3);
monitor.set_kvm(2);
