//! Cosmetics page: skin upload, model choice and the client-mod installer.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use slint::{ComponentHandle, Image};
use vanta_core::accounts::SecretStore;
use vanta_core::download::{DownloadTask, Progress};
use vanta_core::instance::{Instance, LoaderKind};

use super::Ctrl;
use crate::cosmetics_api::{AccountSkin, CosmeticsClient, Profile};
use crate::{App, AppWindow};

const MAX_SKIN_BYTES: usize = 512 * 1024;
const MAX_MOD_BYTES: u64 = 16 * 1024 * 1024;

/// The Vanta mod ships its font and textures as mod resources, which Fabric
/// only exposes when Fabric API's resource loader is present. Without it the
/// `vanta:logo` glyph silently degrades to a missing-glyph box.
const FABRIC_API_PROJECT: &str = "P7dR8mSH";

#[derive(Default)]
pub struct CosmeticsState {
    pub token: Option<String>,
    pub uuid: Option<String>,
    pub skin: Option<Vec<u8>>,
    pub account: Option<Vec<u8>>,
    pub account_model: Option<String>,
}

pub fn bind(ctrl: &Ctrl, ui: &AppWindow) {
    let app = ui.global::<App>();

    app.on_cosmetics_refresh({
        let ctrl = ctrl.clone();
        move || refresh(&ctrl)
    });
    app.on_cosmetics_import({
        let ctrl = ctrl.clone();
        move || import(&ctrl)
    });
    app.on_cosmetics_use_account({
        let ctrl = ctrl.clone();
        move || use_account(&ctrl)
    });
    app.on_cosmetics_remove({
        let ctrl = ctrl.clone();
        move || remove(&ctrl)
    });
    app.on_cosmetics_set_model({
        let ctrl = ctrl.clone();
        move |model| set_model(&ctrl, model.to_string())
    });
}

fn client(ctrl: &Ctrl) -> CosmeticsClient {
    CosmeticsClient::new(
        ctrl.shared.launcher.client.clone(),
        ctrl.settings().cosmetics_base(),
    )
}

async fn active_account(ctrl: &Ctrl) -> Option<(String, String)> {
    let accounts = ctrl.shared.accounts.lock().await;
    accounts.active().map(|a| (a.uuid.clone(), a.name.clone()))
}

fn cached_account(ctrl: &Ctrl) -> Option<AccountSkin> {
    let state = ctrl.shared.cosmetics.lock().unwrap();
    state
        .account
        .clone()
        .zip(state.account_model.clone())
        .map(|(png, model)| AccountSkin { png, model })
}

fn token_key(uuid: &str) -> String {
    format!("vanta-cosmetics-{uuid}")
}

async fn token(ctrl: &Ctrl, api: &CosmeticsClient, uuid: &str, name: &str) -> Result<String> {
    if let Some(token) = ctrl.shared.cosmetics.lock().unwrap().token.clone() {
        return Ok(token);
    }
    let store = crate::keychain::Keychain;
    if let Some(token) = store.get(&token_key(uuid)) {
        ctrl.shared.cosmetics.lock().unwrap().token = Some(token.clone());
        return Ok(token);
    }
    let auth = api.device_auth(uuid, name).await?;
    let _ = store.set(&token_key(uuid), &auth.token);
    ctrl.shared.cosmetics.lock().unwrap().token = Some(auth.token.clone());
    Ok(auth.token)
}

fn forget_token(ctrl: &Ctrl) {
    let uuid = ctrl.shared.cosmetics.lock().unwrap().uuid.clone();
    if let Some(uuid) = uuid {
        crate::keychain::Keychain.delete(&token_key(&uuid));
    }
    let mut state = ctrl.shared.cosmetics.lock().unwrap();
    state.token = None;
}

fn refresh(ctrl: &Ctrl) {
    let ctrl = ctrl.clone();
    ctrl.clone().spawn(async move {
        if let Err(error) = sync(&ctrl).await {
            show_error(&ctrl, error);
        }
    });
}

