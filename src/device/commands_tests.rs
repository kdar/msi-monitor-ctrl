use super::*;

#[test]
fn finds_commands_by_canonical_name_and_aliases() {
  assert!(COMMANDS.len() > 100);
  assert_eq!(find_command("brightness").unwrap().name, "brightness");
  assert_eq!(find_command("input").unwrap().name, "input_source");
  assert_eq!(find_command("volume").unwrap().name, "audio_volume");
  assert_eq!(find_command("Display-HDR").unwrap().name, "display_hdr");
  assert_eq!(find_command("pip_pbp").unwrap().name, "pippbp_off");
  assert!(find_command("not_a_real_command").is_none());
}

#[test]
fn builds_decimal3_and_single_byte_set_packets() {
  let brightness = find_command("brightness").unwrap();
  let pkt = build_set_packet(brightness, 75).unwrap();
  assert_eq!(pkt[0], 0x01);
  assert_eq!(&pkt[1..=11], b"5b00400075\r");

  let pkt100 = build_set_packet(brightness, 100).unwrap();
  assert_eq!(&pkt100[1..=11], b"5b00400100\r");

  let input = find_command("input_source").unwrap();
  let inp_pkt = build_set_packet(input, 3).unwrap();
  assert_eq!(&inp_pkt[1..=11], b"5b00500003\r");

  let kvm = find_command("kvm").unwrap();
  let kvm_pkt = build_set_packet(kvm, 2).unwrap();
  assert_eq!(&kvm_pkt[1..=11], b"5b008>0002\r");
}

#[test]
fn rejects_out_of_range_and_readonly_writes() {
  let brightness = find_command("brightness").unwrap();
  assert!(build_set_packet(brightness, 1000).is_err());

  let fw = find_command("get_fw_version").unwrap();
  assert!(build_set_packet(fw, 1).is_err());

  let write_only = COMMANDS.iter().find(|c| !c.is_readable()).unwrap();
  assert!(build_get_packet(write_only).is_err());
}

#[test]
fn parses_decimal_and_string_responses() {
  let brightness = find_command("brightness").unwrap();
  let mut buf = [0u8; 64];
  buf[8..=10].copy_from_slice(b"085");
  assert_eq!(
    parse_get_response(brightness, &buf).unwrap(),
    CommandValue::Int(85)
  );

  let edid = find_command("factory_sn").unwrap();
  let mut sn_buf = [0u8; 64];
  sn_buf[8..21].copy_from_slice(b"MSI1234567890");
  assert_eq!(
    parse_get_response(edid, &sn_buf).unwrap(),
    CommandValue::Text("MSI1234567890".into())
  );

  let color = find_command("color").unwrap();
  let mut color_buf = [0u8; 64];
  color_buf[8] = 0x30 + 100;
  color_buf[9] = 0x30 + 95;
  color_buf[10] = 0x30 + 90;
  assert_eq!(
    parse_get_response(color, &color_buf).unwrap(),
    CommandValue::Text("100,95,90".into())
  );

  let empty_buf = [0u8; 64];
  assert!(
    parse_get_response(brightness, &empty_buf)
      .unwrap_err()
      .contains("not supported")
  );
}
