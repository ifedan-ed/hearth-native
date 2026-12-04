//! Builds the app's resources (data/: the icons from design/icons.json, the
//! app's own icon and the style sheet) into one GResource bundle, linked into the program.
//! The bundle's list is written here from the folder, so a new icon from
//! tools/icons/generate.py needs no second list kept by hand.

use std::path::Path;

fn main() {
    let data = Path::new("data");
    let icons = data.join("icons/scalable/actions");
    let mut names: Vec<String> = std::fs::read_dir(&icons)
        .expect("data/icons/scalable/actions: run tools/icons/generate.py")
        .map(|e| e.expect("a readable folder").file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".svg"))
        .collect();
    names.sort();
    let mut files = String::new();
    for n in &names {
        files.push_str(&format!("    <file compressed=\"true\">icons/scalable/actions/{n}</file>\n"));
    }
    // The app's icon too, so the sign-in page shows it before (or without)
    // an install into the icon theme.
    for icon in
        ["scalable/apps/com.danvics.hearth.desktop.svg", "symbolic/apps/com.danvics.hearth.desktop-symbolic.svg"]
    {
        files.push_str(&format!("    <file alias=\"icons/{icon}\">icons/hicolor/{icon}</file>\n"));
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gresources>\n  <gresource prefix=\"/com/danvics/hearth/desktop\">\n    <file>style.css</file>\n{files}  </gresource>\n</gresources>\n"
    );
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let list = Path::new(&out).join("resources.gresource.xml");
    std::fs::write(&list, xml).expect("OUT_DIR is writable");
    println!("cargo::rerun-if-changed=data/style.css");
    println!("cargo::rerun-if-changed=data/icons");
    glib_build_tools::compile_resources(&[data], list.to_str().expect("a UTF-8 path"), "hearth-desktop.gresource");
}
