//! Client for the Vanta cosmetics API.

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use serde::{Deserialize, Serialize};

pub const DEFAULT_URL: &str = "https://api.getvanta.xyz";

#[derive(Clone, Debug)]
pub struct AccountSkin {
    pub png: Vec<u8>,
    pub model: String,
}

#[derive(Deserialize)]
struct MojangLookup {
    id: String,
}

#[derive(Deserialize)]
struct MojangProfile {
    properties: Vec<MojangProperty>,
}

#[derive(Deserialize)]
struct MojangProperty {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct TexturePayload {
    textures: TextureMap,
}

#[derive(Deserialize)]
struct TextureMap {
    #[serde(rename = "SKIN")]
    skin: Option<SkinTexture>,
}

#[derive(Deserialize)]
struct SkinTexture {
    url: String,
    #[serde(default)]
    metadata: Option<SkinMetadata>,
}

#[derive(Deserialize)]
struct SkinMetadata {
    #[serde(default)]
    model: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub struct SkinInfo {
    pub url: String,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub model: String,
    pub updated_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub uuid: String,
    pub username: String,
    #[serde(default)]
    pub client_version: Option<String>,
    #[serde(default)]
    pub mc_version: Option<String>,
    #[serde(default)]
    pub loader: Option<String>,
    pub model: String,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub branding: Option<String>,
    pub verified: bool,
    #[serde(default)]
    pub skin: Option<SkinInfo>,
    pub updated_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub struct ModRelease {
    pub version: String,
    pub mc_version: String,
    pub loader: String,
    pub filename: String,
    pub sha256: String,
    pub size: u64,
    pub url: String,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
pub struct AuthToken {
    pub token: String,
    pub uuid: String,
    #[serde(default)]
    pub verified: bool,
}

#[derive(Serialize)]
struct DeviceAuth<'a> {
    uuid: &'a str,
    username: &'a str,
}

#[derive(Serialize)]
struct ProfileUpdate<'a> {
    username: &'a str,
    client_version: &'a str,
    mc_version: &'a str,
    loader: &'a str,
    model: &'a str,
    badge: Option<&'a str>,
    branding: Option<&'a str>,
}

pub struct CosmeticsClient {
    http: reqwest::Client,
    base: String,
}

impl CosmeticsClient {
    pub fn new(http: reqwest::Client, base: String) -> Self {
        let mut base = base.trim().trim_end_matches('/').to_owned();
        if base.is_empty() {
            base = DEFAULT_URL.to_owned();
        }
        Self { http, base }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    pub async fn device_auth(&self, uuid: &str, username: &str) -> Result<AuthToken> {
        let res = self
            .http
            .post(self.url("/api/v1/auth/device"))
            .json(&DeviceAuth { uuid, username })
            .send()
            .await?;
        if !res.status().is_success() {
            bail!("device auth failed: HTTP {}", res.status());
        }
        Ok(res.json().await?)
    }

    pub async fn profile(&self, uuid: &str) -> Result<Option<Profile>> {
        let res = self
            .http
            .get(self.url(&format!("/api/v1/profile/{uuid}")))
            .send()
            .await?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            bail!("profile request failed: HTTP {}", res.status());
        }
        Ok(Some(res.json().await?))
    }

    pub async fn put_profile(&self, profile: &Profile, token: &str) -> Result<()> {
        let res = self
            .http
            .put(self.url(&format!("/api/v1/profile/{}", profile.uuid)))
            .bearer_auth(token)
            .json(&ProfileUpdate {
                username: &profile.username,
                client_version: env!("CARGO_PKG_VERSION"),
                mc_version: "26.3",
                loader: "fabric",
                model: &profile.model,
                badge: profile.badge.as_deref(),
                branding: profile.branding.as_deref(),
            })
            .send()
            .await?;
        if res.status() == reqwest::StatusCode::UNAUTHORIZED || res.status() == reqwest::StatusCode::FORBIDDEN
        {
            bail!("token rejected");
        }
        if !res.status().is_success() {
            bail!("profile update failed: HTTP {}", res.status());
        }
        Ok(())
    }

    pub async fn upload_skin(&self, uuid: &str, token: &str, model: &str, png: Vec<u8>) -> Result<()> {
        let part = reqwest::multipart::Part::bytes(png)
            .file_name("skin.png")
            .mime_str("image/png")?;
        let form = reqwest::multipart::Form::new()
            .text("uuid", uuid.to_owned())
            .text("model", model.to_owned())
            .part("file", part);
        let res = self
            .http
            .post(self.url("/api/v1/skins/upload"))
            .bearer_auth(token)
            .multipart(form)
            .send()
            .await?;
        if !res.status().is_success() {
            let status = res.status();
            let detail = res.text().await.unwrap_or_default();
            bail!("skin upload failed: HTTP {status} {detail}");
        }
        Ok(())
    }

