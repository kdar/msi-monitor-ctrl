pub mod commands;
pub mod models;

use std::thread;
use std::time::Duration;

use nusb::MaybeFuture;
use rusb::Device;
use rusb::DeviceDescriptor;
use rusb::DeviceHandle;
use rusb::Direction;
use rusb::GlobalContext;
use rusb::TransferType;
use rusb::UsbContext;
use serde::Deserialize;
use serde::Serialize;

use super::errors::StdError;
use self::models::ModelCapabilities;

// This is the monitor index which I think increments
// when you have multiple of these monitors.
const INDEX: u8 = 0x1;
// This is the size of the generic return value when requesting data
// from the monitor. 3 bytes.
const RETURN_VALUE_NUM: usize = 3;
// This is the index of the end of a generic return from a command.
const ON_END_INDEX: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbDeviceSummary {
  pub vendor_id: u16,
  pub product_id: u16,
  pub manufacturer: Option<String>,
  pub product_name: Option<String>,
  pub is_known_msi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
  pub model_id: Option<u32>,
  pub model_name: Option<String>,
  pub fw_version: Option<String>,
  pub uart_version: Option<u32>,
  pub panel_name: Option<String>,
  pub current_input: Option<u32>,
  pub current_input_label: Option<String>,
  pub current_kvm: Option<u32>,
  pub current_kvm_label: Option<String>,
  pub supports_kvm: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorProbe {
  pub vendor_id: u16,
  pub product_id: u16,
  pub manufacturer: Option<String>,
  pub product_name: Option<String>,
  pub model_id: Option<u32>,
  pub model_name: Option<String>,
  pub capabilities: Option<ModelCapabilities>,
  pub fw_version: Option<String>,
  pub uart_version: Option<u32>,
  pub panel_name: Option<String>,
  pub current_input: Option<u32>,
  pub current_input_label: Option<String>,
  pub current_kvm: Option<u32>,
  pub current_kvm_label: Option<String>,
  pub supported: bool,
  pub error: Option<String>,
}

// usb.idVendor == 0x1462 && usb.idProduct == 0x3fa4

pub(crate) struct MSIDevice {
  device_handle: DeviceHandle<GlobalContext>,
  in_endpoint: Endpoint,
  out_endpoint: Endpoint,
}

impl MSIDevice {
  pub(crate) fn open(vendor_id: u16, product_id: u16) -> Result<Self, Box<StdError>> {
    let Some(mut device) = get_device(vendor_id, product_id)? else {
      return Err("unable to find device".into());
    };
    let mut device_handle = device.open()?;
    if let Err(e) = device_handle.set_auto_detach_kernel_driver(true) {
      if e != rusb::Error::NotSupported {
        return Err(e.into());
      }
    }
    let device_desc = device.device_descriptor()?;

    let Some(out_endpoint) = find_endpoint(
      &mut device,
      &device_desc,
      Direction::Out,
      TransferType::Interrupt,
    ) else {
      return Err("could not find interrupt-out endpoint".into());
    };

    let Some(in_endpoint) = find_endpoint(
      &mut device,
      &device_desc,
      Direction::In,
      TransferType::Interrupt,
    ) else {
      return Err("could not find interrupt-in endpoint".into());
    };

    configure_endpoint(&mut device_handle, &out_endpoint).map_err(|err| {
      format!("could not configure interrupt-out endpoint {out_endpoint:?}: {err}")
    })?;
    if !in_endpoint.shares_interface_setting(&out_endpoint) {
      configure_endpoint(&mut device_handle, &in_endpoint).map_err(|err| {
        format!("could not configure interrupt-in endpoint {in_endpoint:?}: {err}")
      })?;
    }

    Ok(Self {
      device_handle,
      in_endpoint,
      out_endpoint,
    })
  }

  pub(crate) fn is_connected(vendor_id: u16, product_id: u16) -> Result<bool, Box<StdError>> {
    for _ in 0..3 {
      for device in rusb::devices()?.iter() {
        let device_desc = device.device_descriptor()?;

        if device_desc.vendor_id() == vendor_id && device_desc.product_id() == product_id {
          return Ok(true);
        }
      }
      thread::sleep(Duration::from_millis(200));
    }

    Ok(false)
  }

  fn get_uart_raw(&mut self, packet: [u8; 64]) -> Result<[u8; 64], Box<StdError>> {
    let mut buf = [0x00; 64];

    // Clear out anything so we can read properly.
    for _ in 0..10 {
      self
        .device_handle
        .read_interrupt(self.in_endpoint.address, &mut buf, Duration::from_millis(1))
        .ok();
    }

    let timeout = Duration::from_secs(1);

    self
      .device_handle
      .write_interrupt(self.out_endpoint.address, &packet, timeout)?;

    self
      .device_handle
      .read_interrupt(self.in_endpoint.address, &mut buf, timeout)
      .map_err(|err| match err {
        rusb::Error::Timeout => Box::<StdError>::from("not supported by this monitor (no response)"),
        other => Box::<StdError>::from(other),
      })?;

    if buf[1] != 0x35 {
      return Err(format!("failed to read: {:x?}", buf).into());
    }

    Ok(buf)
  }

  fn get_uart_cmd(&mut self, packet: [u8; 64]) -> Result<([u8; 64], u32), Box<StdError>> {
    let buf = self.get_uart_raw(packet)?;
    let num = parse_u32_response(&buf)?;
    Ok((buf, num))
  }

  pub(crate) fn get_model_id(&mut self) -> Result<u32, Box<StdError>> {
    let packet = make_packet(&[INDEX, 0x35, 0x38, 0x30, 0x30, 0x31, 0x34, 0x30, 0x0d]);
    let buf = self.get_uart_raw(packet)?;
    parse_model_id_response(&buf)
  }

  pub(crate) fn get_model_name(&mut self) -> Result<String, Box<StdError>> {
    let id = self.get_model_id()?;
    Ok(models::capabilities_for_model(id).name)
  }

  pub(crate) fn get_uart_version(&mut self) -> Result<u32, Box<StdError>> {
    let packet = make_packet(&[INDEX, 0x35, 0x38, 0x30, 0x30, 0x31, 0x35, 0x30, 0x0d]);
    let buf = self.get_uart_raw(packet)?;
    parse_uart_version_response(&buf)
  }

  pub(crate) fn get_fw_version(&mut self) -> Result<String, Box<StdError>> {
    let packet = make_packet(&[INDEX, 0x35, 0x38, 0x30, 0x30, 0x31, 0x3c, 0x30, 0x0d]);
    let buf = self.get_uart_raw(packet)?;
    parse_fw_version_response(&buf)
  }

  pub(crate) fn get_panel_name(&mut self) -> Result<String, Box<StdError>> {
    let packet = make_packet(&[INDEX, 0x35, 0x38, 0x30, 0x30, 0x31, 0x3f, 0x30, 0x0d]);
    let buf = self.get_uart_raw(packet)?;
    parse_panel_name_response(&buf)
  }

  pub(crate) fn info(&mut self) -> DeviceInfo {
    let model_id = self.get_model_id().ok();
    let caps = model_id.map(models::capabilities_for_model);
    let model_name = caps.as_ref().map(|c| c.name.clone());
    let supports_kvm = caps.as_ref().is_none_or(|c| c.supports_kvm);
    let fw_version = self.get_fw_version().ok().filter(|s| !s.is_empty());
    let uart_version = self.get_uart_version().ok().filter(|&v| v > 0);
    let panel_name = self.get_panel_name().ok().filter(|s| !s.is_empty());
    let current_input = self.get_input().ok();
    let current_input_label =
      current_input.map(|v| models::input_label(caps.as_ref(), v));
    let current_kvm = if supports_kvm {
      self.get_kvm().ok()
    } else {
      None
    };
    let current_kvm_label = current_kvm.map(|v| models::kvm_label(caps.as_ref(), v));
    DeviceInfo {
      model_id,
      model_name,
      fw_version,
      uart_version,
      panel_name,
      current_input,
      current_input_label,
      current_kvm,
      current_kvm_label,
      supports_kvm,
    }
  }

  pub(crate) fn get_kvm(&mut self) -> Result<u32, Box<StdError>> {
    let packet = make_packet(&[INDEX, 0x35, 0x38, 0x30, 0x30, 0x38, 0x3e, 0x30, 0x0d]);
    let (_, value) = self.get_uart_cmd(packet)?;
    Ok(value)
  }

  pub(crate) fn get_input(&mut self) -> Result<u32, Box<StdError>> {
    let packet = make_packet(&[INDEX, 0x35, 0x38, 0x30, 0x30, 0x35, 0x30, 0x30, 0x0d]);
    let (_, value) = self.get_uart_cmd(packet)?;
    Ok(value)
  }

  pub(crate) fn get_command(
    &mut self,
    spec: &commands::CommandSpec,
  ) -> Result<commands::CommandValue, Box<StdError>> {
    let packet = commands::build_get_packet(spec)?;
    let buf = self.get_uart_raw(packet)?;
    Ok(commands::parse_get_response(spec, &buf)?)
  }

  pub(crate) fn set_command(
    &mut self,
    spec: &commands::CommandSpec,
    value: u32,
  ) -> Result<(), Box<StdError>> {
    let packet = commands::build_set_packet(spec, value)?;
    let timeout = Duration::from_secs(1);
    self
      .device_handle
      .write_interrupt(self.out_endpoint.address, &packet, timeout)?;

    let mut buf = [0x00; 64];
    for _ in 0..5 {
      self
        .device_handle
        .read_interrupt(self.in_endpoint.address, &mut buf, Duration::from_millis(1))
        .ok();
    }
    Ok(())
  }

  pub(crate) fn get_feature(
    &mut self,
    name: &str,
  ) -> Result<commands::CommandValue, Box<StdError>> {
    let spec = commands::find_command(name)
      .ok_or_else(|| format!("unknown monitor command '{name}'"))?;
    self.get_command(spec)
  }

  pub(crate) fn set_feature(&mut self, name: &str, value: u32) -> Result<(), Box<StdError>> {
    let spec = commands::find_command(name)
      .ok_or_else(|| format!("unknown monitor command '{name}'"))?;
    self.set_command(spec, value)
  }

  // pub(crate) fn set_volume(&mut self, level: u8) -> Result<(), Box<StdError>> {
  //   let timeout = Duration::from_secs(1);

  //   let buf = make_packet(&[
  //     INDEX,
  //     0x35,
  //     0x62,
  //     0x30,
  //     0x30,
  //     0x38,
  //     0x37,
  //     0x30,
  //     0x30,
  //     0x30,
  //     0x30 + level,
  //     0xd,
  //   ]);
  //   self
  //     .device_handle
  //     .write_interrupt(self.out_endpoint.address, &buf, timeout)?;

  //   // There is a response but we don't care about it. This is more here
  //   // for the delay so you can set input and kvm one after another. Without
  //   // this delay, setting the kvm or input right after another could fail.
  //   // Another option is to retry on failure.
  //   let mut buf = [0x00; 64];
  //   for _ in 0..5 {
  //     self
  //       .device_handle
  //       .read_interrupt(self.in_endpoint.address, &mut buf, Duration::from_millis(1))
  //       .ok();
  //   }

  //   Ok(())
  // }

  pub(crate) fn set_input(&mut self, position: u8) -> Result<(), Box<StdError>> {
    if position > 9 {
      return Err(format!("position must be 0–9, got {position}").into());
    }
    let timeout = Duration::from_secs(1);

    let buf = make_packet(&[
      INDEX,
      0x35,
      0x62,
      0x30,
      0x30,
      0x35,
      0x30,
      0x30,
      0x30,
      0x30,
      0x30 + position,
      0x0d,
    ]);
    self
      .device_handle
      .write_interrupt(self.out_endpoint.address, &buf, timeout)?;

    // There is a response but we don't care about it. This is more here
    // for the delay so you can set input and kvm one after another. Without
    // this delay, setting the kvm or input right after another could fail.
    // Another option is to retry on failure.
    let mut buf = [0x00; 64];
    for _ in 0..5 {
      self
        .device_handle
        .read_interrupt(self.in_endpoint.address, &mut buf, Duration::from_millis(1))
        .ok();
    }

    Ok(())
  }

  pub(crate) fn set_kvm(&mut self, position: u8) -> Result<(), Box<StdError>> {
    if position > 9 {
      return Err(format!("position must be 0–9, got {position}").into());
    }
    let timeout = Duration::from_secs(1);

    let buf = make_packet(&[
      INDEX,
      0x35,
      0x62,
      0x30,
      0x30,
      0x38,
      0x3e,
      0x30,
      0x30,
      0x30,
      0x30 + position,
      0x0d,
    ]);
    self
      .device_handle
      .write_interrupt(self.out_endpoint.address, &buf, timeout)?;

    // There is a response but we don't care about it. This is more here
    // for the delay so you can set input and kvm one after another. Without
    // this delay, setting the kvm or input right after another could fail.
    // Another option is to retry on failure.
    let mut buf = [0x00; 64];
    for _ in 0..5 {
      self
        .device_handle
        .read_interrupt(self.in_endpoint.address, &mut buf, Duration::from_millis(1))
        .ok();
    }

    Ok(())
  }
}

#[derive(Debug)]
struct Endpoint {
  config: u8,
  iface: u8,
  setting: u8,
  address: u8,
  // interval: u8,
}

impl Endpoint {
  fn shares_interface_setting(&self, other: &Self) -> bool {
    self.config == other.config && self.iface == other.iface && self.setting == other.setting
  }
}

pub fn make_packet(slice: &[u8]) -> [u8; 64] {
  let mut buffer = [0x00; 64];
  let n = std::cmp::min(buffer.len(), slice.len());
  buffer[0..n].copy_from_slice(&slice[0..n]);
  buffer
}

pub(crate) fn parse_u32_response(buf: &[u8; 64]) -> Result<u32, Box<StdError>> {
  let slice = &buf[(ON_END_INDEX - (RETURN_VALUE_NUM - 1))..=ON_END_INDEX];
  Ok(std::str::from_utf8(slice)?.parse()?)
}

/// MSI encodes `CommandType.Model` as `0x30 + model_id` in the last value byte
/// (`buf[ON_END_INDEX]`), supporting model IDs up to 207, while some firmware may
/// return a 3-digit ASCII decimal string in `buf[8..=10]`.
pub(crate) fn parse_model_id_response(buf: &[u8; 64]) -> Result<u32, Box<StdError>> {
  let slice = &buf[(ON_END_INDEX - (RETURN_VALUE_NUM - 1))..=ON_END_INDEX];
  if slice.iter().all(|b| b.is_ascii_digit()) {
    return Ok(std::str::from_utf8(slice)?.parse()?);
  }
  let byte = buf[ON_END_INDEX];
  if byte >= 0x30 {
    return Ok(u32::from(byte - 0x30));
  }
  Err(format!("invalid model id bytes: {:x?}", slice).into())
}

pub(crate) fn parse_uart_version_response(buf: &[u8; 64]) -> Result<u32, Box<StdError>> {
  if buf[8] != b'V' {
    return Ok(0);
  }
  let digits = std::str::from_utf8(&buf[9..=10])?;
  Ok(digits.parse()?)
}

pub(crate) fn parse_fw_version_response(buf: &[u8; 64]) -> Result<String, Box<StdError>> {
  let s = std::str::from_utf8(&buf[8..=10])?;
  Ok(s.trim_matches('\0').trim().to_string())
}

pub(crate) fn parse_panel_name_response(buf: &[u8; 64]) -> Result<String, Box<StdError>> {
  let len = usize::from(buf[8]);
  let start = 9;
  let end = (start + len).min(buf.len());
  if len == 0 || start >= end {
    return Ok(String::new());
  }
  Ok(
    String::from_utf8_lossy(&buf[start..end])
      .trim_matches('\0')
      .trim()
      .to_string(),
  )
}

pub(crate) fn enumerate_usb_devices() -> Result<Vec<UsbDeviceSummary>, Box<StdError>> {
  Ok(nusb::list_devices()
    .wait()
    .map_err(|e| format!("failed to list USB devices: {e}"))?
    .map(|d| {
      let vendor_id = d.vendor_id();
      let product_id = d.product_id();
      UsbDeviceSummary {
        vendor_id,
        product_id,
        manufacturer: d.manufacturer_string().map(str::to_string),
        product_name: d.product_string().map(str::to_string),
        is_known_msi: models::is_known_msi_usb_id(vendor_id, product_id),
      }
    })
    .collect())
}

pub fn list_usb_devices() -> Result<Vec<UsbDeviceSummary>, Box<StdError>> {
  let mut devices = enumerate_usb_devices()?;
  // Deduplicate by (vid, pid, product_name) and pin known MSI devices to the top.
  devices.sort_by(|a, b| {
    b.is_known_msi
      .cmp(&a.is_known_msi)
      .then_with(|| a.vendor_id.cmp(&b.vendor_id))
      .then_with(|| a.product_id.cmp(&b.product_id))
  });
  devices.dedup_by(|a, b| a.vendor_id == b.vendor_id && a.product_id == b.product_id);
  Ok(devices)
}

pub fn probe_monitor(
  vendor_id: u16,
  product_id: u16,
  manufacturer: Option<String>,
  product_name: Option<String>,
) -> MonitorProbe {
  let mut probe = MonitorProbe {
    vendor_id,
    product_id,
    manufacturer,
    product_name,
    model_id: None,
    model_name: None,
    capabilities: None,
    fw_version: None,
    uart_version: None,
    panel_name: None,
    current_input: None,
    current_input_label: None,
    current_kvm: None,
    current_kvm_label: None,
    supported: false,
    error: None,
  };

  let mut dev = match MSIDevice::open(vendor_id, product_id) {
    Ok(d) => d,
    Err(err) => {
      probe.error = Some(err.to_string());
      return probe;
    },
  };

  if let Ok(model_id) = dev.get_model_id() {
    let caps = models::capabilities_for_model(model_id);
    probe.model_id = Some(model_id);
    probe.model_name = Some(caps.name.clone());
    probe.capabilities = Some(caps);
  }
  if let Ok(fw) = dev.get_fw_version()
    && !fw.is_empty()
  {
    probe.fw_version = Some(fw);
  }
  if let Ok(uart) = dev.get_uart_version()
    && uart > 0
  {
    probe.uart_version = Some(uart);
  }
  if let Ok(panel) = dev.get_panel_name()
    && !panel.is_empty()
  {
    probe.panel_name = Some(panel);
  }
  if let Ok(input) = dev.get_input() {
    probe.current_input = Some(input);
    probe.current_input_label = Some(models::input_label(probe.capabilities.as_ref(), input));
  }
  if probe
    .capabilities
    .as_ref()
    .is_none_or(|c| c.supports_kvm)
    && let Ok(kvm) = dev.get_kvm()
  {
    probe.current_kvm = Some(kvm);
    probe.current_kvm_label = Some(models::kvm_label(probe.capabilities.as_ref(), kvm));
  }

  probe.supported = probe.model_id.is_some() || probe.current_input.is_some();
  probe
}

pub fn discover_monitors() -> Vec<MonitorProbe> {
  let Ok(usb_devices) = list_usb_devices() else {
    return Vec::new();
  };
  usb_devices
    .into_iter()
    .filter(|d| d.is_known_msi)
    .map(|d| probe_monitor(d.vendor_id, d.product_id, d.manufacturer, d.product_name))
    .collect()
}

pub fn open_first_monitor() -> Result<MSIDevice, Box<StdError>> {
  let usb = list_usb_devices()?;
  let mon = usb
    .into_iter()
    .find(|d| d.is_known_msi)
    .ok_or("No supported MSI USB monitor detected")?;
  MSIDevice::open(mon.vendor_id, mon.product_id)
}

pub fn any_monitor_connected() -> bool {
  list_usb_devices()
    .map(|devices| devices.into_iter().any(|d| d.is_known_msi))
    .unwrap_or(false)
}

fn get_device(
  vendor_id: u16,
  product_id: u16,
) -> Result<Option<Device<GlobalContext>>, Box<StdError>> {
  for _ in 0..3 {
    for device in rusb::devices()?.iter() {
      let device_desc = device.device_descriptor()?;

      if device_desc.vendor_id() == vendor_id && device_desc.product_id() == product_id {
        return Ok(Some(device));
      }
    }
    thread::sleep(Duration::from_millis(200));
  }

  Ok(None)
}

fn configure_endpoint<T: UsbContext>(
  handle: &mut DeviceHandle<T>,
  endpoint: &Endpoint,
) -> rusb::Result<()> {
  if handle.active_configuration()? != endpoint.config {
    handle.set_active_configuration(endpoint.config)?;
  }
  #[cfg(target_os = "macos")]
  {
    if handle.kernel_driver_active(endpoint.iface).unwrap_or(true) {
      handle.detach_kernel_driver(endpoint.iface)?;
    }
  }
  handle.claim_interface(endpoint.iface)?;
  handle.set_alternate_setting(endpoint.iface, endpoint.setting)?;
  Ok(())
}

fn find_endpoint<T: UsbContext>(
  device: &mut Device<T>,
  device_desc: &DeviceDescriptor,
  direction: Direction,
  transfer_type: TransferType,
) -> Option<Endpoint> {
  for n in 0..device_desc.num_configurations() {
    let config_desc = match device.config_descriptor(n) {
      Ok(c) => c,
      Err(_) => continue,
    };

    for interface in config_desc.interfaces() {
      for interface_desc in interface.descriptors() {
        for endpoint_desc in interface_desc.endpoint_descriptors() {
          if endpoint_desc.direction() == direction
            && endpoint_desc.transfer_type() == transfer_type
          {
            return Some(Endpoint {
              config: config_desc.number(),
              iface: interface_desc.interface_number(),
              setting: interface_desc.setting_number(),
              address: endpoint_desc.address(),
              // interval: endpoint_desc.interval(),
            });
          }
        }
      }
    }
  }

  None
}

#[cfg(test)]
mod tests;
