# Bundled desktop themes

The JSON palettes in this directory are bundled into the Relay2FA desktop executable and loaded by GPUI Kit at startup. Add or remove a `.json` file here and rebuild; `build.rs` discovers the files automatically.

The themes are copied from [longbridge/gpui-kit v0.9.1](https://github.com/longbridge/gpui-kit/tree/v0.9.1/themes). Their upstream Apache-2.0 license is included as `LICENSE-APACHE`; author and source metadata are retained in each JSON file. Relay2FA uses GPUI Kit v0.10.0 and these theme files are parsed by the version used by the app.

The **Relay2FA** theme is the desktop counterpart of the Android app palette and is the default for new preferences. It is defined in `relay2fa.json` alongside the upstream themes.