async fn sync(ctrl: &Ctrl) -> Result<()> {
    let Some((uuid, name)) = active_account(ctrl).await else {
        ctrl.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_cosmetics_loading(false);
            app.set_cosmetics_status("Sign in to use cosmetics".into());
            app.set_cosmetics_account("".into());
            app.set_cosmetics_has_skin(false);
            app.set_cosmetics_api_skin(false);
            app.set_cosmetics_account_skin(false);
            app.set_cosmetics_account_shared(false);
            app.set_cosmetics_preview(Image::default());
        });
        return Ok(());
    };
    let label = name.clone();
    ctrl.with_ui(move |ui| {
        let app = ui.global::<App>();
        app.set_cosmetics_loading(true);
        app.set_cosmetics_error("".into());
        app.set_cosmetics_account(label.into());
    });
    {
        let mut state = ctrl.shared.cosmetics.lock().unwrap();
        if state.uuid.as_deref() != Some(uuid.as_str()) {
            state.token = None;
            state.account = None;
            state.account_model = None;
        }
        state.uuid = Some(uuid.clone());
    }

    let api = client(ctrl);
    let mut auth = token(ctrl, &api, &uuid, &name).await?;
    let mut profile = api.profile(&uuid).await?;
    if profile.is_none() {
        profile = Some(local_profile(&uuid, &name));
    }
    let mut model = profile
        .as_ref()
        .map(|p| p.model.clone())
        .unwrap_or_else(|| "classic".into());
    if let Err(error) = api.put_profile(profile.as_ref().unwrap(), &auth).await {
        if error.to_string().contains("token rejected") {
            forget_token(ctrl);
            auth = token(ctrl, &api, &uuid, &name).await?;
            profile.as_mut().unwrap().model = model.clone();
            api.put_profile(profile.as_ref().unwrap(), &auth).await?;
        } else {
            return Err(error);
        }
    }
    let fresh = api
        .profile(&uuid)
        .await?
        .unwrap_or_else(|| local_profile(&uuid, &name));
    model = fresh.model.clone();

    let api_skin = api.skin(&uuid).await?;
    let account = match tokio::time::timeout(Duration::from_secs(8), api.account_skin(&name)).await {
        Ok(Ok(skin)) => {
            let mut state = ctrl.shared.cosmetics.lock().unwrap();
            state.account = skin.as_ref().map(|s| s.png.clone());
            state.account_model = skin.as_ref().map(|s| s.model.clone());
            skin
        }
        Ok(Err(error)) => {
            tracing::debug!("account skin lookup failed: {error}");
            cached_account(ctrl)
        }
        Err(_) => {
            tracing::debug!("account skin lookup timed out");
            cached_account(ctrl)
        }
    };
    let account_skin = account.as_ref().map(|s| s.png.clone());
    let account_model = account.as_ref().map(|s| s.model.clone());
    let account_shared = match (&api_skin, &account_skin) {
        (Some(api_skin), Some(account_skin)) => Sha256::digest(api_skin) == Sha256::digest(account_skin),
        _ => false,
    };

    let display = api_skin.clone().or_else(|| account_skin.clone());
    let display_model = if api_skin.is_some() {
        model.clone()
    } else {
        account_model.clone().unwrap_or_else(|| model.clone())
    };
    if let Some(bytes) = &display {
        let cache = skin_cache(ctrl, &uuid);
        if let Some(dir) = cache.parent() {
            tokio::fs::create_dir_all(dir).await.ok();
        }
        tokio::fs::write(&cache, bytes).await.ok();
        sync_instances(ctrl, bytes, &display_model).await;
    } else {
        clear_instance_skins(ctrl).await;
    }

    let preview = display.as_deref().and_then(crate::cosmetics_preview::character);
    let status = if api_skin.is_some() {
        if account_shared {
            "Account skin"
        } else {
            "Custom skin"
        }
    } else if account_skin.is_some() {
        "Account skin"
    } else {
        "No skin uploaded yet"
    };
    let updated = fresh
        .skin
        .as_ref()
        .map(|s| short_date(&s.updated_at))
        .unwrap_or_default();
    let api_skin_present = api_skin.is_some();
    let account_skin_present = account_skin.is_some();
    {
        let mut state = ctrl.shared.cosmetics.lock().unwrap();
        state.skin = api_skin;
        state.token = Some(auth);
    }

    ctrl.with_ui(move |ui| {
        let app = ui.global::<App>();
        app.set_cosmetics_loading(false);
        app.set_cosmetics_busy(false);
        app.set_cosmetics_account(name.into());
        app.set_cosmetics_status(status.into());
        app.set_cosmetics_model(model.clone().into());
        app.set_cosmetics_model_index(if model == "slim" { 1 } else { 0 });
        app.set_cosmetics_updated(updated.into());
        app.set_cosmetics_has_skin(preview.is_some());
        app.set_cosmetics_api_skin(api_skin_present);
        app.set_cosmetics_account_skin(account_skin_present);
        app.set_cosmetics_account_shared(account_shared);
        app.set_cosmetics_preview(preview.map(Image::from_rgba8).unwrap_or_default());
        app.set_cosmetics_error("".into());
    });
    Ok(())
}

