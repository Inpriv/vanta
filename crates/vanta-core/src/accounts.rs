//! Account list and session management.
//!
//! Only non-secret metadata (name, UUID, skin URL) is written to
//! `accounts.json`. Tokens go through a [`SecretStore`], which the app backs
//! with the operating system keychain.

use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::{AuthClient, AuthError, MinecraftSession, MsaTokens};
use crate::error::Result;
use crate::launch::LaunchAuth;

/// Storage for secrets. Implementations must never log values.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> std::result::Result<(), String>;
    fn delete(&self, key: &str);
}

/// In-memory store for tests.
#[derive(Default)]
pub struct MemoryStore(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> std::result::Result<(), String> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// Profile UUID without dashes.
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub skin_url: Option<String>,
    /// Ownership was verified against Minecraft Services at least once.
    #[serde(default)]
    pub verified: bool,
    pub added: DateTime<Utc>,
    /// Username-only account without Microsoft sign-in (singleplayer and
    /// offline-mode servers only).
    #[serde(default)]
    pub offline: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccountList {
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub accounts: Vec<Account>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Secrets {
    msa: MsaTokens,
    mc_token: String,
    mc_expires_at: DateTime<Utc>,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secrets(<redacted>)")
    }
}

/// How a launch will authenticate.
#[derive(Clone, Debug)]
pub enum SessionKind {
    Online,
    /// Token refresh failed (e.g. no network) but the account verified
    /// ownership before; the game runs without online features.
    Offline,
    /// Offline, username-only account (no Microsoft sign-in at all).
    Local,
}

/// When offline (username-only) accounts may be added and launched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OfflinePolicy {
    /// Never.
    #[default]
    Disabled,
    /// Only while a Microsoft account that owns Minecraft: Java Edition is
    /// signed in. Mojang's usage guidelines require launchers that use
    /// Microsoft sign-in to verify ownership before enabling gameplay, so
    /// this is what public builds use.
    RequireOwnedAccount,
    /// Always. Development builds only, so the launcher can be tested
    /// without a Microsoft client ID.
    Always,
}

pub struct AccountManager {
    file: PathBuf,
    secrets: Arc<dyn SecretStore>,
    auth: AuthClient,
    offline_policy: OfflinePolicy,
    pub list: AccountList,
}

/// UUID the vanilla game uses for an offline player name:
/// `UUID.nameUUIDFromBytes("OfflinePlayer:" + name)` (MD5, version 3).
pub fn offline_uuid(name: &str) -> String {
    use md5::{Digest, Md5};
    let mut b: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    hex::encode(b)
}

