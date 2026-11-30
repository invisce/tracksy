use std::ops::Deref;
use tracksy_lib::credentials::CredentialStore;

pub struct TestCredentials(CredentialStore);
impl TestCredentials {
    pub fn new() -> Self {
        Self(CredentialStore::with_service_name(format!("tracksy-test-{}", uuid::Uuid::new_v4())))
    }
}
impl Deref for TestCredentials {
    type Target = CredentialStore;
    fn deref(&self) -> &Self::Target { &self.0 }
}
impl Drop for TestCredentials {
    fn drop(&mut self) { let _ = self.0.clear_spotify_credentials(); }
}
