//! Launches installed applications and web addresses through Linux desktop services.

use anyhow::{Context, bail};
use osd_command::web_address;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
struct DesktopApp {
    id: String,
    name: String,
    path: PathBuf,
}

/// Starts one installed application selected by exact display name or desktop-file ID.
///
/// The application is started by GIO from its desktop entry. Its `Exec` field is never
/// interpreted by a shell in OpenSkyDrive.
///
/// # Errors
/// Returns an error when the requested application is missing or ambiguous, the desktop
/// directories cannot be read, or GIO cannot launch the entry.
pub fn launch_by_name(requested: &str) -> anyhow::Result<String> {
    let requested = requested.trim();
    if requested.is_empty()
        || requested.chars().any(|character| character.is_control() || matches!(character, '/' | '\\'))
    {
        bail!("provide an application name or desktop-file ID, not a path");
    }

    let apps = installed_apps(&data_directories())?;
    let normalized = requested.to_lowercase();
    let id_matches: Vec<_> = apps
        .iter()
        .filter(|app| {
            app.id.to_lowercase() == normalized
                || app.id.strip_suffix(".desktop").is_some_and(|id| id.to_lowercase() == normalized)
        })
        .collect();
    let matches = if id_matches.is_empty() {
        apps.iter().filter(|app| app.name.to_lowercase() == normalized).collect()
    } else {
        id_matches
    };

    let app = match matches.as_slice() {
        [] => bail!("no installed application matches `{requested}`"),
        [app] => *app,
        matches => {
            let choices =
                matches.iter().map(|app| format!("{} ({})", app.name, app.id)).collect::<Vec<_>>().join(", ");
            bail!("`{requested}` matches multiple applications: {choices}; use a desktop-file ID")
        }
    };

    let output = Command::new("gio")
        .arg("launch")
        .arg(&app.path)
        .output()
        .context("could not run `gio`; install GLib's GIO command-line tools")?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        bail!("GIO could not launch `{}`: {}", app.id, detail.trim());
    }
    Ok(app.name.clone())
}

/// Opens a validated web address in the user's default browser.
///
/// # Errors
/// Returns an error when the address is not a plain HTTP(S) URL or GIO cannot open it.
pub fn open_address(address: &str) -> anyhow::Result<String> {
    let address =
        web_address::web_address(address).context("only safe HTTP or HTTPS addresses can be opened")?;
    let output = Command::new("gio")
        .args(["open", &address])
        .output()
        .context("could not run `gio`; install GLib's GIO command-line tools")?;
    let display_address = web_address::loggable_address(&address);
    if !output.status.success() {
        bail!("GIO could not open {display_address} (status {}).", output.status);
    }
    Ok(format!("Asked the default browser to open {display_address}."))
}

fn data_directories() -> Vec<PathBuf> {
    let home_data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from).map(|home| home.join(".local/share")));
    let system_data = std::env::var_os("XDG_DATA_DIRS")
        .map(|value| std::env::split_paths(&value).filter(|path| path.is_absolute()).collect::<Vec<_>>())
        .filter(|paths| !paths.is_empty())
        .unwrap_or_else(|| [PathBuf::from("/usr/local/share"), PathBuf::from("/usr/share")].into());

    home_data.into_iter().chain(system_data).map(|path| path.join("applications")).collect()
}

fn installed_apps(directories: &[PathBuf]) -> anyhow::Result<Vec<DesktopApp>> {
    let mut apps = Vec::new();
    let mut seen_ids = HashSet::new();
    for directory in directories {
        if !directory.try_exists().with_context(|| format!("could not access {}", directory.display()))? {
            continue;
        }
        let mut files = Vec::new();
        collect_desktop_files(directory, &mut files)?;
        files.sort();
        for path in files {
            let id = desktop_id(directory, &path)?;
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            let content = std::fs::read_to_string(&path)
                .with_context(|| format!("could not read desktop entry {}", path.display()))?;
            if let Some(name) = parse_desktop_name(&content) {
                apps.push(DesktopApp { id, name, path });
            }
        }
    }
    Ok(apps)
}

fn collect_desktop_files(directory: &Path, files: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    let entries =
        std::fs::read_dir(directory).with_context(|| format!("could not read {}", directory.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("could not enumerate {}", directory.display()))?;
        let file_type =
            entry.file_type().with_context(|| format!("could not inspect {}", entry.path().display()))?;
        if file_type.is_dir() {
            collect_desktop_files(&entry.path(), files)?;
        } else if file_type.is_file()
            && entry.path().extension().is_some_and(|extension| extension == "desktop")
        {
            files.push(entry.path());
        }
    }
    Ok(())
}

fn desktop_id(directory: &Path, path: &Path) -> anyhow::Result<String> {
    let relative = path
        .strip_prefix(directory)
        .with_context(|| format!("desktop entry {} is outside {}", path.display(), directory.display()))?;
    Ok(relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("-"))
}

fn parse_desktop_name(content: &str) -> Option<String> {
    let mut in_desktop_entry = false;
    let mut name = None;
    let mut entry_type = None;
    let mut hidden = false;
    for line in content.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            if in_desktop_entry {
                break;
            }
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key {
                "Name" => name = decode_desktop_string(value),
                "Type" => entry_type = Some(value),
                "NoDisplay" | "Hidden" if value == "true" => hidden = true,
                _ => {}
            }
        }
    }
    if entry_type == Some("Application") && !hidden {
        name.filter(|name| !name.trim().is_empty())
    } else {
        None
    }
}

fn decode_desktop_string(value: &str) -> Option<String> {
    let mut decoded = String::with_capacity(value.len());
    let mut escaped = false;
    for character in value.chars() {
        if escaped {
            decoded.push(match character {
                's' => ' ',
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '\\' => '\\',
                _ => return None,
            });
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else {
            decoded.push(character);
        }
    }
    (!escaped).then_some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_visible_application_entries() {
        assert_eq!(
            parse_desktop_name("[Desktop Entry]\nType=Application\nName=Text\\sEditor\n"),
            Some("Text Editor".to_owned())
        );
        assert_eq!(parse_desktop_name("[Desktop Entry]\nType=Link\nName=Website\n"), None);
        assert_eq!(
            parse_desktop_name("[Desktop Entry]\nType=Application\nNoDisplay=true\nName=Hidden\n"),
            None
        );
    }

    #[test]
    fn malformed_string_escapes_are_not_used_as_names() {
        assert_eq!(parse_desktop_name("[Desktop Entry]\nType=Application\nName=Bad\\qName\n"), None);
    }

    #[test]
    fn nested_desktop_entry_names_follow_xdg_id_rules() {
        assert_eq!(
            desktop_id(
                Path::new("/usr/share/applications"),
                Path::new("/usr/share/applications/org/example/editor.desktop")
            )
            .expect("desktop entry is below the application directory"),
            "org-example-editor.desktop"
        );
    }

    #[test]
    fn refuses_paths_and_empty_application_names() {
        assert!(launch_by_name("").is_err());
        assert!(launch_by_name("../somewhere").is_err());
        assert!(launch_by_name("/usr/bin/true").is_err());
    }

    #[test]
    fn refuses_non_web_schemes_before_invoking_gio() {
        for address in ["file:///etc/passwd", "javascript:alert(1)", "https://user@example.com"] {
            assert!(open_address(address).is_err());
        }
    }
}
