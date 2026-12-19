// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use std::process::Command;

#[test]
fn cli_sets_gets_validates_and_enforces_autologin_policy() {
    // Arrange
    let bin = env!("CARGO_BIN_EXE_sigmaos-lightdm");
    let dir = std::env::temp_dir().join(format!(
        "sigmaos-lightdm-it-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let sess = dir.join("xsessions");
    std::fs::create_dir_all(&sess).unwrap();
    std::fs::write(sess.join("xfce.desktop"), "[Desktop Entry]\nName=XFCE\n").unwrap();
    let cfg = dir.join("lightdm.conf");

    // Act
    let set_greeter = Command::new(bin)
        .args([
            "set",
            cfg.to_str().unwrap(),
            "Seat:*",
            "greeter-session",
            "lightdm-gtk-greeter",
        ])
        .output()
        .expect("set greeter");
    let get_greeter = Command::new(bin)
        .args(["get", cfg.to_str().unwrap(), "Seat:*", "greeter-session"])
        .output()
        .expect("get greeter");
    let val_ok = Command::new(bin)
        .args(["validate", cfg.to_str().unwrap()])
        .output()
        .expect("validate ok");
    let set_auto = Command::new(bin)
        .args([
            "set",
            cfg.to_str().unwrap(),
            "Seat:*",
            "autologin-user",
            "live",
        ])
        .output()
        .expect("set autologin");
    let val_deny = Command::new(bin)
        .args(["validate", cfg.to_str().unwrap()])
        .output()
        .expect("validate deny");
    let val_allow = Command::new(bin)
        .args(["validate", cfg.to_str().unwrap(), "--allow-autologin"])
        .output()
        .expect("validate allow");
    let sessions = Command::new(bin)
        .args(["sessions", sess.to_str().unwrap()])
        .output()
        .expect("sessions");

    // Assert
    assert!(set_greeter.status.success());
    assert_eq!(
        String::from_utf8_lossy(&get_greeter.stdout).trim(),
        "lightdm-gtk-greeter"
    );
    assert!(val_ok.status.success());
    assert!(set_auto.status.success());
    assert!(
        !val_deny.status.success(),
        "autologin should be rejected by default"
    );
    assert!(val_allow.status.success());
    assert!(String::from_utf8_lossy(&sessions.stdout).contains("xfce"));
    let _ = std::fs::remove_dir_all(&dir);
}
