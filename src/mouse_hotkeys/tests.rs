use std::sync::Arc;

use global_hotkey::hotkey::Modifiers;

use super::MouseButton;
use super::MouseFilter;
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
  let mut mouse = MouseHotkeys::default();
  let binding = "ctrl+MouseBack";

  mouse.bindings.insert(
    MouseHotkey::parse(binding).unwrap(),
    (
      binding.into(),
      Arc::new(move |name| {
        assert_eq!(name, binding);
        Ok(())
      }),
    ),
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
  callback(name).unwrap();
  assert!(mouse.on_input(release()).is_none());
}

#[test]
fn a_new_press_replaces_stale_state_from_a_missed_release() {
  let mut mouse = MouseHotkeys::default();
  let binding = "ctrl+MouseBack";

  mouse.bindings.insert(
    MouseHotkey::parse(binding).unwrap(),
    (
      binding.into(),
      Arc::new(move |name| {
        assert_eq!(name, binding);
        Ok(())
      }),
    ),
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
  callback(name).unwrap();
}

#[test]
fn mouse_filter_swallows_only_matched_press_and_paired_release() {
  let filter = MouseFilter::default();
  let binding = MouseHotkey::parse("ctrl+shift+MouseBack").unwrap();
  filter.insert(binding);

  // Unmatched click passes through.
  assert!(!filter.should_swallow(&MouseInput::Pressed(MouseButton::Back, Modifiers::empty())));
  assert!(!filter.should_swallow(&MouseInput::Released(MouseButton::Back)));

  // Matched press and its paired release are both swallowed.
  assert!(filter.should_swallow(&MouseInput::Pressed(
    MouseButton::Back,
    Modifiers::CONTROL | Modifiers::SHIFT,
  )));
  assert!(filter.should_swallow(&MouseInput::Released(MouseButton::Back)));

  // Subsequent release without a matched press passes through.
  assert!(!filter.should_swallow(&MouseInput::Released(MouseButton::Back)));

  // After removal, previously matched binding passes through again.
  filter.remove(&binding);
  assert!(!filter.should_swallow(&MouseInput::Pressed(
    MouseButton::Back,
    Modifiers::CONTROL | Modifiers::SHIFT,
  )));
}
