use global_hotkey::hotkey::Modifiers;
use tao::event_loop::EventLoopProxy;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput;
use x11rb::protocol::xinput::XIEventMask;
use x11rb::protocol::xproto;
use x11rb::protocol::xproto::KeyButMask;

use super::MouseButton;
use super::MouseInput;
use crate::events::AppEvent;

const XI_ALL_MASTER_DEVICES: u16 = 1;

pub(super) fn listen(proxy: EventLoopProxy<AppEvent>, ready: impl FnOnce()) -> Result<(), String> {
  if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland") {
    return Err("global mouse hotkeys on Linux require an X11 session".into());
  }
  let (conn, screen_num) = x11rb::connect(None)
    .map_err(|err| format!("could not connect to X11 for global mouse hotkeys: {err}"))?;
  let root = conn.setup().roots[screen_num].root;

  let version = xinput::xi_query_version(&conn, 2, 0)
    .map_err(|err| format!("could not query XInput2: {err}"))?
    .reply()
    .map_err(|err| format!("XInput2 is not available on this X11 server: {err}"))?;
  if version.major_version < 2 {
    return Err("global mouse hotkeys on Linux require XInput2".into());
  }

  let mask = xinput::EventMask {
    deviceid: XI_ALL_MASTER_DEVICES,
    mask: vec![XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_BUTTON_RELEASE],
  };
  xinput::xi_select_events(&conn, root, &[mask])
    .map_err(|err| format!("could not subscribe to X11 mouse events: {err}"))?
    .check()
    .map_err(|err| format!("could not enable X11 mouse listener: {err}"))?;
  conn
    .flush()
    .map_err(|err| format!("could not flush X11 mouse listener setup: {err}"))?;

  ready();
  loop {
    let event = conn
      .wait_for_event()
      .map_err(|err| format!("X11 mouse listener failed: {err}"))?;
    let input = match event {
      Event::XinputRawButtonPress(event) => button(event.detail).map(|button| {
        let modifiers = xproto::query_pointer(&conn, root)
          .ok()
          .and_then(|cookie| cookie.reply().ok())
          .map(|reply| modifiers(reply.mask))
          .unwrap_or_else(Modifiers::empty);
        MouseInput::Pressed(button, modifiers)
      }),
      Event::XinputRawButtonRelease(event) => button(event.detail).map(MouseInput::Released),
      _ => None,
    };
    if let Some(input) = input {
      let _ = proxy.send_event(AppEvent::MouseInput(input));
    }
  }
}

fn button(detail: u32) -> Option<MouseButton> {
  match detail {
    1 => Some(MouseButton::Left),
    2 => Some(MouseButton::Middle),
    3 => Some(MouseButton::Right),
    8 => Some(MouseButton::Back),
    9 => Some(MouseButton::Forward),
    _ => None,
  }
}

fn modifiers(mask: KeyButMask) -> Modifiers {
  [
    (KeyButMask::CONTROL, Modifiers::CONTROL),
    (KeyButMask::MOD1, Modifiers::ALT),
    (KeyButMask::SHIFT, Modifiers::SHIFT),
    (KeyButMask::MOD4, Modifiers::SUPER),
  ]
  .into_iter()
  .filter_map(|(flag, modifier)| mask.contains(flag).then_some(modifier))
  .collect()
}
