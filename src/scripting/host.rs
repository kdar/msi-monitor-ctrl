use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use enigo::Coordinate;
use enigo::Direction;
use enigo::Key;
use enigo::Keyboard;
use enigo::Mouse;
use mouse_position::mouse_position::Mouse as MousePos;
use rfd::MessageButtons;
use rfd::MessageDialog;
use rfd::MessageLevel;

use crate::errors::StdError;
use crate::state::WrappedEnigo;

pub(super) fn execute(program: &str, args: &[String]) -> Result<i32, Box<StdError>> {
  let status = Command::new(program)
    .args(args)
    .status()
    .map_err(|error| format!("Could not execute {program:?}: {error}"))?;
  if let Some(code) = status.code() {
    return Ok(code);
  }
  #[cfg(unix)]
  {
    use std::os::unix::process::ExitStatusExt;
    if let Some(signal) = status.signal() {
      return Ok(128 + signal);
    }
  }
  Err(format!("Program {program:?} ended without an exit status").into())
}

pub(super) fn msgbox(
  title: String,
  message: String,
  level: String,
  buttoncfg: HashMap<String, Vec<String>>,
) -> Result<(), Box<StdError>> {
  let level = match level.to_lowercase().as_str() {
    "info" | "" => MessageLevel::Info,
    "warning" => MessageLevel::Warning,
    "error" => MessageLevel::Error,
    _ => {
      return Err(format!("unknown msgbox level: {}", level).into());
    },
  };

  let mut buttons = buttoncfg.into_iter();
  let button_opt = buttons.next().unwrap_or(("Ok".into(), vec![]));
  let button_opt_len = button_opt.1.len();
  let mut x = button_opt.1.into_iter();
  let btns = match (button_opt.0.as_str(), button_opt_len) {
    ("Ok", 0) => MessageButtons::Ok,
    ("Ok", 1) => MessageButtons::OkCustom(x.next().unwrap()),
    ("OkCancel", 0) => MessageButtons::OkCancel,
    ("OkCancel", 1) => MessageButtons::OkCancelCustom(x.next().unwrap(), "Cancel".into()),
    ("OkCancel", 2) => MessageButtons::OkCancelCustom(x.next().unwrap(), x.next().unwrap()),
    ("YesNo", 0) => MessageButtons::YesNo,
    ("YesNoCancel", 0) => MessageButtons::YesNoCancel,
    ("YesNoCancel", 1) => {
      MessageButtons::YesNoCancelCustom(x.next().unwrap(), "No".into(), "Cancel".into())
    },
    ("YesNoCancel", 2) => {
      MessageButtons::YesNoCancelCustom(x.next().unwrap(), x.next().unwrap(), "Cancel".into())
    },
    ("YesNoCancel", 3) => {
      MessageButtons::YesNoCancelCustom(x.next().unwrap(), x.next().unwrap(), x.next().unwrap())
    },
    (type_, _) => {
      return Err(
        format!(
          "unknown msgbox buttons: {}={}",
          type_,
          x.as_slice().join(","),
        )
        .into(),
      );
    },
  };

  let dialog = MessageDialog::new()
    .set_title(title)
    .set_description(message)
    .set_buttons(btns)
    .set_level(level);
  dialog.show();
  Ok(())
}

