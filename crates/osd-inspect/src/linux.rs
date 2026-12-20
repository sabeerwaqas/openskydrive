//! Linux accessibility snapshots through the desktop's AT-SPI bus.

use crate::{Element, Frame, InspectError, Snapshot};
use atspi::{
    CoordType, State,
    connection::AccessibilityConnection,
    proxy::{
        accessible::{AccessibleProxy, ObjectRefExt},
        component::ComponentProxy,
        text::TextProxy,
    },
    zbus::{fdo::DBusProxy, names::BusName},
};
use std::{future::Future, path::Path, pin::Pin};

const MAX_TREE_DEPTH: usize = 48;
const MAX_TREE_ELEMENTS: usize = 1_000;
const MAX_VALUE_CHARS: i32 = 4_000;

/// Reads the frontmost application's focused window and accessible descendants.
///
/// # Errors
/// Returns an actionable error if the AT-SPI bus is unavailable, no active window exists,
/// a protected credential application is frontmost, or an accessibility request fails.
pub async fn snapshot() -> Result<Snapshot, InspectError> {
    let connection = AccessibilityConnection::new().await.map_err(|error| {
        InspectError::AccessibilityUnavailable(format!(
            "{error}. Enable accessibility in your desktop settings and rerun `openskydrive inspect`."
        ))
    })?;
    let bus = DBusProxy::new(connection.connection()).await.map_err(accessibility_error)?;
    let registry = AccessibleProxy::builder(connection.connection())
        .destination("org.a11y.atspi.Registry")
        .map_err(accessibility_error)?
        .path("/org/a11y/atspi/accessible/root")
        .map_err(accessibility_error)?
        .build()
        .await
        .map_err(accessibility_error)?;
    let applications = registry.get_children().await.map_err(accessibility_error)?;

    for application_ref in applications {
        if application_ref.is_null() {
            continue;
        }
        let application = application_ref
            .as_accessible_proxy(connection.connection())
            .await
            .map_err(accessibility_error)?;
        let windows = application.get_children().await.map_err(accessibility_error)?;
        for window_ref in windows {
            if window_ref.is_null() {
                continue;
            }
            let window =
                window_ref.as_accessible_proxy(connection.connection()).await.map_err(accessibility_error)?;
            let states = window.get_state().await.map_err(accessibility_error)?;
            if !states.contains(State::Active) {
                continue;
            }

            let app_name = application.name().await.map_err(accessibility_error)?;
            let bus_name = application_ref.name_as_str().ok_or_else(|| {
                InspectError::AccessibilityUnavailable("AT-SPI returned an unnamed app.".into())
            })?;
            let process_id = bus
                .get_connection_unix_process_id(
                    BusName::try_from(bus_name.to_owned()).map_err(accessibility_error)?,
                )
                .await
                .map_err(accessibility_error)?;
            reject_protected_process(process_id)?;
            let mut count = 0;
            let root = read_element(connection.connection(), window_ref, 0, &mut count).await?;
            return Ok(Snapshot {
                app_name,
                bundle_id: None,
                process_id: i32::try_from(process_id).map_err(accessibility_error)?,
                root,
            });
        }
    }

    Err(InspectError::NoFrontmostApp)
}

fn read_element<'a>(
    connection: &'a atspi::zbus::Connection,
    object: atspi::ObjectRefOwned,
    depth: usize,
    count: &'a mut usize,
) -> Pin<Box<dyn Future<Output = Result<Element, InspectError>> + Send + 'a>> {
    Box::pin(async move {
        *count += 1;
        let proxy = object.as_accessible_proxy(connection).await.map_err(accessibility_error)?;
        let role = proxy.get_role_name().await.map_err(accessibility_error)?;
        let name = proxy.name().await.map_err(accessibility_error)?;
        let description = proxy.description().await.map_err(accessibility_error)?;
        let title = nonempty(name).or_else(|| nonempty(description));
        let frame = component_frame(connection, &proxy).await?;
        let value = text_value(connection, &proxy).await?;
        let child_refs = proxy.get_children().await.map_err(accessibility_error)?;
        let mut children = Vec::with_capacity(child_refs.len().min(64));
        for child in child_refs {
            if depth >= MAX_TREE_DEPTH || *count >= MAX_TREE_ELEMENTS {
                break;
            }
            if child.is_null() {
                continue;
            }
            children.push(read_element(connection, child, depth + 1, count).await?);
        }
        Ok(Element { role, title, value, frame, children })
    })
}

