use global_hotkey::hotkey::Modifiers;
use mlua::Lua;

use super::MouseButton;
use super::MouseHotkey;
use super::MouseHotkeys;
use super::MouseInput;

#[test]
fn parses_a_button_and_modifiers_in_either_order() {
  let binding = MouseHotkey::parse(" Shift + CTRL + MouseBack ").unwrap();
  assert_eq!(binding.button, MouseButton::Back);
  assert_eq!(binding.modifiers, Modifiers::CONTROL | Modifiers::SHIFT);
  assert_eq!(
    binding,
    MouseHotkey::parse("control+shift+mouseback").unwrap()
  );
  assert_eq!(
    MouseHotkey::parse("MouseMiddle").unwrap().modifiers,
    Modifiers::empty()
  );
}

#[test]
fn rejects_ambiguous_or_invalid_bindings() {
  for invalid in [
    "",
    "ctrl+",
    "ctrl++MouseBack",
    "ctrl+control+MouseBack",
    "MouseBack+MouseForward",
    "MouseBack+ctrl",
  ] {
    assert!(MouseHotkey::parse(invalid).is_err(), "{invalid}");
  }
}

#[test]
fn a_matching_press_fires_once_when_that_button_is_released() {
  let lua = Lua::new();
  let mut mouse = MouseHotkeys::default();
  let binding = "ctrl+MouseBack";
  let callback = lua.create_function(|_, arg: String| Ok(arg)).unwrap();
  mouse.bindings.insert(
    MouseHotkey::parse(binding).unwrap(),
    (binding.into(), callback),
  );

  let press = |modifiers| MouseInput::Pressed(MouseButton::Back, modifiers);
  let release = || MouseInput::Released(MouseButton::Back);

  assert!(mouse.on_input(release()).is_none());
  assert!(
    mouse
      .on_input(press(Modifiers::CONTROL | Modifiers::SHIFT))
      .is_none()
  );
  assert!(mouse.on_input(release()).is_none());
  assert!(mouse.on_input(press(Modifiers::CONTROL)).is_none());
  assert!(
    mouse
      .on_input(MouseInput::Released(MouseButton::Forward))
      .is_none()
  );
  let (name, callback) = mouse.on_input(release()).unwrap();
  assert_eq!(callback.call::<String>(name).unwrap(), binding);
  assert!(mouse.on_input(release()).is_none());
}

#[test]
fn a_new_press_replaces_stale_state_from_a_missed_release() {
  let lua = Lua::new();
  let mut mouse = MouseHotkeys::default();
  let binding = "ctrl+MouseBack";
  let callback = lua.create_function(|_, arg: String| Ok(arg)).unwrap();
  mouse.bindings.insert(
    MouseHotkey::parse(binding).unwrap(),
    (binding.into(), callback),
  );

  let press = |modifiers| MouseInput::Pressed(MouseButton::Back, modifiers);
  let release = || MouseInput::Released(MouseButton::Back);

  // Missed release after a matched press must not fire on a later unmodified click.
  assert!(mouse.on_input(press(Modifiers::CONTROL)).is_none());
  assert!(mouse.on_input(press(Modifiers::empty())).is_none());
  assert!(mouse.on_input(release()).is_none());

  // Missed release after an unmatched press must not suppress a later matched click.
  assert!(mouse.on_input(press(Modifiers::empty())).is_none());
  assert!(mouse.on_input(press(Modifiers::CONTROL)).is_none());
  let (name, callback) = mouse.on_input(release()).unwrap();
  assert_eq!(callback.call::<String>(name).unwrap(), binding);
}
