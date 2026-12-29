//! Checks that the browser starts without the graphics driver where that does not start, and that it
//! says so if nothing else works either. The system is one whose driver is not there.
#![cfg(target_os = "linux")]

use std::fs;
use std::process::{Command, Output};

fn measure(settings: &[(&str, &str)]) -> Output {
    let folder = std::env::temp_dir().join(format!("sanderling-no-driver-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let driver = folder.join("driver.json");
    let missing =
        r#"{"file_format_version": "1.0.0", "ICD": {"library_path": "libEGL_missing.so.0"}}"#;
    fs::write(&driver, missing).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sanderling"))
        .args(["--measure", "data:text/html,<title>Drawn</title><p>Hello"])
        .env("XDG_DATA_HOME", &folder)
        .env("__EGL_VENDOR_LIBRARY_FILENAMES", &driver)
        .envs(settings.iter().copied())
        .output()
        .unwrap();
    fs::remove_dir_all(&folder).unwrap();
    output
}

#[test]
fn starts_without_the_driver() {
    let output = measure(&[]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    assert!(errors.contains("Trying without the driver"), "{errors}");
    assert!(
        String::from_utf8_lossy(&output.stdout).starts_with('{'),
        "{output:?}"
    );

    // As in the second try.
    let output = measure(&[("SANDERLING_WITHOUT_DRIVER", "1")]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(
        errors.contains("the graphics driver does not start"),
        "{errors}"
    );
    assert!(!errors.contains("panicked"), "{errors}");
}