async fn component_frame(
    connection: &atspi::zbus::Connection,
    accessible: &AccessibleProxy<'_>,
) -> Result<Option<Frame>, InspectError> {
    let component = ComponentProxy::builder(connection)
        .destination(accessible.inner().destination().to_owned())
        .map_err(accessibility_error)?
        .path(accessible.inner().path().to_owned())
        .map_err(accessibility_error)?
        .build()
        .await
        .map_err(accessibility_error)?;
    match component.get_extents(CoordType::Screen).await {
        Ok((x, y, width, height)) if width > 0 && height > 0 => Ok(Some(Frame {
            x: f64::from(x),
            y: f64::from(y),
            width: f64::from(width),
            height: f64::from(height),
        })),
        Ok(_) => Ok(None),
        Err(error) if is_missing_interface(&error) => Ok(None),
        Err(error) => Err(accessibility_error(error)),
    }
}

async fn text_value(
    connection: &atspi::zbus::Connection,
    accessible: &AccessibleProxy<'_>,
) -> Result<Option<String>, InspectError> {
    let text = TextProxy::builder(connection)
        .destination(accessible.inner().destination().to_owned())
        .map_err(accessibility_error)?
        .path(accessible.inner().path().to_owned())
        .map_err(accessibility_error)?
        .build()
        .await
        .map_err(accessibility_error)?;
    let length = match text.character_count().await {
        Ok(length) => length.clamp(0, MAX_VALUE_CHARS),
        Err(error) if is_missing_interface(&error) => return Ok(None),
        Err(error) => return Err(accessibility_error(error)),
    };
    if length == 0 {
        return Ok(None);
    }
    let value = text.get_text(0, length).await.map_err(accessibility_error)?;
    Ok(nonempty(value))
}

fn nonempty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

fn is_missing_interface(error: &atspi::zbus::Error) -> bool {
    matches!(
        error,
        atspi::zbus::Error::MethodError(name, _, _)
            if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod"
                || name.as_str() == "org.freedesktop.DBus.Error.UnknownInterface"
    )
}

fn accessibility_error(error: impl std::fmt::Display) -> InspectError {
    let error = error.to_string();
    let guidance = if error.contains("AppArmor policy") {
        "AT-SPI access is blocked by an AppArmor policy; use the screen image for this app or an app package that permits accessibility access."
    } else {
        "Check that your desktop session has an active AT-SPI accessibility bus."
    };
    InspectError::AccessibilityUnavailable(format!("{error}. {guidance}"))
}

fn reject_protected_process(process_id: u32) -> Result<(), InspectError> {
    let process = Path::new("/proc").join(process_id.to_string());
    let executable = std::fs::read_link(process.join("exe")).map_err(accessibility_error)?;
    let command_line = std::fs::read(process.join("cmdline")).map_err(accessibility_error)?;
    let executable = executable.to_string_lossy().to_ascii_lowercase();
    let command_line = String::from_utf8_lossy(&command_line).to_ascii_lowercase();
    if protected_name(&executable) || protected_name(&command_line) {
        return Err(InspectError::ProtectedApplication);
    }
    Ok(())
}

fn protected_name(value: &str) -> bool {
    [
        "1password",
        "bitwarden",
        "keepassxc",
        "dashlane",
        "lastpass",
        "nordpass",
        "proton-pass",
        "proton_pass",
        "seahorse",
        "gnome-keyring",
        "kwallet",
    ]
    .iter()
    .any(|name| value.contains(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_known_linux_credential_app_process_names() {
        for name in [
            "/usr/bin/bitwarden",
            "/opt/1password/1password",
            "org.keepassxc.KeePassXC",
            "seahorse --new-window",
            "org.kde.kwalletmanager",
        ] {
            assert!(protected_name(name), "{name}");
        }
    }

    #[test]
    fn does_not_match_unrelated_process_names() {
        assert!(!protected_name("/usr/bin/firefox"));
        assert!(!protected_name("org.gnome.TextEditor"));
    }

    #[test]
    fn reports_apparmor_access_denials_without_suggesting_a_desktop_setting_fix() {
        let error = accessibility_error("An AppArmor policy prevents this sender from sending this message");
        let InspectError::AccessibilityUnavailable(message) = error else {
            panic!("expected accessibility error");
        };
        assert!(message.contains("blocked by an AppArmor policy"));
        assert!(message.contains("use the screen image"));
        assert!(!message.contains("active AT-SPI accessibility bus"));
    }
}
