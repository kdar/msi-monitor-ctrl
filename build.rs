fn main() {
  if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
    let icon = "assets/msi-monitor-ctrl.ico";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
      .set_icon(icon)
      .compile_for("msi-monitor-ctrl")
      .expect("could not embed the MSI Monitor Ctrl icon");
  }
}
