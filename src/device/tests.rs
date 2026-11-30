use super::*;

#[test]
fn parses_single_byte_and_ascii_model_ids() {
  // Single-byte offset from 0x30 (e.g., MPG271QRX_QD_OLED = 110 -> 0x30 + 110 = 158)
  let mut buf = [0u8; 64];
  buf[8] = b'0';
  buf[9] = b'0';
  buf[10] = 0x30 + 110;
  assert_eq!(parse_model_id_response(&buf).unwrap(), 110);

  // 3-digit ASCII decimal
  let mut buf2 = [0u8; 64];
  buf2[8..=10].copy_from_slice(b"053");
  assert_eq!(parse_model_id_response(&buf2).unwrap(), 53);
}

#[test]
fn parses_uart_version_fw_version_and_panel_name() {
  let mut uart_buf = [0u8; 64];
  uart_buf[8..=10].copy_from_slice(b"V54");
  assert_eq!(parse_uart_version_response(&uart_buf).unwrap(), 54);

  let mut fw_buf = [0u8; 64];
  fw_buf[8..=10].copy_from_slice(b"012");
  assert_eq!(parse_fw_version_response(&fw_buf).unwrap(), "012");

  let mut panel_buf = [0u8; 64];
  let name = b"MSI-OLED";
  panel_buf[8] = name.len() as u8;
  panel_buf[9..9 + name.len()].copy_from_slice(name);
  assert_eq!(parse_panel_name_response(&panel_buf).unwrap(), "MSI-OLED");
}
