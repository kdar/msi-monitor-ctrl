use super::*;

#[test]
fn known_usb_ids_match_msi_monitors() {
  assert!(is_known_msi_usb_id(0x1462, 0x3fa4));
  assert!(is_known_msi_usb_id(0x1462, 0x3fa3));
  assert!(is_known_msi_usb_id(0x0416, 0x5020));
  assert!(is_known_msi_usb_id(0x1038, 0x1126));
  assert!(!is_known_msi_usb_id(0x1462, 0x9999));
}

#[test]
fn mpg271qrx_capabilities_and_labels() {
  let caps = capabilities_for_model(110);
  assert!(caps.known_model);
  assert_eq!(caps.name, "MPG 271QRX QD-OLED");
  assert!(caps.supports_kvm);
  assert_eq!(input_label(Some(&caps), 2), "DisplayPort");
  assert_eq!(input_label(Some(&caps), 3), "Type-C");
  assert_eq!(kvm_label(Some(&caps), 1), "Upstream");
  assert_eq!(kvm_label(Some(&caps), 2), "Type-C");
}

#[test]
fn mpg321ur_qd_uses_five_kvm_modes() {
  let caps = capabilities_for_model(71);
  assert_eq!(caps.kvm_modes.len(), 5);
  assert_eq!(kvm_label(Some(&caps), 3), "Upstream 3");
  assert_eq!(kvm_label(Some(&caps), 4), "Type-C");
}

#[test]
fn unknown_model_falls_back_gracefully() {
  let caps = capabilities_for_model(999);
  assert!(!caps.known_model);
  assert_eq!(caps.name, "Unknown MSI Model #999");
  assert!(caps.supports_kvm);
  assert_eq!(input_label(Some(&caps), 7), "Input 7");
}