    pub async fn delete_skin(&self, uuid: &str, token: &str) -> Result<()> {
        let res = self
            .http
            .delete(self.url(&format!("/api/v1/skins/{uuid}")))
            .bearer_auth(token)
            .send()
            .await?;
        if !res.status().is_success() {
            bail!("skin removal failed: HTTP {}", res.status());
        }
        Ok(())
    }

    pub async fn skin(&self, uuid: &str) -> Result<Option<Vec<u8>>> {
        let res = self
            .http
            .get(self.url(&format!("/api/v1/skins/{uuid}")))
            .send()
            .await?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            bail!("skin download failed: HTTP {}", res.status());
        }
        let bytes = res.bytes().await?.to_vec();
        if bytes.len() > 2 * 1024 * 1024 {
            bail!("skin download is unexpectedly large");
        }
        Ok(Some(bytes))
    }

    /// Resolve the current skin of a Minecraft account by username.
    ///
    /// This only uses public Mojang endpoints, so it also works for offline
    /// profiles that use the name of a real account.
    pub async fn account_skin(&self, username: &str) -> Result<Option<AccountSkin>> {
        let username = username.trim();
        if username.is_empty() {
            return Ok(None);
        }
        let lookup = self
            .http
            .get(format!(
                "https://api.mojang.com/users/profiles/minecraft/{username}"
            ))
            .send()
            .await?;
        if matches!(
            lookup.status(),
            reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::NO_CONTENT
        ) {
            return Ok(None);
        }
        if !lookup.status().is_success() {
            bail!("Minecraft profile lookup failed: HTTP {}", lookup.status());
        }
        let lookup: MojangLookup = lookup.json().await.context("invalid Minecraft profile lookup")?;

        let profile = self
            .http
            .get(format!(
                "https://sessionserver.mojang.com/session/minecraft/profile/{}",
                lookup.id
            ))
            .send()
            .await?;
        if matches!(
            profile.status(),
            reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::NO_CONTENT
        ) {
            return Ok(None);
        }
        if !profile.status().is_success() {
            bail!("Minecraft skin lookup failed: HTTP {}", profile.status());
        }
        let profile: MojangProfile = profile.json().await.context("invalid Minecraft skin lookup")?;
        let Some(textures) = profile.properties.iter().find(|p| p.name == "textures") else {
            return Ok(None);
        };
        let payload = decode_textures(&textures.value)?;
        let Some(skin) = payload.textures.skin else {
            return Ok(None);
        };
        let url = skin.url.replacen("http://", "https://", 1);
        let res = self.http.get(&url).send().await?;
        if !res.status().is_success() {
            bail!("skin download failed: HTTP {}", res.status());
        }
        let bytes = res.bytes().await?;
        if bytes.len() > 2 * 1024 * 1024 {
            bail!("skin download is unexpectedly large");
        }
        let image = image::load_from_memory(&bytes).context("invalid skin image")?;
        if image.width() != 64 || (image.height() != 64 && image.height() != 32) {
            bail!("skin has unexpected dimensions");
        }
        let model = skin
            .metadata
            .and_then(|m| m.model)
            .map(|m| if m == "slim" { "slim" } else { "classic" })
            .unwrap_or("classic");
        Ok(Some(AccountSkin {
            png: bytes.to_vec(),
            model: model.to_owned(),
        }))
    }

    pub async fn mod_latest(&self, mc: &str, loader: &str) -> Result<Option<ModRelease>> {
        let res = self
            .http
            .get(self.url(&format!("/api/v1/mod/latest?mc={mc}&loader={loader}")))
            .send()
            .await?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            bail!("mod lookup failed: HTTP {}", res.status());
        }
        Ok(Some(res.json().await.context("invalid mod response")?))
    }
}

fn decode_textures(value: &str) -> Result<TexturePayload> {
    let value = value.trim();
    let raw = base64::engine::general_purpose::STANDARD
        .decode(value)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(value))
        .context("invalid skin textures property")?;
    serde_json::from_slice(&raw).context("invalid skin textures data")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_skin_textures() {
        let json = r#"{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc","metadata":{"model":"slim"}}}}"#;
        let encoded = base64::engine::general_purpose::STANDARD.encode(json);
        let skin = decode_textures(&encoded).unwrap().textures.skin.unwrap();
        assert_eq!(skin.url, "http://textures.minecraft.net/texture/abc");
        assert_eq!(skin.metadata.unwrap().model.as_deref(), Some("slim"));
    }

    #[test]
    fn rejects_broken_textures() {
        assert!(decode_textures("not base64!").is_err());
        let encoded = base64::engine::general_purpose::STANDARD.encode("{}");
        assert!(decode_textures(&encoded).is_err());
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn fetches_a_real_account_skin() {
        let api = CosmeticsClient::new(vanta_core::http::client(), DEFAULT_URL.to_owned());
        let skin = api.account_skin("saloyek").await.expect("lookup").expect("skin");
        assert_eq!(&skin.png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(skin.model == "classic" || skin.model == "slim");
    }
}
