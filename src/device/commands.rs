// Extracted from MSI Gaming Intelligence Nuvoton.cs UART command tables.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum CommandCategory {
  Display,
  KvmAndPip,
  OledCare,
  PowerAndPorts,
  Audio,
  Gaming,
  OsdAndRgb,
  DeviceInfo,
}

impl CommandCategory {
  pub const ALL: &[Self] = &[
    Self::Display,
    Self::KvmAndPip,
    Self::OledCare,
    Self::PowerAndPorts,
    Self::Audio,
    Self::Gaming,
    Self::OsdAndRgb,
    Self::DeviceInfo,
  ];

  pub fn label(self) -> &'static str {
    match self {
      Self::Display => "Display",
      Self::KvmAndPip => "KVM & PIP/PBP",
      Self::OledCare => "OLED Care",
      Self::PowerAndPorts => "Power & Ports",
      Self::Audio => "Audio",
      Self::Gaming => "Gaming",
      Self::OsdAndRgb => "OSD & RGB",
      Self::DeviceInfo => "Device Info",
    }
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetEncoding {
  SingleByte,
  Decimal3,
  PackedTriple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetEncoding {
  Decimal3,
  SingleByte,
  PackedTriple,
  ModelId,
  UartVersion,
  Ascii3,
  LengthPrefixedString,
  EdidString,
}

#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
  pub name: &'static str,
  pub label: &'static str,
  pub category: CommandCategory,
  pub get_cmd: Option<[u8; 8]>,
  pub set_cmd: Option<[u8; 11]>,
  pub get_encoding: GetEncoding,
  pub set_encoding: SetEncoding,
}

impl CommandSpec {
  pub fn is_readable(&self) -> bool {
    self.get_cmd.is_some()
  }