/// Minecraft usernames: 3–16 characters of letters, digits and underscores.
pub fn valid_username(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn secret_key(uuid: &str) -> String {
    format!("account:{uuid}")
}

impl AccountManager {
    pub fn load(file: PathBuf, secrets: Arc<dyn SecretStore>, auth: AuthClient) -> Self {
        let list = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            file,
            secrets,
            auth,
            offline_policy: OfflinePolicy::Disabled,
            list,
        }
    }

    pub fn set_offline_policy(&mut self, policy: OfflinePolicy) {
        self.offline_policy = policy;
    }

    pub fn offline_policy(&self) -> OfflinePolicy {
        self.offline_policy
    }

    /// Whether a Microsoft account that verified ownership of Minecraft:
    /// Java Edition is signed in (listed, with its tokens still stored).
    pub fn has_owned_account(&self) -> bool {
        self.list
            .accounts
            .iter()
            .any(|a| !a.offline && a.verified && self.load_secrets(&a.uuid).is_some())
    }

    /// Whether offline accounts can be added and launched right now.
    pub fn offline_available(&self) -> bool {
        self.check_offline().is_ok()
    }

    fn check_offline(&self) -> std::result::Result<(), AuthError> {
        match self.offline_policy {
            OfflinePolicy::Always => Ok(()),
            OfflinePolicy::RequireOwnedAccount if self.has_owned_account() => Ok(()),
            OfflinePolicy::RequireOwnedAccount => Err(AuthError::OfflineNeedsOwnedAccount),
            OfflinePolicy::Disabled => Err(AuthError::OfflineNotAllowed),
        }
    }

    /// Add an offline, username-only account.
    pub fn add_offline(&mut self, name: &str) -> Result<Account> {
        let name = name.trim();
        self.check_offline()?;
        if !valid_username(name) {
            return Err(AuthError::InvalidUsername.into());
        }
        let account = Account {
            uuid: offline_uuid(name),
            name: name.to_owned(),
            skin_url: None,
            verified: false,
            added: Utc::now(),
            offline: true,
        };
        self.list.accounts.retain(|a| a.uuid != account.uuid);
        self.list.accounts.push(account.clone());
        self.list.active = Some(account.uuid.clone());
        self.save()?;
        Ok(account)
    }

    pub fn auth(&self) -> &AuthClient {
        &self.auth
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = self.file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.list)?)?;
        std::fs::rename(&tmp, &self.file)?;
        Ok(())
    }

    pub fn active(&self) -> Option<&Account> {
        let id = self.list.active.as_ref()?;
        self.list.accounts.iter().find(|a| &a.uuid == id)
    }

    pub fn set_active(&mut self, uuid: &str) -> Result<()> {
        if self.list.accounts.iter().any(|a| a.uuid == uuid) {
            self.list.active = Some(uuid.to_owned());
            self.save()?;
        }
        Ok(())
    }

    /// Store a freshly signed-in account and make it active.
    pub fn add(&mut self, tokens: MsaTokens, session: MinecraftSession) -> Result<Account> {
        let account = Account {
            uuid: session.profile.id.clone(),
            name: session.profile.name.clone(),
            skin_url: session.profile.active_skin().map(|s| s.url.clone()),
            verified: true,
            added: Utc::now(),
            offline: false,
        };
        self.store_secrets(&account.uuid, &tokens, &session)?;
        self.list.accounts.retain(|a| a.uuid != account.uuid);
        self.list.accounts.push(account.clone());
        self.list.active = Some(account.uuid.clone());
        self.save()?;
        Ok(account)
    }

    pub fn remove(&mut self, uuid: &str) -> Result<()> {
        self.secrets.delete(&secret_key(uuid));
        self.list.accounts.retain(|a| a.uuid != uuid);
        if self.list.active.as_deref() == Some(uuid) {
            self.list.active = self.list.accounts.first().map(|a| a.uuid.clone());
        }
        self.save()
    }

    fn store_secrets(&self, uuid: &str, msa: &MsaTokens, session: &MinecraftSession) -> Result<()> {
        let secrets = Secrets {
            msa: msa.clone(),
            mc_token: session.access_token.clone(),
            mc_expires_at: session.expires_at,
        };
        self.secrets
            .set(&secret_key(uuid), &serde_json::to_string(&secrets)?)
            .map_err(|e| {
                crate::Error::Auth(AuthError::Unexpected {
                    service: "keychain",
                    detail: e,
                })
            })
    }

    fn load_secrets(&self, uuid: &str) -> Option<Secrets> {
        serde_json::from_str(&self.secrets.get(&secret_key(uuid))?).ok()
    }

    /// Credentials for launching with `uuid`, refreshing tokens if needed.
    pub async fn session(&mut self, uuid: &str) -> Result<(LaunchAuth, SessionKind)> {
        let account = self
            .list
            .accounts
            .iter()
            .find(|a| a.uuid == uuid)
            .cloned()
            .ok_or(AuthError::SessionExpired)?;
        if account.offline {
            self.check_offline()?;
            let launch = LaunchAuth {
                player_name: account.name.clone(),
                uuid: account.uuid.clone(),
                access_token: "0".into(),
                xuid: String::new(),
                user_type: "legacy".into(),
            };
            return Ok((launch, SessionKind::Local));
        }
        let secrets = self.load_secrets(uuid).ok_or(AuthError::SessionExpired)?;

        let launch = |token: String| LaunchAuth {
            player_name: account.name.clone(),
            uuid: account.uuid.clone(),
            access_token: token,
            xuid: String::new(),
            user_type: "msa".into(),
        };

        if secrets.mc_expires_at > Utc::now() + chrono::Duration::minutes(10) {
            return Ok((launch(secrets.mc_token), SessionKind::Online));
        }

        let refreshed = async {
            let msa = self.auth.refresh(&secrets.msa.refresh_token).await?;
            let session = self.auth.login_minecraft(&msa.access_token).await?;
            Ok::<_, AuthError>((msa, session))
        }
        .await;

        match refreshed {
            Ok((msa, session)) => {
                self.store_secrets(uuid, &msa, &session)?;
                if let Some(a) = self.list.accounts.iter_mut().find(|a| a.uuid == uuid) {
                    a.name = session.profile.name.clone();
                    a.skin_url = session.profile.active_skin().map(|s| s.url.clone());
                    a.verified = true;
                }
                self.save()?;
                Ok((launch(session.access_token), SessionKind::Online))
            }
            Err(AuthError::Network(e)) if account.verified => {
                tracing::warn!(error = %e, "token refresh failed, launching offline");
                Ok((launch("0".into()), SessionKind::Offline))
            }
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::Profile;

    fn session(id: &str, expires_in_minutes: i64) -> MinecraftSession {
        MinecraftSession {
            access_token: format!("mc-{id}"),
            expires_at: Utc::now() + chrono::Duration::minutes(expires_in_minutes),
            profile: Profile {
                id: id.into(),
                name: format!("player-{id}"),
                skins: vec![],
            },
            xuid: String::new(),
        }
    }

    fn tokens() -> MsaTokens {
        MsaTokens {
            access_token: "a".into(),
            refresh_token: "r".into(),
            expires_at: Utc::now(),
        }
    }

    #[test]
    fn offline_uuid_matches_vanilla() {
        // java.util.UUID.nameUUIDFromBytes("OfflinePlayer:Notch")
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
        assert!(valid_username("Steve_01"));
        assert!(!valid_username("no"));
        assert!(!valid_username("has space"));
    }

    fn manager(dir: &tempfile::TempDir, store: Arc<MemoryStore>) -> AccountManager {
        let auth = AuthClient::new(crate::http::client(), "");
        AccountManager::load(dir.path().join("accounts.json"), store, auth)
    }

    fn is(err: crate::Error, expected: fn(&AuthError) -> bool) -> bool {
        matches!(err, crate::Error::Auth(ref e) if expected(e))
    }

    #[tokio::test]
    async fn offline_uuid_is_stable_across_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(MemoryStore::default());
        let mut m = manager(&dir, store.clone());
        m.set_offline_policy(OfflinePolicy::Always);
        let first = m.add_offline("Saloyek").unwrap();
        // Adding the same name again keeps one account with the same UUID.
        let again = m.add_offline("Saloyek").unwrap();
        assert_eq!(first.uuid, again.uuid);
        assert_eq!(m.list.accounts.len(), 1);
        // A "restart": load from disk and launch.
        let mut reloaded = manager(&dir, store);
        reloaded.set_offline_policy(OfflinePolicy::Always);
        let (launch, _) = reloaded.session(&first.uuid).await.unwrap();
        assert_eq!(launch.uuid, offline_uuid("Saloyek"));
        assert_eq!(launch.player_name, "Saloyek");
    }

    #[tokio::test]
    async fn offline_accounts_are_off_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = manager(&dir, Arc::new(MemoryStore::default()));
        assert_eq!(m.offline_policy(), OfflinePolicy::Disabled);
        assert!(!m.offline_available());
        let err = m.add_offline("Tester").unwrap_err();
        assert!(is(err, |e| matches!(e, AuthError::OfflineNotAllowed)));
    }

    #[tokio::test]
    async fn offline_needs_a_signed_in_owner() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(MemoryStore::default());
        let mut m = manager(&dir, store.clone());
        m.set_offline_policy(OfflinePolicy::RequireOwnedAccount);

        // No Microsoft account yet: offline play is unavailable.
        assert!(!m.offline_available());
        let err = m.add_offline("Tester").unwrap_err();
        assert!(is(err, |e| matches!(e, AuthError::OfflineNeedsOwnedAccount)));

        // Signing in with an account that owns the game unlocks it.
        m.add(tokens(), session("owner", 60)).unwrap();
        assert!(m.offline_available());
        let acc = m.add_offline("Tester").unwrap();
        let (launch, kind) = m.session(&acc.uuid).await.unwrap();
        assert_eq!(launch.player_name, "Tester");
        assert_eq!(launch.access_token, "0");
        assert!(matches!(kind, SessionKind::Local));

        // Signing the owner out locks offline accounts again, but keeps them
        // so they work after the next sign-in.
        m.remove("owner").unwrap();
        assert!(!m.offline_available());
        let err = m.session(&acc.uuid).await.unwrap_err();
        assert!(is(err, |e| matches!(e, AuthError::OfflineNeedsOwnedAccount)));
        assert!(m.list.accounts.iter().any(|a| a.uuid == acc.uuid));

        m.add(tokens(), session("owner", 60)).unwrap();
        assert!(m.session(&acc.uuid).await.is_ok());
    }

    #[tokio::test]
    async fn owner_without_stored_tokens_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(MemoryStore::default());
        let mut m = manager(&dir, store.clone());
        m.set_offline_policy(OfflinePolicy::RequireOwnedAccount);
        m.add(tokens(), session("owner", 60)).unwrap();
        assert!(m.has_owned_account());
        // The keychain entry is gone (wiped, or the file was copied from
        // another machine): the account no longer counts as signed in.
        store.delete("account:owner");
        assert!(!m.has_owned_account());
        assert!(!m.offline_available());
    }

    #[tokio::test]
    async fn offline_accounts_do_not_unlock_offline_play() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(MemoryStore::default());
        let mut m = manager(&dir, store.clone());
        m.set_offline_policy(OfflinePolicy::Always);
        m.add_offline("Tester").unwrap();
        m.set_offline_policy(OfflinePolicy::RequireOwnedAccount);
        assert!(!m.has_owned_account());
        assert!(!m.offline_available());
    }

    #[tokio::test]
    async fn add_switch_remove() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(MemoryStore::default());
        let file = dir.path().join("accounts.json");
        let auth = AuthClient::new(crate::http::client(), "cid");
        let mut m = AccountManager::load(file.clone(), store.clone(), auth.clone());
        m.add(tokens(), session("a", 60)).unwrap();
        m.add(tokens(), session("b", 60)).unwrap();
        assert_eq!(m.active().unwrap().uuid, "b");
        m.set_active("a").unwrap();

        // Tokens never touch the account file.
        let on_disk = std::fs::read_to_string(&file).unwrap();
        assert!(!on_disk.contains("mc-a"));
        assert!(!on_disk.contains("\"r\""));

        let reloaded = AccountManager::load(file, store.clone(), auth);
        assert_eq!(reloaded.active().unwrap().uuid, "a");

        let (launch, kind) = m.session("a").await.unwrap();
        assert_eq!(launch.access_token, "mc-a");
        assert!(matches!(kind, SessionKind::Online));

        m.remove("a").unwrap();
        assert_eq!(m.active().unwrap().uuid, "b");
        assert!(store.get("account:a").is_none());
    }
}
