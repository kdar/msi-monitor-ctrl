// The callback fires when the pointer enters an edge or corner.
const vendorId = 0x1462;
const productId = 0x3fa4;

try {
  register_screen_edge((edge) => {
    if (edge === "e" && device_is_connected(vendorId, productId)) {
      device_open(vendorId, productId).set_kvm(2);
    }
  });
} catch (error) {
  console.error(error);
  msgbox("Error", String(error), "error", { Ok: [] });
  exit(1);
}

main_loop();