fn local_profile(uuid: &str, name: &str) -> Profile {
    Profile {
        uuid: uuid.to_owned(),
        username: name.to_owned(),
        client_version: Some(env!("CARGO_PKG_VERSION").into()),
        mc_version: Some("26.3".into()),
        loader: Some("fabric".into()),
        model: "classic".into(),
        badge: None,
        branding: None,
        verified: false,
        skin: None,
        updated_at: String::new(),
    }
}

fn import(ctrl: &Ctrl) {
    let ctrl = ctrl.clone();
    ctrl.clone().spawn(async move {
        let Some(file) = rfd::AsyncFileDialog::new()
            .add_filter("PNG skin", &["png"])
            .set_title("Choose a Minecraft skin")
            .pick_file()
            .await
        else {
            return;
        };
        let result = upload(&ctrl, file.path()).await;
        match result {
            Ok(()) => {
                ctrl.toast("Skin uploaded");
                refresh(&ctrl);
            }
            Err(error) => show_error(&ctrl, error),
        }
    });
}

async fn upload(ctrl: &Ctrl, path: &Path) -> Result<()> {
    let Some((uuid, name)) = active_account(ctrl).await else {
        bail!("sign in first");
    };
    let bytes = tokio::fs::read(path)
        .await
        .context("could not read the selected file")?;
    if bytes.len() > MAX_SKIN_BYTES {
        bail!("skin is larger than {} KiB", MAX_SKIN_BYTES / 1024);
    }
    let image = image::load_from_memory(&bytes).context("not a valid image")?;
    if image.width() != 64 || (image.height() != 64 && image.height() != 32) {
        bail!("skins must be 64x64 or 64x32 pixels");
    }
    ctrl.with_ui(|ui| {
        ui.global::<App>().set_cosmetics_busy(true);
        ui.global::<App>().set_cosmetics_error("".into());
    });
    let api = client(ctrl);
    let auth = token(ctrl, &api, &uuid, &name).await?;
    let model = ctrl
        .ui
        .upgrade()
        .map(|ui| ui.global::<App>().get_cosmetics_model().to_string())
        .filter(|m| m == "slim" || m == "classic")
        .unwrap_or_else(|| "classic".into());
    api.upload_skin(&uuid, &auth, &model, bytes).await?;
    Ok(())
}

fn use_account(ctrl: &Ctrl) {
    let ctrl = ctrl.clone();
    ctrl.clone().spawn(async move {
        let Some((uuid, name)) = active_account(&ctrl).await else {
            return;
        };
        ctrl.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_cosmetics_busy(true);
            app.set_cosmetics_error("".into());
        });
        let api = client(&ctrl);
        let result = async {
            let auth = token(&ctrl, &api, &uuid, &name).await?;
            let skin = api
                .account_skin(&name)
                .await?
                .context("this account has no Minecraft skin")?;
            api.upload_skin(&uuid, &auth, &skin.model, skin.png.clone())
                .await?;
            let mut state = ctrl.shared.cosmetics.lock().unwrap();
            state.account = Some(skin.png);
            state.account_model = Some(skin.model);
            Ok::<(), anyhow::Error>(())
        }
        .await;
        match result {
            Ok(()) => {
                ctrl.toast("Account skin applied");
                refresh(&ctrl);
            }
            Err(error) => show_error(&ctrl, error),
        }
    });
}

fn remove(ctrl: &Ctrl) {
    let ctrl = ctrl.clone();
    ctrl.clone().spawn(async move {
        let Some((uuid, name)) = active_account(&ctrl).await else {
            return;
        };
        ctrl.with_ui(|ui| ui.global::<App>().set_cosmetics_busy(true));
        let api = client(&ctrl);
        let result = async {
            let auth = token(&ctrl, &api, &uuid, &name).await?;
            api.delete_skin(&uuid, &auth).await
        }
        .await;
        match result {
            Ok(()) => {
                let cache = skin_cache(&ctrl, &uuid);
                tokio::fs::remove_file(cache).await.ok();
                clear_instance_skins(&ctrl).await;
                let has_account = ctrl.shared.cosmetics.lock().unwrap().account.is_some();
                ctrl.toast(if has_account {
                    "Reverted to account skin"
                } else {
                    "Skin removed"
                });
                refresh(&ctrl);
            }
            Err(error) => show_error(&ctrl, error),
        }
    });
}