  pub fn is_writable(&self) -> bool {
    self.set_cmd.is_some()
  }
}

pub const COMMANDS: &[CommandSpec] = &[
  CommandSpec {
    name: "ai_dual_mode",
    label: "AI Dual Mode",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 69, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 69, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "ai_vision",
    label: "AI Vision",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 66, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 66, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "adaptive_sync",
    label: "Adaptive Sync",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 56, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 56, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "ambient_rgb_light",
    label: "Ambient RGB Light",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 56, 60, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 60, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "aspect_ratio",
    label: "Aspect Ratio",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 51, 53, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 52, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "audio_select",
    label: "Audio Select",
    category: CommandCategory::Audio,
    get_cmd: Some([53, 56, 48, 48, 56, 53, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 53, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "audio_volume",
    label: "Audio Volume",
    category: CommandCategory::Audio,
    get_cmd: Some([53, 56, 48, 48, 56, 55, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 55, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "auto_brightness_control",
    label: "Auto Brightness Control",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 56, 60, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 60, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "auto_brightness_custom",
    label: "Auto Brightness Custom",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 56, 60, 51, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 60, 51, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "auto_scan",
    label: "Auto Scan",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 53, 49, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 53, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "black_equalizer",
    label: "Black Equalizer",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 49, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "boundary_detection",
    label: "Boundary Detection",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 55, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 55, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "boundary_detection_reducing_level",
    label: "Boundary Detection Reducing Level",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 55, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 55, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "brightness",
    label: "Brightness",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "brightness_uniformity",
    label: "Brightness Uniformity",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 63, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 63, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "color",
    label: "Color",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 51, 52, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 51, 52, 48, 48, 48, 13]),
    get_encoding: GetEncoding::PackedTriple,
    set_encoding: SetEncoding::PackedTriple,
  },
  CommandSpec {
    name: "color_b",
    label: "Color B",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 51, 51, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 51, 51, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "color_g",
    label: "Color G",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 51, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 51, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "color_r",
    label: "Color R",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 51, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 51, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "color_temperature",
    label: "Color Temperature",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 51, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 51, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "contrast",
    label: "Contrast",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 49, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "contrast_enhance",
    label: "Contrast Enhance",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 51, 52, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 51, 52, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "crosshair",
    label: "Crosshair",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 55, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 55, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::SingleByte,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "crosshair_enable",
    label: "Crosshair Enable",
    category: CommandCategory::Gaming,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 50, 55, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "cur_mode",
    label: "Cur Mode",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 49, 50, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "dpkvm_setting",
    label: "DPKVM Setting",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 56, 62, 51, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 62, 51, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "dp_over_clocking",
    label: "DP Over Clocking",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 56, 59, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 59, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "dsc",
    label: "DSC",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 68, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 68, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "deep_sleep",
    label: "Deep Sleep",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 56, 56, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 56, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "display_hdr",
    label: "Display HDR",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 58, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 58, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "eco_friendly",
    label: "ECO Friendly",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 56, 57, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 57, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "eco_mode",
    label: "ECO Mode",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 56, 63, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 63, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "edid",
    label: "EDID",
    category: CommandCategory::DeviceInfo,
    get_cmd: Some([53, 56, 48, 48, 49, 51, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::EdidString,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "eye_care",
    label: "Eye Care",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 51, 49, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 51, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "fps_counter",
    label: "FPS Counter",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 53, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 53, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "fps_counter_loc",
    label: "FPS Counter Loc",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 53, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 53, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "factory_sn",
    label: "Factory SN",
    category: CommandCategory::DeviceInfo,
    get_cmd: Some([53, 56, 48, 48, 49, 51, 49, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::EdidString,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "four_source_audio_switch",
    label: "Four Source Audio Switch",
    category: CommandCategory::KvmAndPip,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 54, 59, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "free_sync_status",
    label: "Free Sync Status",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 49, 54, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "game_latency_free",
    label: "Game Latency Free",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 57, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 57, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "game_timer",
    label: "Game Timer",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 54, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 54, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "game_timer_counter1",
    label: "Game Timer Counter1",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 54, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 54, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "game_timer_counter2",
    label: "Game Timer Counter2",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 54, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 54, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "game_timer_counter3",
    label: "Game Timer Counter3",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 54, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 54, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "game_timer_counter4",
    label: "Game Timer Counter4",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 54, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 54, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "game_timer_counter_loc",
    label: "Game Timer Counter Loc",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 54, 51, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 54, 51, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "game_timer_setting_selection",
    label: "Game Timer Setting Selection",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 54, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 54, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "gaming_mode",
    label: "Gaming Mode",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "gamma",
    label: "Gamma",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 64, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 64, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "get_fw_version",
    label: "Get FW Version",
    category: CommandCategory::DeviceInfo,
    get_cmd: Some([53, 56, 48, 48, 49, 60, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Ascii3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hdcr",
    label: "HDCR",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 52, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 52, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hdmi1_kvm_setting",
    label: "HDMI1KVM Setting",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 56, 62, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 62, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hdmi2_kvm_setting",
    label: "HDMI2KVM Setting",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 56, 62, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 62, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hdmi21",
    label: "HDMI 2.1",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 56, 64, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 64, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hdmicec",
    label: "HDMICEC",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 56, 58, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 58, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hdr",
    label: "HDR",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 49, 57, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "halo_dimming",
    label: "Halo Dimming",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 65, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 65, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "hotkey_optix_scope",
    label: "Hotkey Optix Scope",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 65, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 65, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hotkey_optix_scope_ratio",
    label: "Hotkey Optix Scope Ratio",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 65, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 65, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hotkey_optix_scope_size",
    label: "Hotkey Optix Scope Size",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 65, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 65, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "hue",
    label: "Hue",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 60, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 60, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "hue_cmy",
    label: "Hue CMY",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 60, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 60, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::PackedTriple,
    set_encoding: SetEncoding::PackedTriple,
  },
  CommandSpec {
    name: "hue_rgb",
    label: "Hue RGB",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 60, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 60, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::PackedTriple,
    set_encoding: SetEncoding::PackedTriple,
  },
  CommandSpec {
    name: "image_anti_blur",
    label: "Image Anti Blur",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 51, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 51, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "information",
    label: "Information",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 56, 51, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 51, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "input_source",
    label: "Input Source",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 53, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 53, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "kvm",
    label: "KVM",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 56, 62, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 62, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "language",
    label: "Language",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 56, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "local_dimming",
    label: "Local Dimming",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 57, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 57, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "local_dimming_custom",
    label: "Local Dimming Custom",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 57, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 57, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "model",
    label: "Model",
    category: CommandCategory::DeviceInfo,
    get_cmd: Some([53, 56, 48, 48, 49, 52, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::ModelId,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "motion_blur_free",
    label: "Motion Blur Free",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 51, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 51, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "multi_logo_detection",
    label: "Multi Logo Detection",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 53, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 53, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "multi_logo_detection_reducing_level",
    label: "Multi Logo Detection Reducing Level",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 53, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 53, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "mystic_light",
    label: "Mystic Light",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 56, 54, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 54, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "navi_key_down",
    label: "Navi Key Down",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 57, 49, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 57, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "navi_key_left",
    label: "Navi Key Left",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 57, 50, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 57, 50, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "navi_key_right",
    label: "Navi Key Right",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 57, 51, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 57, 51, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "navi_key_up",
    label: "Navi Key Up",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 57, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 57, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "nightvision",
    label: "Nightvision",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 59, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 59, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "osd_time_out",
    label: "OSD Time Out",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 56, 50, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 50, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "optix_scope",
    label: "Optix Scope",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 65, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 65, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "optix_scope_ratio",
    label: "Optix Scope Ratio",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 65, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 65, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "optix_scope_size",
    label: "Optix Scope Size",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 65, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 65, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "p1_source",
    label: "P1Source",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 53, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "p2_source",
    label: "P2Source",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 54, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "p3_source",
    label: "P3Source",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 55, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "p4_source",
    label: "P4Source",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 56, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pbp_customize_adjustment",
    label: "PBP Customize Adjustment",
    category: CommandCategory::KvmAndPip,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 54, 62, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pbp_mode",
    label: "PBP Mode",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 61, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 61, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pbp_source",
    label: "PBP Source",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 49, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pbp_source1",
    label: "PBP Source1",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 49, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 49, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pbp_source2",
    label: "PBP Source2",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 49, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 49, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pip_audio_switch",
    label: "PIP Audio Switch",
    category: CommandCategory::KvmAndPip,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 54, 54, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pip_display_switch",
    label: "PIP Display Switch",
    category: CommandCategory::KvmAndPip,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 54, 53, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pip_loc",
    label: "PIP Loc",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 52, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 52, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pippbp_off",
    label: "PIPPBP Off",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::SingleByte,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pip_size",
    label: "PIP Size",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 51, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 51, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pip_source",
    label: "PIP Source",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 54, 50, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 54, 50, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "panel_name",
    label: "Panel Name",
    category: CommandCategory::DeviceInfo,
    get_cmd: Some([53, 56, 48, 48, 49, 63, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::LengthPrefixedString,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "panel_protect",
    label: "Panel Protect",
    category: CommandCategory::OledCare,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 59, 49, 48, 48, 48, 49, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "panel_resolution_type",
    label: "Panel Resolution Type",
    category: CommandCategory::DeviceInfo,
    get_cmd: Some([53, 56, 48, 48, 49, 59, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pen_driver_switch",
    label: "Pen Driver Switch",
    category: CommandCategory::PowerAndPorts,
    get_cmd: None,
    set_cmd: Some([208, 98, 48, 48, 49, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "perfessional",
    label: "Professional",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 51, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 51, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "pixel_shift",
    label: "Pixel Shift",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 48, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "power_led",
    label: "Power LED",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 56, 66, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 66, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "power_on",
    label: "Power On",
    category: CommandCategory::PowerAndPorts,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 49, 48, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "protect_notice",
    label: "Protect Notice",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 57, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 57, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "quick_charger",
    label: "Quick Charger",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 49, 56, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 49, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "rgb_brightness",
    label: "RGB Brightness",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 55, 52, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 55, 52, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "rgbled",
    label: "RGBLED",
    category: CommandCategory::OsdAndRgb,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 56, 54, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "refresh_rate_hz",
    label: "Refresh Rate Hz",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 49, 55, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "reset",
    label: "Reset",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 56, 52, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 52, 48, 48, 48, 49, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "response_time",
    label: "Response Time",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 50, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 50, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "saturation",
    label: "Saturation",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 59, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 59, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "saturation_cmy",
    label: "Saturation CMY",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 59, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 59, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::PackedTriple,
    set_encoding: SetEncoding::PackedTriple,
  },
  CommandSpec {
    name: "saturation_rgb",
    label: "Saturation RGB",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 59, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 59, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::PackedTriple,
    set_encoding: SetEncoding::PackedTriple,
  },
  CommandSpec {
    name: "screen_assistance_position_reset",
    label: "Screen Assistance Position Reset",
    category: CommandCategory::OsdAndRgb,
    get_cmd: None,
    set_cmd: Some([53, 98, 48, 48, 50, 61, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "screen_size",
    label: "Screen Size",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 50, 58, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 58, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "sharpness",
    label: "Sharpness",
    category: CommandCategory::Display,
    get_cmd: Some([53, 56, 48, 48, 52, 50, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 52, 50, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "smart_crosshair_color",
    label: "Smart Crosshair Color",
    category: CommandCategory::Gaming,
    get_cmd: Some([53, 56, 48, 48, 50, 55, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 50, 55, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "sound_tune",
    label: "Sound Tune",
    category: CommandCategory::Audio,
    get_cmd: Some([53, 56, 48, 48, 56, 61, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 61, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "static_screen_detection",
    label: "Static Screen Detection",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 50, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 50, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "static_screen_detection_reducing_level",
    label: "Static Screen Detection Reducing Level",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 50, 51, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 50, 51, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "static_screen_detection_startin",
    label: "Static Screen Detection Startin",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 50, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 50, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "static_screen_detection_timerequired",
    label: "Static Screen Detection Timerequired",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 50, 50, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 50, 50, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "taskbar_detection",
    label: "Taskbar Detection",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 54, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 54, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "taskbar_detection_reducing_level",
    label: "Taskbar Detection Reducing Level",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 54, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 54, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "transparency",
    label: "Transparency",
    category: CommandCategory::OsdAndRgb,
    get_cmd: Some([53, 56, 48, 48, 56, 49, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 49, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::Decimal3,
  },
  CommandSpec {
    name: "type_ckvm_setting",
    label: "Type CKVM Setting",
    category: CommandCategory::KvmAndPip,
    get_cmd: Some([53, 56, 48, 48, 56, 52, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 62, 52, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "type_cpd_charge",
    label: "Type CPD Charge",
    category: CommandCategory::PowerAndPorts,
    get_cmd: Some([53, 56, 48, 48, 56, 65, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 56, 65, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "uart_version",
    label: "UART Version",
    category: CommandCategory::DeviceInfo,
    get_cmd: Some([53, 56, 48, 48, 49, 53, 48, 13]),
    set_cmd: None,
    get_encoding: GetEncoding::UartVersion,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "v_split_detection",
    label: "V Split Detection",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 56, 48, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 56, 48, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
  CommandSpec {
    name: "v_split_detection_reducing_level",
    label: "V Split Detection Reducing Level",
    category: CommandCategory::OledCare,
    get_cmd: Some([53, 56, 48, 48, 59, 56, 49, 13]),
    set_cmd: Some([53, 98, 48, 48, 59, 56, 49, 48, 48, 48, 13]),
    get_encoding: GetEncoding::Decimal3,
    set_encoding: SetEncoding::SingleByte,
  },
];

pub fn find_command(name: &str) -> Option<&'static CommandSpec> {
  let normalized = name.trim().to_ascii_lowercase().replace(['-', ' '], "_");
  let canonical = match normalized.as_str() {
    "input" => "input_source",
    "volume" => "audio_volume",
    "fw_version" | "firmware" => "get_fw_version",
    "model_id" => "model",
    "professional" => "perfessional",
    "pip_pbp" => "pippbp_off",
    _ => normalized.as_str(),
  };
  COMMANDS.iter().find(|c| c.name == canonical)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum CommandValue {
  Int(u32),
  Text(String),
}

impl std::fmt::Display for CommandValue {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Int(v) => write!(f, "{v}"),
      Self::Text(s) => write!(f, "{s}"),
    }
  }
}

const INDEX: u8 = 0x01;

pub fn build_get_packet(spec: &CommandSpec) -> Result<[u8; 64], String> {
  let Some(cmd) = spec.get_cmd else {
    return Err(format!("command '{}' is write-only", spec.name));
  };
  let mut buf = [0u8; 64];
  buf[0] = INDEX;
  buf[1..9].copy_from_slice(&cmd);
  Ok(buf)
}

pub fn build_set_packet(spec: &CommandSpec, value: u32) -> Result<[u8; 64], String> {
  let Some(mut cmd) = spec.set_cmd else {
    return Err(format!("command '{}' is read-only", spec.name));
  };
  match spec.set_encoding {
    SetEncoding::SingleByte => {
      if value > 207 {
        return Err(format!(
          "value for '{}' must be 0–207, got {value}",
          spec.name
        ));
      }
      cmd[9] = cmd[9]
        .checked_add(value as u8)
        .ok_or_else(|| format!("value {value} overflows byte for '{}'", spec.name))?;
    },
    SetEncoding::Decimal3 => {
      if value > 999 {
        return Err(format!(
          "value for '{}' must be 0–999, got {value}",
          spec.name
        ));
      }
      let digits = [
        ((value / 100) % 10) as u8,
        ((value / 10) % 10) as u8,
        (value % 10) as u8,
      ];
      cmd[7] = cmd[7].wrapping_add(digits[0]);
      cmd[8] = cmd[8].wrapping_add(digits[1]);
      cmd[9] = cmd[9].wrapping_add(digits[2]);
    },
    SetEncoding::PackedTriple => {
      let c0 = (value / 1_000_000) % 1000;
      let c1 = (value / 1_000) % 1000;
      let c2 = value % 1000;
      if c0 > 207 || c1 > 207 || c2 > 207 {
        return Err(format!(
          "packed triple components for '{}' must each be 0–207, got ({c0}, {c1}, {c2})",
          spec.name
        ));
      }
      cmd[7] = cmd[7].wrapping_add(c0 as u8);
      cmd[8] = cmd[8].wrapping_add(c1 as u8);
      cmd[9] = cmd[9].wrapping_add(c2 as u8);
    },
  }
  let mut buf = [0u8; 64];
  buf[0] = INDEX;
  buf[1..12].copy_from_slice(&cmd);
  Ok(buf)
}

pub fn parse_get_response(spec: &CommandSpec, buf: &[u8; 64]) -> Result<CommandValue, String> {
  if buf[8..=10] == [0, 0, 0] {
    return Err(format!("'{}' is not supported by this monitor", spec.name));
  }
  match spec.get_encoding {
    GetEncoding::Decimal3 => {
      let s = std::str::from_utf8(&buf[8..=10]).map_err(|e| e.to_string())?;
      let v: u32 = s
        .parse()
        .map_err(|_| format!("non-numeric response for '{}': {:x?}", spec.name, &buf[8..=10]))?;
      Ok(CommandValue::Int(v))
    },
    GetEncoding::SingleByte => {
      if buf[8..=10].iter().all(|b| b.is_ascii_digit()) {
        let s = std::str::from_utf8(&buf[8..=10]).map_err(|e| e.to_string())?;
        if let Ok(v) = s.parse::<u32>() {
          return Ok(CommandValue::Int(v));
        }
      }
      if buf[10] >= 0x30 {
        Ok(CommandValue::Int(u32::from(buf[10] - 0x30)))
      } else {
        Err(format!(
          "invalid single-byte response for '{}': {:x?}",
          spec.name,
          &buf[8..=10]
        ))
      }
    },
    GetEncoding::PackedTriple => {
      if buf[8] < 0x30 || buf[9] < 0x30 || buf[10] < 0x30 {
        return Err(format!(
          "invalid packed response for '{}': {:x?}",
          spec.name,
          &buf[8..=10]
        ));
      }
      let a = buf[8] - 0x30;
      let b = buf[9] - 0x30;
      let c = buf[10] - 0x30;
      Ok(CommandValue::Text(format!("{a},{b},{c}")))
    },
    GetEncoding::ModelId => crate::device::parse_model_id_response(buf)
      .map(CommandValue::Int)
      .map_err(|e| e.to_string()),
    GetEncoding::UartVersion => crate::device::parse_uart_version_response(buf)
      .map(CommandValue::Int)
      .map_err(|e| e.to_string()),
    GetEncoding::Ascii3 => crate::device::parse_fw_version_response(buf)
      .map(CommandValue::Text)
      .map_err(|e| e.to_string()),
    GetEncoding::LengthPrefixedString => crate::device::parse_panel_name_response(buf)
      .map(CommandValue::Text)
      .map_err(|e| e.to_string()),
    GetEncoding::EdidString => {
      let raw = &buf[8..21];
      let text = String::from_utf8_lossy(raw)
        .trim_matches('\0')
        .trim()
        .to_string();
      Ok(CommandValue::Text(text))
    },
  }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