pub(super) fn autorun(
  app_path: Option<String>,
  args: Option<Vec<String>>,
) -> Result<(), Box<StdError>> {
  let mut autolaunch = auto_launch::AutoLaunchBuilder::new();

  autolaunch
    .set_app_name(env!("CARGO_CRATE_NAME"))
    .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);

  match (app_path, args) {
    (Some(app_path), Some(args)) => {
      autolaunch
        .set_app_path(app_path.as_ref())
        .set_args(args.as_ref());
    },
    (Some(app_path), None) => {
      autolaunch.set_app_path(app_path.as_ref()).set_args(
        &std::env::args()
          .skip(1)
          .map(|v| format!(r#""{}""#, v))
          .collect::<Vec<_>>(),
      );
    },
    (None, Some(args)) => {
      autolaunch
        .set_app_path(std::env::current_exe()?.to_str().unwrap())
        .set_args(args.as_ref());
    },
    (None, None) => {
      autolaunch
        .set_app_path(std::env::current_exe()?.to_str().unwrap())
        .set_args(
          &std::env::args()
            .skip(1)
            .map(|v| format!(r#""{}""#, v))
            .collect::<Vec<_>>(),
        );
    },
  };

  let autolaunch = autolaunch.build()?;
  autolaunch.enable()?;

  Ok(())
}

pub(super) fn move_mouse(
  enigo: &Mutex<WrappedEnigo>,
  x: i64,
  y: i64,
  moving_time: f32,
  mode: &str,
) -> Result<(), Box<StdError>> {
  let moving_time = if moving_time > 10.0 {
    10.0
  } else {
    moving_time
  };

  let end_x = i32::try_from(x)?;
  let end_y = i32::try_from(y)?;

  let (start_x, start_y) = match MousePos::get_mouse_position() {
    MousePos::Position {
      x,
      y,
    } => (x, y),
    MousePos::Error => {
      return Err("could not get current mouse position".into());
    },
  };

  let (target_x, target_y) = match mode {
    "rel" => {
      (
        start_x
          .checked_add(end_x)
          .ok_or("mouse x coordinate is out of range")?,
        start_y
          .checked_add(end_y)
          .ok_or("mouse y coordinate is out of range")?,
      )
    },
    "abs" => (end_x, end_y),
    _ => {
      return Err(format!("unknown move_mouse mode: {}", mode).into());
    },
  };

  let mut enigo_guard = enigo.lock().unwrap();
  if moving_time <= 0.0 {
    enigo_guard
      .0
      .move_mouse(target_x, target_y, Coordinate::Abs)?;
    return Ok(());
  }

  let start = std::time::Instant::now();
  let duration = Duration::from_secs_f32(moving_time);

  while start.elapsed() < duration {
    let progress = start.elapsed().as_secs_f32() / moving_time;
    let cur_x = start_x as f32 + (target_x as f32 - start_x as f32) * progress;
    let cur_y = start_y as f32 + (target_y as f32 - start_y as f32) * progress;

    enigo_guard
      .0
      .move_mouse(cur_x as i32, cur_y as i32, Coordinate::Abs)?;
    std::thread::sleep(Duration::from_millis(10));
  }

  enigo_guard
    .0
    .move_mouse(target_x, target_y, Coordinate::Abs)?;
  Ok(())
}

pub(super) fn key(
  enigo: &Mutex<WrappedEnigo>,
  key_str: &str,
  direction: &str,
) -> Result<(), Box<StdError>> {
  let parsed_key = match key_str.to_lowercase().as_str() {
    #[cfg(target_os = "windows")]
    "num0" => Key::Num0,
    #[cfg(target_os = "windows")]
    "num1" => Key::Num1,
    #[cfg(target_os = "windows")]
    "num2" => Key::Num2,
    #[cfg(target_os = "windows")]
    "num3" => Key::Num3,
    #[cfg(target_os = "windows")]
    "num4" => Key::Num4,
    #[cfg(target_os = "windows")]
    "num5" => Key::Num5,
    #[cfg(target_os = "windows")]
    "num6" => Key::Num6,
    #[cfg(target_os = "windows")]
    "num7" => Key::Num7,
    #[cfg(target_os = "windows")]
    "num8" => Key::Num8,
    #[cfg(target_os = "windows")]
    "num9" => Key::Num9,
    #[cfg(target_os = "windows")]
    "a" => Key::A,
    #[cfg(target_os = "windows")]
    "b" => Key::B,
    #[cfg(target_os = "windows")]
    "c" => Key::C,
    #[cfg(target_os = "windows")]
    "d" => Key::D,
    #[cfg(target_os = "windows")]
    "e" => Key::E,
    #[cfg(target_os = "windows")]
    "f" => Key::F,
    #[cfg(target_os = "windows")]
    "g" => Key::G,
    #[cfg(target_os = "windows")]
    "h" => Key::H,
    #[cfg(target_os = "windows")]
    "i" => Key::I,
    #[cfg(target_os = "windows")]
    "j" => Key::J,
    #[cfg(target_os = "windows")]
    "k" => Key::K,
    #[cfg(target_os = "windows")]
    "l" => Key::L,
    #[cfg(target_os = "windows")]
    "m" => Key::M,
    #[cfg(target_os = "windows")]
    "n" => Key::N,
    #[cfg(target_os = "windows")]
    "o" => Key::O,
    #[cfg(target_os = "windows")]
    "p" => Key::P,
    #[cfg(target_os = "windows")]
    "q" => Key::Q,
    #[cfg(target_os = "windows")]
    "r" => Key::R,
    #[cfg(target_os = "windows")]
    "s" => Key::S,
    #[cfg(target_os = "windows")]
    "t" => Key::T,
    #[cfg(target_os = "windows")]
    "u" => Key::U,
    #[cfg(target_os = "windows")]
    "v" => Key::V,
    #[cfg(target_os = "windows")]
    "w" => Key::W,
    #[cfg(target_os = "windows")]
    "x" => Key::X,
    #[cfg(target_os = "windows")]
    "y" => Key::Y,
    #[cfg(target_os = "windows")]
    "z" => Key::Z,
    #[cfg(target_os = "windows")]
    "abntc1" => Key::AbntC1,
    #[cfg(target_os = "windows")]
    "abntc2" => Key::AbntC2,
    #[cfg(target_os = "windows")]
    "accept" => Key::Accept,
    "add" => Key::Add,
    "alt" => Key::Alt,
    #[cfg(target_os = "windows")]
    "apps" => Key::Apps,
    #[cfg(target_os = "windows")]
    "attn" => Key::Attn,
    "backspace" => Key::Backspace,
    #[cfg(all(unix, not(target_os = "macos")))]
    "break" => Key::Break,
    #[cfg(all(unix, not(target_os = "macos")))]
    "begin" => Key::Begin,
    #[cfg(target_os = "macos")]
    "brightnessdown" => Key::BrightnessDown,
    #[cfg(target_os = "macos")]
    "brightnessup" => Key::BrightnessUp,
    #[cfg(target_os = "windows")]
    "browserback" => Key::BrowserBack,
    #[cfg(target_os = "windows")]
    "browserfavorites" => Key::BrowserFavorites,
    #[cfg(target_os = "windows")]
    "browserforward" => Key::BrowserForward,
    #[cfg(target_os = "windows")]
    "browserhome" => Key::BrowserHome,
    #[cfg(target_os = "windows")]
    "browserrefresh" => Key::BrowserRefresh,
    #[cfg(target_os = "windows")]
    "browsersearch" => Key::BrowserSearch,
    #[cfg(target_os = "windows")]
    "browserstop" => Key::BrowserStop,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "cancel" => Key::Cancel,
    "capslock" => Key::CapsLock,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "clear" => Key::Clear,
    #[cfg(target_os = "macos")]
    "contrastup" => Key::ContrastUp,
    #[cfg(target_os = "macos")]
    "contrastdown" => Key::ContrastDown,
    "control" => Key::Control,
    #[cfg(target_os = "windows")]
    "convert" => Key::Convert,
    #[cfg(target_os = "windows")]
    "crsel" => Key::Crsel,
    #[cfg(target_os = "windows")]
    "dbealphanumeric" => Key::DBEAlphanumeric,
    #[cfg(target_os = "windows")]
    "dbecodeinput" => Key::DBECodeinput,
    #[cfg(target_os = "windows")]
    "dbedeterminestring" => Key::DBEDetermineString,
    #[cfg(target_os = "windows")]
    "dbeenterdlgconversionmode" => Key::DBEEnterDLGConversionMode,
    #[cfg(target_os = "windows")]
    "dbeenterimeconfigmode" => Key::DBEEnterIMEConfigMode,
    #[cfg(target_os = "windows")]
    "dbeenterwordregistermode" => Key::DBEEnterWordRegisterMode,
    #[cfg(target_os = "windows")]
    "dbeflushstring" => Key::DBEFlushString,
    #[cfg(target_os = "windows")]
    "dbehiragana" => Key::DBEHiragana,
    #[cfg(target_os = "windows")]
    "dbekatakana" => Key::DBEKatakana,
    #[cfg(target_os = "windows")]
    "dbenocodepoint" => Key::DBENoCodepoint,
    #[cfg(target_os = "windows")]
    "dbenoroman" => Key::DBENoRoman,
    #[cfg(target_os = "windows")]
    "dberoman" => Key::DBERoman,
    #[cfg(target_os = "windows")]
    "dbesbcschar" => Key::DBESBCSChar,
    #[cfg(target_os = "windows")]
    "dbeschar" => Key::DBESChar,
    "decimal" => Key::Decimal,
    "delete" => Key::Delete,
    "divide" => Key::Divide,
    "downarrow" => Key::DownArrow,
    #[cfg(target_os = "macos")]
    "eject" => Key::Eject,
    "end" => Key::End,
    #[cfg(target_os = "windows")]
    "ereof" => Key::Ereof,
    "escape" => Key::Escape,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "execute" => Key::Execute,
    #[cfg(target_os = "windows")]
    "exsel" => Key::Exsel,
    "f1" => Key::F1,
    "f2" => Key::F2,
    "f3" => Key::F3,
    "f4" => Key::F4,
    "f5" => Key::F5,
    "f6" => Key::F6,
    "f7" => Key::F7,
    "f8" => Key::F8,
    "f9" => Key::F9,
    "f10" => Key::F10,
    "f11" => Key::F11,
    "f12" => Key::F12,
    "f13" => Key::F13,
    "f14" => Key::F14,
    "f15" => Key::F15,
    "f16" => Key::F16,
    "f17" => Key::F17,
    "f18" => Key::F18,
    "f19" => Key::F19,
    "f20" => Key::F20,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "f21" => Key::F21,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "f22" => Key::F22,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "f23" => Key::F23,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "f24" => Key::F24,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f25" => Key::F25,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f26" => Key::F26,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f27" => Key::F27,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f28" => Key::F28,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f29" => Key::F29,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f30" => Key::F30,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f31" => Key::F31,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f32" => Key::F32,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f33" => Key::F33,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f34" => Key::F34,
    #[cfg(all(unix, not(target_os = "macos")))]
    "f35" => Key::F35,
    #[cfg(target_os = "macos")]
    "function" => Key::Function,
    #[cfg(target_os = "windows")]
    "final" => Key::Final,
    #[cfg(all(unix, not(target_os = "macos")))]
    "find" => Key::Find,
    #[cfg(target_os = "windows")]
    "gamepada" => Key::GamepadA,
    #[cfg(target_os = "windows")]
    "gamepadb" => Key::GamepadB,
    #[cfg(target_os = "windows")]
    "gamepaddpaddown" => Key::GamepadDPadDown,
    #[cfg(target_os = "windows")]
    "gamepaddpadleft" => Key::GamepadDPadLeft,
    #[cfg(target_os = "windows")]
    "gamepaddpadright" => Key::GamepadDPadRight,
    #[cfg(target_os = "windows")]
    "gamepaddpadup" => Key::GamepadDPadUp,
    #[cfg(target_os = "windows")]
    "gamepadleftshoulder" => Key::GamepadLeftShoulder,
    #[cfg(target_os = "windows")]
    "gamepadleftthumbstickbutton" => Key::GamepadLeftThumbstickButton,
    #[cfg(target_os = "windows")]
    "gamepadleftthumbstickdown" => Key::GamepadLeftThumbstickDown,
    #[cfg(target_os = "windows")]
    "gamepadleftthumbstickleft" => Key::GamepadLeftThumbstickLeft,
    #[cfg(target_os = "windows")]
    "gamepadleftthumbstickright" => Key::GamepadLeftThumbstickRight,
    #[cfg(target_os = "windows")]
    "gamepadleftthumbstickup" => Key::GamepadLeftThumbstickUp,
    #[cfg(target_os = "windows")]
    "gamepadlefttrigger" => Key::GamepadLeftTrigger,
    #[cfg(target_os = "windows")]
    "gamepadmenu" => Key::GamepadMenu,
    #[cfg(target_os = "windows")]
    "gamepadrightshoulder" => Key::GamepadRightShoulder,
    #[cfg(target_os = "windows")]
    "gamepadrightthumbstickbutton" => Key::GamepadRightThumbstickButton,
    #[cfg(target_os = "windows")]
    "gamepadrightthumbstickdown" => Key::GamepadRightThumbstickDown,
    #[cfg(target_os = "windows")]
    "gamepadrightthumbstickleft" => Key::GamepadRightThumbstickLeft,
    #[cfg(target_os = "windows")]
    "gamepadrightthumbstickright" => Key::GamepadRightThumbstickRight,
    #[cfg(target_os = "windows")]
    "gamepadrightthumbstickup" => Key::GamepadRightThumbstickUp,
    #[cfg(target_os = "windows")]
    "gamepadrighttrigger" => Key::GamepadRightTrigger,
    #[cfg(target_os = "windows")]
    "gamepadview" => Key::GamepadView,
    #[cfg(target_os = "windows")]
    "gamepadx" => Key::GamepadX,
    #[cfg(target_os = "windows")]
    "gamepady" => Key::GamepadY,
    #[cfg(target_os = "windows")]
    "hangeul" => Key::Hangeul,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "hangul" => Key::Hangul,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "hanja" => Key::Hanja,
    "help" => Key::Help,
    "home" => Key::Home,
    #[cfg(target_os = "windows")]
    "ico00" => Key::Ico00,
    #[cfg(target_os = "windows")]
    "icoclear" => Key::IcoClear,
    #[cfg(target_os = "windows")]
    "icohelp" => Key::IcoHelp,
    #[cfg(target_os = "macos")]
    "illuminationdown" => Key::IlluminationDown,
    #[cfg(target_os = "macos")]
    "illuminationup" => Key::IlluminationUp,
    #[cfg(target_os = "macos")]
    "illuminationtoggle" => Key::IlluminationToggle,
    #[cfg(target_os = "windows")]
    "imeoff" => Key::IMEOff,
    #[cfg(target_os = "windows")]
    "imeon" => Key::IMEOn,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "insert" => Key::Insert,
    #[cfg(target_os = "windows")]
    "junja" => Key::Junja,
    #[cfg(target_os = "windows")]
    "kana" => Key::Kana,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "kanji" => Key::Kanji,
    #[cfg(target_os = "windows")]
    "launchapp1" => Key::LaunchApp1,
    #[cfg(target_os = "windows")]
    "launchapp2" => Key::LaunchApp2,
    #[cfg(target_os = "windows")]
    "launchmail" => Key::LaunchMail,
    #[cfg(target_os = "windows")]
    "launchmediaselect" => Key::LaunchMediaSelect,
    #[cfg(target_os = "macos")]
    "launchpad" => Key::Launchpad,
    #[cfg(target_os = "macos")]
    "launchpanel" => Key::LaunchPanel,
    #[cfg(target_os = "windows")]
    "lbutton" => Key::LButton,
    "lcontrol" => Key::LControl,
    "leftarrow" => Key::LeftArrow,
    #[cfg(all(unix, not(target_os = "macos")))]
    "linefeed" => Key::Linefeed,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "lmenu" => Key::LMenu,
    "lshift" => Key::LShift,
    #[cfg(target_os = "windows")]
    "lwin" => Key::LWin,
    #[cfg(target_os = "windows")]
    "mbutton" => Key::MButton,
    #[cfg(target_os = "macos")]
    "mediafast" => Key::MediaFast,
    "medianexttrack" => Key::MediaNextTrack,
    "mediaplaypause" => Key::MediaPlayPause,
    "mediaprevtrack" => Key::MediaPrevTrack,
    #[cfg(target_os = "macos")]
    "mediarewind" => Key::MediaRewind,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "mediastop" => Key::MediaStop,
    "meta" => Key::Meta,
    #[cfg(target_os = "macos")]
    "missioncontrol" => Key::MissionControl,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "modechange" => Key::ModeChange,
    "multiply" => Key::Multiply,
    #[cfg(target_os = "windows")]
    "navigationaccept" => Key::NavigationAccept,
    #[cfg(target_os = "windows")]
    "navigationcancel" => Key::NavigationCancel,
    #[cfg(target_os = "windows")]
    "navigationdown" => Key::NavigationDown,
    #[cfg(target_os = "windows")]
    "navigationleft" => Key::NavigationLeft,
    #[cfg(target_os = "windows")]
    "navigationmenu" => Key::NavigationMenu,
    #[cfg(target_os = "windows")]
    "navigationright" => Key::NavigationRight,
    #[cfg(target_os = "windows")]
    "navigationup" => Key::NavigationUp,
    #[cfg(target_os = "windows")]
    "navigationview" => Key::NavigationView,
    #[cfg(target_os = "windows")]
    "noname" => Key::NoName,
    #[cfg(target_os = "windows")]
    "nonconvert" => Key::NonConvert,
    #[cfg(target_os = "windows")]
    "none" => Key::None,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "numlock" => Key::Numlock,
    "numpad0" => Key::Numpad0,
    "numpad1" => Key::Numpad1,
    "numpad2" => Key::Numpad2,
    "numpad3" => Key::Numpad3,
    "numpad4" => Key::Numpad4,
    "numpad5" => Key::Numpad5,
    "numpad6" => Key::Numpad6,
    "numpad7" => Key::Numpad7,
    "numpad8" => Key::Numpad8,
    "numpad9" => Key::Numpad9,
    #[cfg(target_os = "windows")]
    "oem1" => Key::OEM1,
    #[cfg(target_os = "windows")]
    "oem102" => Key::OEM102,
    #[cfg(target_os = "windows")]
    "oem2" => Key::OEM2,
    #[cfg(target_os = "windows")]
    "oem3" => Key::OEM3,
    #[cfg(target_os = "windows")]
    "oem4" => Key::OEM4,
    #[cfg(target_os = "windows")]
    "oem5" => Key::OEM5,
    #[cfg(target_os = "windows")]
    "oem6" => Key::OEM6,
    #[cfg(target_os = "windows")]
    "oem7" => Key::OEM7,
    #[cfg(target_os = "windows")]
    "oem8" => Key::OEM8,
    #[cfg(target_os = "windows")]
    "oemattn" => Key::OEMAttn,
    #[cfg(target_os = "windows")]
    "oemauto" => Key::OEMAuto,
    #[cfg(target_os = "windows")]
    "oemax" => Key::OEMAx,
    #[cfg(target_os = "windows")]
    "oembacktab" => Key::OEMBacktab,
    #[cfg(target_os = "windows")]
    "oemclear" => Key::OEMClear,
    #[cfg(target_os = "windows")]
    "oemcomma" => Key::OEMComma,
    #[cfg(target_os = "windows")]
    "oemcopy" => Key::OEMCopy,
    #[cfg(target_os = "windows")]
    "oemcusel" => Key::OEMCusel,
    #[cfg(target_os = "windows")]
    "oemenlw" => Key::OEMEnlw,
    #[cfg(target_os = "windows")]
    "oemfinish" => Key::OEMFinish,
    #[cfg(target_os = "windows")]
    "oemfjjisho" => Key::OEMFJJisho,
    #[cfg(target_os = "windows")]
    "oemfjloya" => Key::OEMFJLoya,
    #[cfg(target_os = "windows")]
    "oemfjmasshou" => Key::OEMFJMasshou,
    #[cfg(target_os = "windows")]
    "oemfjroya" => Key::OEMFJRoya,
    #[cfg(target_os = "windows")]
    "oemfjtouroku" => Key::OEMFJTouroku,
    #[cfg(target_os = "windows")]
    "oemjump" => Key::OEMJump,
    #[cfg(target_os = "windows")]
    "oemminus" => Key::OEMMinus,
    #[cfg(target_os = "windows")]
    "oemnecequal" => Key::OEMNECEqual,
    #[cfg(target_os = "windows")]
    "oempa1" => Key::OEMPA1,
    #[cfg(target_os = "windows")]
    "oempa2" => Key::OEMPA2,
    #[cfg(target_os = "windows")]
    "oempa3" => Key::OEMPA3,
    #[cfg(target_os = "windows")]
    "oemperiod" => Key::OEMPeriod,
    #[cfg(target_os = "windows")]
    "oemplus" => Key::OEMPlus,
    #[cfg(target_os = "windows")]
    "oemreset" => Key::OEMReset,
    #[cfg(target_os = "windows")]
    "oemwsctrl" => Key::OEMWsctrl,
    "option" => Key::Option,
    #[cfg(target_os = "windows")]
    "pa1" => Key::PA1,
    #[cfg(target_os = "windows")]
    "packet" => Key::Packet,
    "pagedown" => Key::PageDown,
    "pageup" => Key::PageUp,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "pause" => Key::Pause,
    #[cfg(target_os = "windows")]
    "play" => Key::Play,
    #[cfg(target_os = "macos")]
    "power" => Key::Power,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "printscr" => Key::PrintScr,
    #[cfg(target_os = "windows")]
    "processkey" => Key::Processkey,
    #[cfg(target_os = "windows")]
    "rbutton" => Key::RButton,
    #[cfg(target_os = "macos")]
    "rcommand" => Key::RCommand,
    "rcontrol" => Key::RControl,
    #[cfg(all(unix, not(target_os = "macos")))]
    "redo" => Key::Redo,
    "return" => Key::Return,
    "rightarrow" => Key::RightArrow,
    #[cfg(target_os = "windows")]
    "rmenu" => Key::RMenu,
    #[cfg(target_os = "macos")]
    "roption" => Key::ROption,
    "rshift" => Key::RShift,
    #[cfg(target_os = "windows")]
    "rwin" => Key::RWin,
    #[cfg(target_os = "windows")]
    "scroll" => Key::Scroll,
    #[cfg(all(unix, not(target_os = "macos")))]
    "scrolllock" => Key::ScrollLock,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "select" => Key::Select,
    #[cfg(all(unix, not(target_os = "macos")))]
    "scriptswitch" => Key::ScriptSwitch,
    #[cfg(target_os = "windows")]
    "separator" => Key::Separator,
    "shift" => Key::Shift,
    #[cfg(all(unix, not(target_os = "macos")))]
    "shiftlock" => Key::ShiftLock,
    #[cfg(target_os = "windows")]
    "sleep" => Key::Sleep,
    "space" => Key::Space,
    "subtract" => Key::Subtract,
    #[cfg(all(unix, not(target_os = "macos")))]
    "sysreq" => Key::SysReq,
    "tab" => Key::Tab,
    #[cfg(all(unix, not(target_os = "macos")))]
    "undo" => Key::Undo,
    "uparrow" => Key::UpArrow,
    #[cfg(target_os = "macos")]
    "vidmirror" => Key::VidMirror,
    "volumedown" => Key::VolumeDown,
    "volumemute" => Key::VolumeMute,
    "volumeup" => Key::VolumeUp,
    #[cfg(all(unix, not(target_os = "macos")))]
    "micmute" => Key::MicMute,
    #[cfg(target_os = "windows")]
    "xbutton1" => Key::XButton1,
    #[cfg(target_os = "windows")]
    "xbutton2" => Key::XButton2,
    #[cfg(target_os = "windows")]
    "zoom" => Key::Zoom,
    "enter" => Key::Return,
    "esc" => Key::Escape,
    "up" => Key::UpArrow,
    "down" => Key::DownArrow,
    "left" => Key::LeftArrow,
    "right" => Key::RightArrow,
    "ctrl" => Key::Control,
    "cmd" => Key::Meta,
    "win" => Key::Meta,
    "super" => Key::Meta,
    "pgup" => Key::PageUp,
    "pgdn" => Key::PageDown,
    "del" => Key::Delete,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "print" => Key::PrintScr,
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    "snapshot" => Key::PrintScr,
    s if s.chars().count() == 1 => Key::Unicode(s.chars().next().unwrap()),
    _ => {
      return Err(format!("unsupported key: {}", key_str).into());
    },
  };

  let parsed_dir = match direction.to_lowercase().as_str() {
    "press" | "p" => Direction::Press,
    "release" | "r" => Direction::Release,
    "click" | "c" => Direction::Click,
    _ => {
      return Err(format!("unsupported direction: {}", direction).into());
    },
  };

  let mut enigo_guard = enigo.lock().unwrap();
  enigo_guard.0.key(parsed_key, parsed_dir)?;
  Ok(())
}
