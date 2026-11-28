register_hotkey("ctrl+alt+shift+F11", (binding) => {
  console.log("JavaScript hotkey received", binding);
});

main_loop();
