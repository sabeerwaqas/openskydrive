//! Linux desktop capability diagnostics.

use std::io::Write;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Probe {
    Available,
    Unavailable(String),
}

impl Probe {
    fn detail(&self) -> &str {
        match self {
            Self::Available => "available",
            Self::Unavailable(reason) => reason,
        }
    }
}

fn desktop_session() -> &'static str {
    session_from_values(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var_os("WAYLAND_DISPLAY").as_deref().and_then(|value| value.to_str()),
        std::env::var_os("DISPLAY").as_deref().and_then(|value| value.to_str()),
    )
}

fn session_from_values(
    session_type: Option<&str>,
    wayland_display: Option<&str>,
    display: Option<&str>,
) -> &'static str {
    match session_type {
        Some("wayland") => "Wayland",
        Some("x11") => "X11",
        _ if wayland_display.is_some() => "Wayland (detected from WAYLAND_DISPLAY)",
        _ if display.is_some() => "X11 (detected from DISPLAY; may be XWayland)",
        _ => "unknown",
    }
}

fn portal_interface(interface: &str) -> Probe {
    match Command::new("gdbus")
        .args([
            "introspect",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
        ])
        .output()
    {
        Ok(output) if output.status.success() => {
            let output = String::from_utf8_lossy(&output.stdout);
            if output.contains(&format!("interface org.freedesktop.portal.{interface}")) {
                Probe::Available
            } else {
                Probe::Unavailable(format!("portal interface {interface} is not exported"))
            }
        }
        Ok(output) => Probe::Unavailable(format!(
            "desktop portal is not reachable: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Probe::Unavailable(format!("could not run gdbus: {error}")),
    }
}

fn user_bus_name(name: &str) -> Probe {
    match Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.NameHasOwner",
            name,
        ])
        .output()
    {
        Ok(output) if output.status.success() && String::from_utf8_lossy(&output.stdout).contains("true") => {
            Probe::Available
        }
        Ok(output) if output.status.success() => Probe::Unavailable("no user-bus service owner".to_owned()),
        Ok(output) => Probe::Unavailable(format!(
            "could not query the user bus: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Probe::Unavailable(format!("could not run gdbus: {error}")),
    }
}

fn atspi_bus() -> Probe {
    match Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.a11y.Bus",
            "--object-path",
            "/org/a11y/bus",
            "--method",
            "org.a11y.Bus.GetAddress",
        ])
        .output()
    {
        Ok(output)
            if output.status.success() && String::from_utf8_lossy(&output.stdout).contains("unix:path=") =>
        {
            Probe::Available
        }
        Ok(output) => Probe::Unavailable(format!(
            "AT-SPI bus address is unavailable: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Probe::Unavailable(format!("could not run gdbus: {error}")),
    }
}

fn pipewire() -> Probe {
    match Command::new("pw-cli").args(["info", "0"]).output() {
        Ok(output) if output.status.success() => Probe::Available,
        Ok(output) => Probe::Unavailable(format!(
            "PipeWire is not reachable: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Probe::Unavailable(format!("could not run pw-cli: {error}")),
    }
}

fn gio() -> Probe {
    match Command::new("gio").arg("--version").output() {
        Ok(output) if output.status.success() => Probe::Available,
        Ok(output) => Probe::Unavailable(format!(
            "GIO could not be queried: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Probe::Unavailable(format!("could not run gio: {error}")),
    }
}

/// Prints desktop capabilities without prompting or changing system configuration.
///
/// The `request` flag is intentionally non-interactive on Linux: desktop portals ask for
/// consent when capture or input sessions start, and unrelated service checks must not prompt.
///
/// # Errors
/// Returns an error if standard output cannot be written.
pub fn report(request: bool) -> anyhow::Result<()> {
    let checks = [
        ("Desktop session", desktop_session().to_owned()),
        ("Screen capture portal", portal_interface("ScreenCast").detail().to_owned()),
        ("Remote desktop portal", portal_interface("RemoteDesktop").detail().to_owned()),
        ("PipeWire", pipewire().detail().to_owned()),
        ("AT-SPI bus", atspi_bus().detail().to_owned()),
        ("Secret Service", user_bus_name("org.freedesktop.secrets").detail().to_owned()),
        ("Application launcher", gio().detail().to_owned()),
        (
            "Wayland portal input",
            "available only with explicit consent using `start --portal-input`; manual physical input is not reported"
                .to_owned(),
        ),
    ];
    let mut out = std::io::stdout().lock();
    for (label, detail) in checks {
        writeln!(out, "{label}: {detail}")?;
    }
    if request {
        writeln!(
            out,
            "Screen sharing asks for consent when capture starts; screen and input access ask for consent with `start --portal-input`. `doctor --request` does not grant consent or change accessibility settings."
        )?;
    }
    writeln!(
        out,
        "For AT-SPI inspection, enable accessibility in your desktop settings and confirm the AT-SPI bus is available."
    )?;
    writeln!(
        out,
        "Wayland portal input is opt-in. Manual physical mouse/keyboard events cannot be monitored for interruption; press Ctrl-C in the terminal to stop and release held input."
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_session_type_is_preferred_over_display_variables() {
        assert_eq!(session_from_values(Some("x11"), Some("wayland-0"), Some(":0")), "X11");
        assert_eq!(session_from_values(Some("wayland"), None, Some(":0")), "Wayland");
        assert_eq!(
            session_from_values(None, None, Some(":0")),
            "X11 (detected from DISPLAY; may be XWayland)"
        );
        assert_eq!(session_from_values(None, None, None), "unknown");
    }
}
