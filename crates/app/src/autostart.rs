//! Cross-platform auto-start helper (Windows HKCU Run / macOS LaunchAgent `.plist`).
//! Automatically cleans up legacy `MiHyperConnectLite` entries so upgrades never launch duplicates.
use anyhow::Result;

#[cfg(target_os = "macos")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let name = "HyperDrop";
        let legacy_name = "MiHyperConnectLite";

        // Remove legacy Run value if present so upgraded users don't run two daemons.
        let mut del_legacy = Command::new("reg");
        del_legacy.args(["delete", key, "/v", legacy_name, "/f"]);
        del_legacy.creation_flags(0x0800_0000);
        let _ = del_legacy.output();

        if enabled {
            let cmd = format!("\"{}\" --daemon", exe.display());
            let mut c = Command::new("reg");
            c.args(["add", key, "/v", name, "/t", "REG_SZ", "/d", &cmd, "/f"]);
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            let _ = c.output()?;
        } else {
            let mut c = Command::new("reg");
            c.args(["delete", key, "/v", name, "/f"]);
            c.creation_flags(0x0800_0000);
            let _ = c.output()?;
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .ok_or_else(|| anyhow::anyhow!("cannot locate HOME directory"))?;
        let dir = home.join("Library").join("LaunchAgents");
        let label = "io.zeroye.hyperdrop";
        let file = dir.join(format!("{label}.plist"));
        let legacy_file = dir.join("io.aurum807.mi-hyperconnect.plist");
        if legacy_file.exists() {
            let _ = std::fs::remove_file(&legacy_file);
        }
        if enabled {
            std::fs::create_dir_all(&dir)?;
            let exe_escaped = xml_escape(&exe.display().to_string());
            let plist = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{label}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe_escaped}</string>
        <string>--daemon</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Background</string>
</dict>
</plist>
"#
            );
            std::fs::write(&file, plist)?;
        } else if file.exists() {
            std::fs::remove_file(&file)?;
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (enabled, exe);
        Ok(())
    }
}
