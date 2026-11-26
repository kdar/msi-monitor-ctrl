use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
  bundle_themes();
  println!("cargo:rerun-if-changed=build.rs");
  if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
    let icon = "assets/msi-monitor-ctrl.ico";
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
      .set_icon(icon)
      .compile_for("msi-monitor-ctrl")
      .expect("could not embed the MSI Monitor Ctrl icon");
  }
}

/// Embed every JSON palette so the installed executable needs no adjacent theme files.
fn bundle_themes() {
  let themes_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("themes");
  println!("cargo:rerun-if-changed={}", themes_dir.display());
  let mut paths: Vec<_> = fs::read_dir(&themes_dir)
    .expect("cannot read themes directory")
    .map(|entry| entry.expect("cannot read theme entry").path())
    .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "json"))
    .collect();
  paths.sort();
  let mut source = String::from("const BUNDLED_THEMES: &[&str] = &[\n");
  for path in paths {
    println!("cargo:rerun-if-changed={}", path.display());
    source.push_str(&format!(
      "  include_str!({:?}),\n",
      path.to_str().expect("theme path must be UTF-8")
    ));
  }
  source.push_str("];\n");
  let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bundled_themes.rs");
  fs::write(out, source).expect("cannot generate bundled theme list");
}
