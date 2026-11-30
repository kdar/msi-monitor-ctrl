use std::cell::OnceCell;

use global_hotkey::hotkey::Modifiers;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Foundation::LRESULT;
use windows::Win32::Foundation::WPARAM;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_LWIN;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_MENU;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RWIN;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT;
use windows::Win32::UI::WindowsAndMessaging::CallNextHookEx;
use windows::Win32::UI::WindowsAndMessaging::DispatchMessageW;
use windows::Win32::UI::WindowsAndMessaging::GetMessageW;
use windows::Win32::UI::WindowsAndMessaging::HC_ACTION;
use windows::Win32::UI::WindowsAndMessaging::MSG;
use windows::Win32::UI::WindowsAndMessaging::MSLLHOOKSTRUCT;
use windows::Win32::UI::WindowsAndMessaging::SetWindowsHookExW;
use windows::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx;
use windows::Win32::UI::WindowsAndMessaging::WH_MOUSE_LL;
use windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN;
use windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP;
use windows::Win32::UI::WindowsAndMessaging::WM_MBUTTONDOWN;
use windows::Win32::UI::WindowsAndMessaging::WM_MBUTTONUP;
use windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONDOWN;
use windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONUP;
use windows::Win32::UI::WindowsAndMessaging::WM_XBUTTONDOWN;
use windows::Win32::UI::WindowsAndMessaging::WM_XBUTTONUP;
use windows::Win32::UI::WindowsAndMessaging::XBUTTON1;
use windows::Win32::UI::WindowsAndMessaging::XBUTTON2;

use super::MouseButton;
use super::MouseFilter;
use super::MouseInput;
use super::MouseSink;

thread_local! {
  static HOOK: OnceCell<(MouseSink, MouseFilter)> = const { OnceCell::new() };
}

pub(super) fn listen(
  sink: MouseSink,
  filter: MouseFilter,
  ready: impl FnOnce(),
) -> Result<(), String> {
  HOOK.with(|current| {
    let _ = current.set((sink, filter));
  });
  let hook = unsafe {
    GetModuleHandleW(None)
      .and_then(|module| SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_event), Some(module.into()), 0))
  }
  .map_err(|err| format!("could not install Windows mouse listener: {err}"))?;
  ready();

  let mut message = MSG::default();
  let result = loop {
    match unsafe { GetMessageW(&mut message, None, 0, 0) }.0 {
      -1 => break Err(windows::core::Error::from_thread().to_string()),
      0 => break Ok(()),
      _ => unsafe { DispatchMessageW(&message) },
    };
  };
  let _ = unsafe { UnhookWindowsHookEx(hook) };
  result
}

unsafe extern "system" fn mouse_event(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
  if code == HC_ACTION as i32
    && let Some(input) = match message.0 as u32 {
      WM_LBUTTONDOWN => Some(press(MouseButton::Left)),
      WM_MBUTTONDOWN => Some(press(MouseButton::Middle)),
      WM_RBUTTONDOWN => Some(press(MouseButton::Right)),
      WM_LBUTTONUP => Some(MouseInput::Released(MouseButton::Left)),
      WM_MBUTTONUP => Some(MouseInput::Released(MouseButton::Middle)),
      WM_RBUTTONUP => Some(MouseInput::Released(MouseButton::Right)),
      WM_XBUTTONDOWN | WM_XBUTTONUP => {
        // HC_ACTION supplies a valid MSLLHOOKSTRUCT for this message.
        let button = (unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) }.mouseData >> 16) as u16;
        let button = match button {
          XBUTTON1 => Some(MouseButton::Back),
          XBUTTON2 => Some(MouseButton::Forward),
          _ => None,
        };
        if message.0 as u32 == WM_XBUTTONDOWN {
          button.map(press)
        } else {
          button.map(MouseInput::Released)
        }
      },
      _ => None,
    }
  {
    let swallow = HOOK.with(|hook| {
      hook.get().is_some_and(|(sink, filter)| {
        let swallow = filter.should_swallow(&input);
        sink(input);
        swallow
      })
    });
    if swallow {
      return LRESULT(1);
    }
  }
  unsafe { CallNextHookEx(None, code, message, data) }
}

fn press(button: MouseButton) -> MouseInput {
  let modifiers = [
    (VK_CONTROL, Modifiers::CONTROL),
    (VK_MENU, Modifiers::ALT),
    (VK_SHIFT, Modifiers::SHIFT),
    (VK_LWIN, Modifiers::META),
    (VK_RWIN, Modifiers::META),
  ]
  .into_iter()
  .filter_map(|(key, modifier)| {
    (unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0).then_some(modifier)
  })
  .collect();
  MouseInput::Pressed(button, modifiers)
}
