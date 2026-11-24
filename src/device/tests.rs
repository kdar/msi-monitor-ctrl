use super::Endpoint;

#[test]
fn endpoints_share_setup_only_with_the_same_configuration_interface_and_setting() {
  let output = Endpoint {
    config: 1,
    iface: 2,
    setting: 0,
    address: 0x01,
  };
  for (config, iface, setting, expected) in [
    (1, 2, 0, true),
    (2, 2, 0, false),
    (1, 3, 0, false),
    (1, 2, 1, false),
  ] {
    let input = Endpoint {
      config,
      iface,
      setting,
      address: 0x81,
    };
    assert_eq!(
      input.shares_interface_setting(&output),
      expected,
      "{input:?}"
    );
  }
}
