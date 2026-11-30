pub mod commands;
pub mod models;

use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hidapi::HidApi;
use hidapi::HidDevice;
use nusb::MaybeFuture;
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

type OpenRequest = (u16, u16, mpsc::Sender<Result<HidDevice, String>>);

/// On macOS, hidapi schedules its global `IOHIDManager` on the `CFRunLoop` of
/// whichever thread first calls `hid_init()`. Running all `HidApi` creation,
/// refresh, and `open()` calls on one persistent thread keeps that `CFRunLoop`
/// alive for the lifetime of the process and serializes enumeration safely.
fn open_hid_device(vendor_id: u16, product_id: u16) -> Result<HidDevice, String> {
  static HID_TX: OnceLock<mpsc::Sender<OpenRequest>> = OnceLock::new();
  let tx = HID_TX.get_or_init(|| {
    let (tx, rx) = mpsc::channel::<OpenRequest>();
    let _ = thread::Builder::new()
      .name("msi-hid-manager".into())
      .spawn(move || {
        let mut api = HidApi::new();
        while let Ok((vid, pid, reply)) = rx.recv() {
          if api.is_err() {
            api = HidApi::new();
          }
          let result = match &mut api {
            Ok(hid) => hid
              .refresh_devices()
              .and_then(|()| hid.open(vid, pid))
              .map_err(|err| err.to_string()),
            Err(err) => Err(err.to_string()),
          };
          let _ = reply.send(result);
        }
      });
    tx
  });

  let (reply_tx, reply_rx) = mpsc::channel();
  tx.send((vendor_id, product_id, reply_tx))
    .map_err(|_| "HID manager thread stopped".to_string())?;
  reply_rx
    .recv()
    .map_err(|_| "HID manager thread closed".to_string())?
}

pub(crate) struct MSIDevice {
  device: Mutex<HidDevice>,
}

impl MSIDevice {
  pub(crate) fn open(vendor_id: u16, product_id: u16) -> Result<Self, Box<StdError>> {
    let mut last_err = None;
    for attempt in 0..3 {
      match open_hid_device(vendor_id, product_id) {
        Ok(device) => {
          return Ok(Self {
            device: Mutex::new(device),
          });
        },
        Err(err) => {
          last_err = Some(err);
          if attempt < 2 {
            thread::sleep(Duration::from_millis(200));
          }
        },
      }
    }
    Err(match last_err {
      Some(err) => {
        format!("unable to open HID device 0x{vendor_id:04x}:0x{product_id:04x}: {err}").into()
      },
      None => "unable to find device".into(),
    })
  }

  pub(crate) fn is_connected(vendor_id: u16, product_id: u16) -> Result<bool, Box<StdError>> {
    for attempt in 0..3 {
      let found = nusb::list_devices()
        .wait()?
        .any(|d| d.vendor_id() == vendor_id && d.product_id() == product_id);
      if found {
        return Ok(true);
      }
      if attempt < 2 {
        thread::sleep(Duration::from_millis(200));
      }
    }

    Ok(false)
  }

  fn write_report(&self, packet: &[u8; 64]) -> Result<(), Box<StdError>> {
    self.device.lock().unwrap().write(packet)?;
    Ok(())
  }

  fn drain_reads(&self, count: usize) {
    let dev = self.device.lock().unwrap();
    let mut buf = [0x00; 64];
    for _ in 0..count {
      match dev.read_timeout(&mut buf, 1) {
        Ok(0) | Err(_) => break,
        Ok(_) => {},
      }
    }
  }

  fn get_uart_raw(&mut self, packet: [u8; 64]) -> Result<[u8; 64], Box<StdError>> {
    // Clear out any stale unread reports before issuing a new command.
    self.drain_reads(10);

    self.write_report(&packet)?;

    let mut buf = [0x00; 64];
    let n = self.device.lock().unwrap().read_timeout(&mut buf, 1000)?;
    if n == 0 {
      return Err("not supported by this monitor (no response)".into());
    }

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
    self.write_report(&packet)?;
    self.drain_reads(5);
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
    self.write_report(&buf)?;

    // Drain any ack report and provide brief spacing before a follow-up KVM write.
    self.drain_reads(5);
    Ok(())
  }

  pub(crate) fn set_kvm(&mut self, position: u8) -> Result<(), Box<StdError>> {
    if position > 9 {
      return Err(format!("position must be 0–9, got {position}").into());
    }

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
    self.write_report(&buf)?;

    self.drain_reads(5);
    Ok(())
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

#[cfg(test)]
mod tests;
