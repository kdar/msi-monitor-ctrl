use serde::Deserialize;
use serde::Serialize;

/// Known USB (vendor_id, product_id) pairs used by MSI Gaming Intelligence monitors
/// (all speaking the Nuvoton HID/UART protocol).
pub const KNOWN_MSI_USB_IDS: &[(u16, u16)] = &[
  (0x1462, 0x3fa4),
  (0x1462, 0x3fa3),
  (0x0416, 0x5020),
  (0x1038, 0x1126),
];

pub fn is_known_msi_usb_id(vendor_id: u16, product_id: u16) -> bool {
  KNOWN_MSI_USB_IDS
    .iter()
    .any(|&(vid, pid)| vid == vendor_id && pid == product_id)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedValue {
  pub value: u8,
  pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCapabilities {
  pub model_id: u32,
  pub name: String,
  pub known_model: bool,
  pub supports_kvm: bool,
  pub inputs: Vec<NamedValue>,
  pub kvm_modes: Vec<NamedValue>,
}

pub fn default_inputs() -> Vec<NamedValue> {
  vec![
    NamedValue {
      value: 0,
      label: "HDMI 1".into(),
    },
    NamedValue {
      value: 1,
      label: "HDMI 2".into(),
    },
    NamedValue {
      value: 2,
      label: "DisplayPort".into(),
    },
    NamedValue {
      value: 3,
      label: "Type-C".into(),
    },
  ]
}

pub fn default_kvm_modes() -> Vec<NamedValue> {
  vec![
    NamedValue {
      value: 0,
      label: "Auto".into(),
    },
    NamedValue {
      value: 1,
      label: "Upstream".into(),
    },
    NamedValue {
      value: 2,
      label: "Type-C".into(),
    },
  ]
}

fn multi_upstream_kvm_modes() -> Vec<NamedValue> {
  vec![
    NamedValue {
      value: 0,
      label: "Auto".into(),
    },
    NamedValue {
      value: 1,
      label: "Upstream 1".into(),
    },
    NamedValue {
      value: 2,
      label: "Upstream 2".into(),
    },
    NamedValue {
      value: 3,
      label: "Upstream 3".into(),
    },
    NamedValue {
      value: 4,
      label: "Type-C".into(),
    },
  ]
}

/// Look up MSI monitor model name from `MonitorFactory.ModelType`.
pub fn model_name(model_id: u32) -> Option<&'static str> {
  Some(match model_id {
    0 => "MPG27C",
    1 => "MPG27CQ",
    2 => "MAG241C",
    3 => "MAG271C",
    4 => "MAG241CR",
    5 => "MAG271CR",
    6 => "MAG271CQR",
    9 => "MPG27CQ2",
    10 => "MAG321CQR",
    11 => "MAG321CURV",
    12 => "MAG271R",
    13 => "MAG322CQRV",
    14 => "MPG341CQR",
    16 => "MAG271V",
    17 => "MPG341CQRV",
    18 => "MAG251RX",
    19 => "MAG271QR",
    20 => "MAG272CRX",
    21 => "MAG272CQR",
    22 => "MAG272R",
    23 => "MAG272QR",
    24 => "MAG322CQR",
    26 => "MAG322CR",
    27 => "MAG272C",
    28 => "MAG272",
    29 => "MAG270CR",
    30 => "MAG271CQP",
    31 => "MAG272QP",
    32 => "MAG272CR",
    33 => "MAG322C",
    34 => "MAG301CR",
    36 => "MAG273",
    37 => "MAG273R",
    38 => "MAG240CR",
    41 => "MAG274",
    42 => "MAG274R",
    43 => "MPG273CQR",
    44 => "MPG273CQRX QD",
    45 => "MPG323CQR",
    48 => "MAG271VCR",
    49 => "MAG273CQR",
    50 => "MPG343CQR",
    52 => "MAG274QRF",
    53 => "MAG274QRF-QD",
    54 => "AG321CR",
    55 => "AG321CQR",
    56 => "MAG324CP",
    58 => "PAG304CR2",
    60 => "MAG272CQP",
    61 => "MAG322CQP",
    62 => "MAG301RF",
    63 => "MAG245R",
    64 => "MAG275R",
    65 => "MPG341QR",
    66 => "MAG273R2",
    67 => "MAG301CR3",
    68 => "MAG274R2",
    69 => "MAG2742",
    70 => "MPG321QRF-QD",
    71 => "MPG321UR-QD",
    72 => "MAG2732",
    75 => "MAG321QR",
    76 => "MAG274QRX",
    77 => "MAG245R2",
    78 => "MAG275R2",
    79 => "MAG274CP",
    80 => "MAG281URF",
    81 => "MAG281URV",
    82 => "MPG273CQR-QD",
    83 => "MPG321UR-QD Xbox Edition",
    91 => "MAG401QR",
    94 => "MAG321QR-QD",
    95 => "MAG275CQRXF",
    96 => "MEG 342C QD-OLED",
    97 => "MAG325CQRXF",
    98 => "MAG325CQRF-QD",
    99 => "MAG275CQRF-QD",
    100 => "MAG323UPF",
    101 => "MAG274UPF",
    104 => "MAG322UPF",
    105 => "MAG 341CQP QD-OLED",
    106 => "MAG 274QRF QD E2",
    107 => "MPG 491CQP QD-OLED",
    109 => "MPG 274URF QD",
    110 => "MPG 271QRX QD-OLED",
    111 => "MPG 321URX QD-OLED",
    114 => "MPG 275CQRXF",
    115 => "MPG 325CQRXF",
    117 => "MPG 341CQPX QD-OLED",
    118 => "MAG 274QRF QD E2 MH",
    119 => "MAG 275CQRF QD E2",
    120 => "MPG 345CQR QD",
    123 => "MAG 325CQRF QD E2",
    124 => "MPG 491CQPX QD-OLED",
    125 => "MPG 321CURX QD-OLED",
    126 => "MPG 322URX QD-OLED",
    127 => "MPG 272URX QD-OLED",
    128 => "MPG 321URXW QD-OLED",
    129 => "MAG 322URDFE16",
    130 => "MAG 272URDFE16",
    131 => "MPG 346CQRFX24",
    132 => "MPG 274URDFWE16M",
    134 => "MPG 242RX60N",
    135 => "MPG 271QR QD-OLED X50",
    137 => "MPG 341CQR QD-OLED X36",
    142 => "MPG 322UR QD-OLED X24",
    144 => "MAG 271KPD7",
    145 => "MEG X",
    147 => "MAG 322URD16",
    149 => "MPG OLED 322URDY24",
    153 => "MAG 401QR20",
    _ => return None,
  })
}

/// Models known to support KVM switching (from `GIModelFactory.cs`).
/// Unknown newer models (id >= 90) default to `true` so probing stays enabled.
pub fn model_supports_kvm(model_id: u32) -> bool {
  matches!(
    model_id,
    43..=45
      | 50
      | 56
      | 65
      | 70
      | 71
      | 75
      | 76
      | 79..=83
      | 91
      | 94..=101
      | 104..=107
      | 109..=111
      | 114
      | 115
      | 117..=120
      | 123..=132
      | 134
      | 135
      | 137
      | 142
      | 144
      | 145
      | 147
      | 149
      | 153
  ) || (model_name(model_id).is_none() && model_id >= 90)
}

pub fn capabilities_for_model(model_id: u32) -> ModelCapabilities {
  let known = model_name(model_id);
  let kvm_modes = match model_id {
    71 | 83 => multi_upstream_kvm_modes(),
    _ => default_kvm_modes(),
  };

  ModelCapabilities {
    model_id,
    name: known
      .map(str::to_string)
      .unwrap_or_else(|| format!("Unknown MSI Model #{model_id}")),
    known_model: known.is_some(),
    supports_kvm: model_supports_kvm(model_id),
    inputs: default_inputs(),
    kvm_modes,
  }
}

pub fn input_label(caps: Option<&ModelCapabilities>, value: u32) -> String {
  if let Some(caps) = caps
    && let Some(item) = caps.inputs.iter().find(|i| u32::from(i.value) == value)
  {
    return item.label.clone();
  }
  default_inputs()
    .into_iter()
    .find(|i| u32::from(i.value) == value)
    .map(|i| i.label)
    .unwrap_or_else(|| format!("Input {value}"))
}

pub fn kvm_label(caps: Option<&ModelCapabilities>, value: u32) -> String {
  if let Some(caps) = caps
    && let Some(item) = caps.kvm_modes.iter().find(|i| u32::from(i.value) == value)
  {
    return item.label.clone();
  }
  default_kvm_modes()
    .into_iter()
    .find(|i| u32::from(i.value) == value)
    .map(|i| i.label)
    .unwrap_or_else(|| format!("KVM {value}"))
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
