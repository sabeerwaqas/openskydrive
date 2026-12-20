//! Platform-backed storage and retrieval for the OpenAI API key.

#[cfg(target_os = "macos")]
use anyhow::Context;
use osd_engine::realtime::ApiKey;

/// Loads the key from the environment, falling back to the platform's secure credential store.
///
/// # Errors
/// Returns an actionable error when no key is available or the credential store cannot be read.
pub fn load_api_key(service: &str, account: &str) -> anyhow::Result<ApiKey> {
    if let Ok(value) = std::env::var("OPENAI_API_KEY") {
        let key = ApiKey::new(&value);
        if !key.is_empty() {
            return Ok(key);
        }
    }

    #[cfg(target_os = "macos")]
    let value = load_macos(service, account)?;
    #[cfg(target_os = "linux")]
    let value = load_linux(service, account)?;

    let key = ApiKey::new(&value);
    if key.is_empty() {
        anyhow::bail!(
            "no OpenAI API key: set OPENAI_API_KEY or store one with `openskydrive credentials set` (service `{service}`, account `{account}`)"
        );
    }
    Ok(key)
}

#[cfg(target_os = "macos")]
fn load_macos(service: &str, account: &str) -> anyhow::Result<String> {
    let output = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .output()
        .context("could not run /usr/bin/security")?;
    if !output.status.success() {
        anyhow::bail!(
            "no OpenAI API key in the macOS keychain for service `{service}`, account `{account}`; set OPENAI_API_KEY or add the item with `security add-generic-password`"
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim_end().to_owned())
}

#[cfg(target_os = "linux")]
fn load_linux(service: &str, account: &str) -> anyhow::Result<String> {
    use keyring::{Entry, Error};

    let entry = Entry::new(service, account).map_err(|error| service_error(error, "open"))?;
    match entry.get_password() {
        Ok(value) => Ok(value),
        Err(Error::NoEntry) => anyhow::bail!(
            "no OpenAI API key in Secret Service for service `{service}`, account `{account}`; run `openskydrive credentials set` or set OPENAI_API_KEY"
        ),
        Err(error) => Err(service_error(error, "read")),
    }
}

/// Stores a key in the Linux desktop's Secret Service.
///
/// # Errors
/// Returns an actionable error when the Secret Service is missing, locked, or rejects the key.
#[cfg(target_os = "linux")]
pub fn store_api_key(service: &str, account: &str, value: &str) -> anyhow::Result<()> {
    use keyring::Entry;

    validate_store_value(value)?;
    Entry::new(service, account)
        .map_err(|error| service_error(error, "open"))?
        .set_password(value)
        .map_err(|error| service_error(error, "store"))
}

#[cfg(target_os = "linux")]
fn validate_store_value(value: &str) -> anyhow::Result<()> {
    if value.trim().is_empty() {
        anyhow::bail!("the API key cannot be empty");
    }
    Ok(())
}

/// Deletes a key from the Linux desktop's Secret Service.
///
/// # Errors
/// Returns an actionable error when the Secret Service is missing, locked, or has no matching key.
#[cfg(target_os = "linux")]
pub fn delete_api_key(service: &str, account: &str) -> anyhow::Result<()> {
    use keyring::{Entry, Error};

    let entry = Entry::new(service, account).map_err(|error| service_error(error, "open"))?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(Error::NoEntry) => anyhow::bail!(
            "no API key is stored in Secret Service for service `{service}`, account `{account}`"
        ),
        Err(error) => Err(service_error(error, "delete")),
    }
}

#[cfg(target_os = "linux")]
fn service_error(error: keyring::Error, operation: &str) -> anyhow::Error {
    match error {
        keyring::Error::NoDefaultStore | keyring::Error::NoStorageAccess(_) => anyhow::anyhow!(
            "could not {operation} the API key in Secret Service: {error}; install and unlock a Secret Service provider such as GNOME Keyring, then retry"
        ),
        error => anyhow::anyhow!("could not {operation} the API key in Secret Service: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_api_keys_are_not_accepted_for_secure_storage() {
        #[cfg(target_os = "linux")]
        for value in ["", " ", "\t\n"] {
            assert!(validate_store_value(value).is_err());
        }
    }
}
