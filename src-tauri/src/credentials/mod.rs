use keyring::Entry;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use thiserror::Error;

const SERVICE_NAME: &str = "tracksy";
const KEY_CLIENT_ID: &str = "spotify.client_id";
const KEY_CLIENT_SECRET: &str = "spotify.client_secret";
const KEY_REFRESH_TOKEN: &str = "spotify.refresh_token";

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("Keyring error: {0}")]
    Keyring(String),
    #[error("Internal credential store error: {0}")]
    Internal(String),
}

/// Secure credential store wrapping Windows Credential Manager with an in-memory fallback.
#[derive(Debug, Clone)]
pub struct CredentialStore {
    service_name: String,
    memory_fallback: Arc<Mutex<HashMap<String, String>>>,
}

impl Default for CredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CredentialStore {
    pub fn new() -> Self {
        Self::with_service_name(SERVICE_NAME.to_string())
    }

    pub fn with_service_name(service_name: String) -> Self {
        Self {
            service_name,
            memory_fallback: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn set_entry(&self, key: &str, value: &str) -> Result<(), CredentialError> {
        if let Ok(mut mem) = self.memory_fallback.lock() {
            mem.insert(key.to_string(), value.to_string());
        }

        match Entry::new(&self.service_name, key) {
            Ok(entry) => {
                let _ = entry.set_password(value);
                Ok(())
            }
            Err(_) => Ok(()),
        }
    }

    fn get_entry(&self, key: &str) -> Result<Option<String>, CredentialError> {
        if let Ok(entry) = Entry::new(&self.service_name, key) {
            if let Ok(pwd) = entry.get_password() {
                if !pwd.is_empty() {
                    return Ok(Some(pwd));
                }
            }
        }

        if let Ok(mem) = self.memory_fallback.lock() {
            if let Some(val) = mem.get(key) {
                return Ok(Some(val.clone()));
            }
        }

        Ok(None)
    }

    fn delete_entry(&self, key: &str) -> Result<(), CredentialError> {
        if let Ok(mut mem) = self.memory_fallback.lock() {
            mem.remove(key);
        }

        if let Ok(entry) = Entry::new(&self.service_name, key) {
            let _ = entry.delete_credential();
        }

        Ok(())
    }

    /// Stores Spotify Client ID and Client Secret in Windows Credential Manager.
    pub fn save_spotify_credentials(&self, client_id: &str, client_secret: &str) -> Result<(), CredentialError> {
        self.set_entry(KEY_CLIENT_ID, client_id)?;
        self.set_entry(KEY_CLIENT_SECRET, client_secret)?;
        Ok(())
    }

    /// Retrieves Spotify Client ID and Client Secret.
    pub fn get_spotify_credentials(&self) -> Result<Option<(String, String)>, CredentialError> {
        let client_id = self.get_entry(KEY_CLIENT_ID)?;
        let client_secret = self.get_entry(KEY_CLIENT_SECRET)?;

        match (client_id, client_secret) {
            (Some(id), Some(secret)) => Ok(Some((id, secret))),
            _ => Ok(None),
        }
    }

    /// Stores the OAuth refresh token.
    pub fn save_refresh_token(&self, token: &str) -> Result<(), CredentialError> {
        self.set_entry(KEY_REFRESH_TOKEN, token)
    }

    /// Retrieves the OAuth refresh token.
    pub fn get_refresh_token(&self) -> Result<Option<String>, CredentialError> {
        self.get_entry(KEY_REFRESH_TOKEN)
    }

    /// Clears all Spotify credentials from store.
    pub fn clear_spotify_credentials(&self) -> Result<(), CredentialError> {
        self.delete_entry(KEY_CLIENT_ID)?;
        self.delete_entry(KEY_CLIENT_SECRET)?;
        self.delete_entry(KEY_REFRESH_TOKEN)?;
        Ok(())
    }
}
