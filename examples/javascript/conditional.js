const monitor = device_open(0x1462, 0x3fa4);

monitor.set_input(monitor.get_input() === 2 ? 3 : 2);
// sleep_ms(500);
monitor.set_kvm(monitor.get_kvm() === 1 ? 2 : 1);