fn set_model(ctrl: &Ctrl, model: String) {
    if model != "classic" && model != "slim" {
        return;
    }
    let label = model.clone();
    ctrl.with_ui(move |ui| ui.global::<App>().set_cosmetics_model(label.into()));
    let ctrl = ctrl.clone();
    ctrl.clone().spawn(async move {
        let Some((uuid, name)) = active_account(&ctrl).await else {
            return;
        };
        let api = client(&ctrl);
        let result = async {
            let auth = token(&ctrl, &api, &uuid, &name).await?;
            let mut profile = api
                .profile(&uuid)
                .await?
                .unwrap_or_else(|| local_profile(&uuid, &name));
            profile.model = model.clone();
            api.put_profile(&profile, &auth).await
        }
        .await;
        match result {
            Ok(()) => {
                let skin = ctrl.shared.cosmetics.lock().unwrap().skin.clone();
                if let Some(skin) = skin {
                    sync_instances(&ctrl, &skin, &model).await;
                }
                refresh(&ctrl);
            }
            Err(error) => show_error(&ctrl, error),
        }
    });
}

fn show_error(ctrl: &Ctrl, error: anyhow::Error) {
    let text = error.to_string();
    ctrl.with_ui(move |ui| {
        let app = ui.global::<App>();
        app.set_cosmetics_loading(false);
        app.set_cosmetics_busy(false);
        app.set_cosmetics_status("Not synced".into());
        app.set_cosmetics_error(text.into());
    });
}

fn skin_cache(ctrl: &Ctrl, uuid: &str) -> PathBuf {
    ctrl.shared
        .launcher
        .paths
        .cache_dir()
        .join("cosmetics")
        .join(format!("{uuid}.png"))
}

fn short_date(value: &str) -> String {
    value.split('T').next().unwrap_or(value).to_owned()
}

async fn sync_instances(ctrl: &Ctrl, skin: &[u8], model: &str) {
    let dir = ctrl.shared.launcher.paths.instances_dir();
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let id = entry.file_name().to_string_lossy().to_string();
        let Ok(inst) = ctrl.shared.launcher.instances.get(&id) else {
            continue;
        };
        if !matches!(inst.loader, LoaderKind::Fabric | LoaderKind::Quilt) {
            continue;
        }
        let config = ctrl
            .shared
            .launcher
            .instances
            .game_dir(&id)
            .join("config")
            .join("vanta");
        if tokio::fs::create_dir_all(&config).await.is_err() {
            continue;
        }
        tokio::fs::write(config.join("local-skin.png"), skin).await.ok();
        tokio::fs::write(config.join("local-skin.model"), model)
            .await
            .ok();
    }
}

async fn clear_instance_skins(ctrl: &Ctrl) {
    let dir = ctrl.shared.launcher.paths.instances_dir();
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let id = entry.file_name().to_string_lossy().to_string();
        let Ok(inst) = ctrl.shared.launcher.instances.get(&id) else {
            continue;
        };
        if !matches!(inst.loader, LoaderKind::Fabric | LoaderKind::Quilt) {
            continue;
        }
        let config = ctrl
            .shared
            .launcher
            .instances
            .game_dir(&id)
            .join("config")
            .join("vanta");
        tokio::fs::remove_file(config.join("local-skin.png")).await.ok();
        tokio::fs::remove_file(config.join("local-skin.model")).await.ok();
    }
}

/// Ensure the Fabric mod is present and current before a launch.
pub async fn ensure_mod(ctrl: &Ctrl, instance_id: &str) -> Result<()> {
    let settings = ctrl.settings();
    if !settings.cosmetics_mod {
        return Ok(());
    }
    let inst = ctrl.shared.launcher.instances.get(instance_id)?;
    if !matches!(inst.loader, LoaderKind::Fabric | LoaderKind::Quilt) {
        return Ok(());
    }
    let api = CosmeticsClient::new(ctrl.shared.launcher.client.clone(), settings.cosmetics_base());
    let Some(release) = api.mod_latest(&inst.game_version, "fabric").await? else {
        return Ok(());
    };
    let game_dir = ctrl.shared.launcher.instances.game_dir(instance_id);
    let mods = game_dir.join("mods");
    tokio::fs::create_dir_all(&mods).await.ok();
    let target = mods.join(&release.filename);
    let stamp = target.with_extension("jar.sha256");
    let current = target
        .metadata()
        .ok()
        .filter(|m| m.len() == release.size)
        .is_some()
        && tokio::fs::read_to_string(&stamp)
            .await
            .map(|hash| hash.trim() == release.sha256)
            .unwrap_or(false);
    if !current {
        let response = ctrl
            .shared
            .launcher
            .client
            .get(&release.url)
            .send()
            .await
            .context("could not download the Vanta mod")?;
        if !response.status().is_success() {
            bail!("mod download failed: HTTP {}", response.status());
        }
        let bytes = response.bytes().await.context("could not read the Vanta mod")?;
        if bytes.len() as u64 > MAX_MOD_BYTES {
            bail!("downloaded mod is unexpectedly large");
        }
        let digest = hex::encode(Sha256::digest(&bytes));
        if digest != release.sha256 {
            bail!("mod checksum mismatch");
        }
        let temp = target.with_extension("jar.part");
        tokio::fs::write(&temp, &bytes).await?;
        tokio::fs::rename(&temp, &target).await?;
        tokio::fs::write(&stamp, &release.sha256).await.ok();
    }
    remove_old_mods(&mods, &release.filename).await;
    if let Err(error) = ensure_fabric_api(ctrl, &inst, &mods).await {
        tracing::warn!(%error, "could not install Fabric API for the Vanta mod");
    }
    write_mod_config(&game_dir, &api).await;
    Ok(())
}

