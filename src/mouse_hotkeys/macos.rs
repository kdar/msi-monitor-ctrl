use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::AtomicPtr;
use std::sync::atomic::Ordering;

use core_foundation::base::TCFType;
use core_foundation::mach_port::CFMachPortRef;
use core_foundation::runloop::CFRunLoop;
use core_foundation::runloop::kCFRunLoopCommonModes;
use core_graphics::event::CGEvent;
use core_graphics::event::CGEventFlags;
use core_graphics::event::CGEventTap;
use core_graphics::event::CGEventTapLocation;
use core_graphics::event::CGEventTapOptions;
use core_graphics::event::CGEventTapPlacement;
use core_graphics::event::CGEventType;
use core_graphics::event::CallbackResult;
use core_graphics::event::EventField;
use global_hotkey::hotkey::Modifiers;

use super::MouseButton;
use super::MouseFilter;
use super::MouseInput;
use super::MouseSink;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
  fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
}

pub(super) fn listen(
  sink: MouseSink,
  filter: MouseFilter,
  ready: impl FnOnce(),
) -> Result<(), String> {
  use CGEventType::LeftMouseDown;
  use CGEventType::LeftMouseUp;
  use CGEventType::OtherMouseDown;
  use CGEventType::OtherMouseUp;
  use CGEventType::RightMouseDown;
  use CGEventType::RightMouseUp;
  use CGEventType::TapDisabledByTimeout;
  use CGEventType::TapDisabledByUserInput;
  let tap_port = Arc::new(AtomicPtr::<c_void>::new(std::ptr::null_mut()));
  let events = vec![
    LeftMouseDown,
    LeftMouseUp,
    RightMouseDown,
    RightMouseUp,
    OtherMouseDown,
    OtherMouseUp,
  ];
  let make_tap = |options: CGEventTapOptions| {
    let tap_port_cb = Arc::clone(&tap_port);
    let sink = Arc::clone(&sink);
    let filter = filter.clone();
    CGEventTap::new(
      CGEventTapLocation::Session,
      CGEventTapPlacement::HeadInsertEventTap,
      options,
      events.clone(),
      move |_, kind, event| {
        if matches!(kind, TapDisabledByTimeout | TapDisabledByUserInput) {
          let port = tap_port_cb.load(Ordering::Acquire);
          if !port.is_null() {
            unsafe { CGEventTapEnable(port.cast(), true) };
          }
          return CallbackResult::Keep;
        }
        if let Some(button) = button(kind, event) {
          let input = match kind {
            LeftMouseDown | RightMouseDown | OtherMouseDown => {
              MouseInput::Pressed(button, modifiers(event.get_flags()))
            },
            _ => MouseInput::Released(button),
          };
          let swallow = filter.should_swallow(&input);
          sink(input);
          if swallow {
            return CallbackResult::Drop;
          }
        }
        CallbackResult::Keep
      },
    )
  };
  // Prefer an active tap (Default) so matched mouse hotkeys can be swallowed;
  // fall back to ListenOnly if Accessibility permission isn't granted.
  let tap = make_tap(CGEventTapOptions::Default)
    .or_else(|_| make_tap(CGEventTapOptions::ListenOnly))
    .map_err(|_| "could not start the macOS mouse listener. Allow Input Monitoring (or Accessibility to suppress clicks) in System Settings and relaunch".to_string())?;
  tap_port.store(
    tap.mach_port().as_concrete_TypeRef().cast(),
    Ordering::Release,
  );
  let source = tap
    .mach_port()
    .create_runloop_source(0)
    .map_err(|_| "could not create the macOS mouse listener run loop source".to_string())?;
  CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
  tap.enable();
  ready();
  CFRunLoop::run_current();
  Ok(())
}

fn button(kind: CGEventType, event: &CGEvent) -> Option<MouseButton> {
  use CGEventType::*;
  match kind {
    LeftMouseDown | LeftMouseUp => Some(MouseButton::Left),
    RightMouseDown | RightMouseUp => Some(MouseButton::Right),
    OtherMouseDown | OtherMouseUp => {
      match event.get_integer_value_field(EventField::MOUSE_EVENT_BUTTON_NUMBER) {
        2 => Some(MouseButton::Middle),
        3 => Some(MouseButton::Back),
        4 => Some(MouseButton::Forward),
        _ => None,
      }
    },
    _ => None,
  }
}

fn modifiers(flags: CGEventFlags) -> Modifiers {
  [
    (CGEventFlags::CGEventFlagControl, Modifiers::CONTROL),
    (CGEventFlags::CGEventFlagAlternate, Modifiers::ALT),
    (CGEventFlags::CGEventFlagShift, Modifiers::SHIFT),
    (CGEventFlags::CGEventFlagCommand, Modifiers::META),
  ]
  .into_iter()
  .filter_map(|(flag, modifier)| flags.contains(flag).then_some(modifier))
  .collect()
}