/// Install Fabric API next to the mod when the instance does not already have
/// it, so the mod's bundled font/textures are actually loaded.
async fn ensure_fabric_api(ctrl: &Ctrl, inst: &Instance, mods: &Path) -> Result<()> {
    if has_fabric_api(mods).await {
        return Ok(());
    }
    let version = ctrl
        .shared
        .modrinth
        .best_version(FABRIC_API_PROJECT, &["fabric"], &inst.game_version)
        .await
        .context("no Fabric API release is available for this game version")?;
    let file = version
        .primary_file()
        .context("the Fabric API release has no downloadable file")?;
    let target = mods.join(&file.filename);
    let launcher = &ctrl.shared.launcher;
    launcher
        .downloader
        .fetch(
            &DownloadTask::new(&file.url, &target)
                .sha1(Some(file.hashes.sha1.clone()))
                .size(Some(file.size)),
            &Progress::default(),
        )
        .await
        .context("could not download Fabric API")?;
    tracing::info!(version = %version.version_number, "installed Fabric API for the Vanta mod");
    Ok(())
}

async fn has_fabric_api(mods: &Path) -> bool {
    let Ok(mut entries) = tokio::fs::read_dir(mods).await else {
        return false;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        if is_fabric_api_jar(&entry.file_name().to_string_lossy()) {
            return true;
        }
    }
    false
}

fn is_fabric_api_jar(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    if !name.ends_with(".jar") || name.contains(".disabled") {
        return false;
    }
    name.contains("fabric-api")
        || name.contains("fabric_api")
        || name.contains("fabric api")
        || name.starts_with("qfapi")
}

async fn remove_old_mods(mods: &Path, keep: &str) {
    let Ok(mut entries) = tokio::fs::read_dir(mods).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("vanta-client-")
            && (name.ends_with(".jar") || name.ends_with(".jar.sha256"))
            && name != keep
            && name != format!("{keep}.sha256")
        {
            tokio::fs::remove_file(entry.path()).await.ok();
        }
    }
}

async fn write_mod_config(game_dir: &Path, api: &CosmeticsClient) {
    let dir = game_dir.join("config").join("vanta");
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return;
    }
    let path = dir.join("config.json");
    let mut value = tokio::fs::read(&path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    value["apiUrl"] = serde_json::json!(api.base());
    if value.get("enabled").is_none() {
        value["enabled"] = serde_json::json!(true);
    }
    if let Ok(json) = serde_json::to_vec_pretty(&value) {
        tokio::fs::write(path, json).await.ok();
    }
}

#[cfg(test)]
mod tests {
    use super::is_fabric_api_jar;

    #[test]
    fn detects_fabric_api_jars() {
        assert!(is_fabric_api_jar("fabric-api-0.168.0+26.3.jar"));
        assert!(is_fabric_api_jar("Fabric_API-0.92.0.jar"));
        assert!(is_fabric_api_jar("quilted-fabric-api-7.6.0.jar"));
        assert!(is_fabric_api_jar("qfapi-7.6.0_qsl-6.0.0.jar"));
        assert!(!is_fabric_api_jar("fabric-api-0.168.0+26.3.jar.disabled"));
        assert!(!is_fabric_api_jar("vanta-client-0.2.0+26.3.jar"));
        assert!(!is_fabric_api_jar("fabric-api-notes.txt"));
    }
}
