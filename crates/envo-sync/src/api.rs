use reqwest::{multipart, Client, Response};

use crate::error::{Result, SyncError};
use crate::models::{
    AuthLoginRequestDto, AuthLoginResponseDto, AuthRecoverRequestDto, AuthRecoverResponseDto,
    DeviceDto, ItemDto, ItemRevisionDto, ItemUpsertMetaDto, ProjectDto, ProjectUpsertRequestDto,
    ServerErrorEnvelope, SyncChangesResponseDto, VaultInitRequestDto, VaultInitResponseDto,
    VaultPasswordUpdateRequestDto, VaultStatusDto,
};

#[derive(Clone)]
pub struct ApiClient {
    base_url: String,
    http: Client,
}

impl ApiClient {
    pub fn new(base_url: &str) -> Self {
        let trimmed = base_url.trim().trim_end_matches('/').to_string();
        Self {
            base_url: trimmed,
            http: Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("reqwest client"),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    pub async fn get_vault_status(&self) -> Result<VaultStatusDto> {
        let resp = self.http.get(self.url("/api/v1/vault/status")).send().await?;
        parse_json_response(resp).await
    }

    pub async fn init_vault(
        &self,
        setup_token: &str,
        req: &VaultInitRequestDto,
    ) -> Result<VaultInitResponseDto> {
        let resp = self
            .http
            .post(self.url("/api/v1/vault/init"))
            .header("X-Setup-Token", setup_token)
            .json(req)
            .send()
            .await?;
        parse_json_response(resp).await
    }

    pub async fn login(&self, req: &AuthLoginRequestDto) -> Result<AuthLoginResponseDto> {
        let resp = self
            .http
            .post(self.url("/api/v1/auth/login"))
            .json(req)
            .send()
            .await?;
        parse_json_response(resp).await
    }

    pub async fn recover(&self, req: &AuthRecoverRequestDto) -> Result<AuthRecoverResponseDto> {
        let resp = self
            .http
            .post(self.url("/api/v1/auth/recover"))
            .json(req)
            .send()
            .await?;
        parse_json_response(resp).await
    }

    pub async fn update_password(
        &self,
        token: &str,
        req: &VaultPasswordUpdateRequestDto,
    ) -> Result<()> {
        let resp = self
            .http
            .put(self.url("/api/v1/vault/password"))
            .bearer_auth(token)
            .json(req)
            .send()
            .await?;
        let _: serde_json::Value = parse_json_response(resp).await?;
        Ok(())
    }

    pub async fn list_devices(&self, token: &str) -> Result<Vec<DeviceDto>> {
        #[derive(serde::Deserialize)]
        struct Wrap {
            devices: Vec<DeviceDto>,
        }
        let resp = self
            .http
            .get(self.url("/api/v1/devices"))
            .bearer_auth(token)
            .send()
            .await?;
        let w: Wrap = parse_json_response(resp).await?;
        Ok(w.devices)
    }

    pub async fn revoke_device(&self, token: &str, device_id: &str) -> Result<()> {
        let resp = self
            .http
            .post(self.url(&format!("/api/v1/devices/{device_id}/revoke")))
            .bearer_auth(token)
            .send()
            .await?;
        let _: serde_json::Value = parse_json_response(resp).await?;
        Ok(())
    }

    pub async fn list_projects(&self, token: &str) -> Result<Vec<ProjectDto>> {
        #[derive(serde::Deserialize)]
        struct Wrap {
            projects: Vec<ProjectDto>,
        }
        let resp = self
            .http
            .get(self.url("/api/v1/projects"))
            .bearer_auth(token)
            .send()
            .await?;
        let w: Wrap = parse_json_response(resp).await?;
        Ok(w.projects)
    }

    pub async fn upsert_project(
        &self,
        token: &str,
        project_id: &str,
        req: &ProjectUpsertRequestDto,
    ) -> Result<ProjectDto> {
        let resp = self
            .http
            .put(self.url(&format!("/api/v1/projects/{project_id}")))
            .bearer_auth(token)
            .json(req)
            .send()
            .await?;
        parse_json_response(resp).await
    }

    pub async fn delete_project(&self, token: &str, project_id: &str) -> Result<()> {
        let resp = self
            .http
            .delete(self.url(&format!("/api/v1/projects/{project_id}")))
            .bearer_auth(token)
            .send()
            .await?;
        let _: serde_json::Value = parse_json_response(resp).await?;
        Ok(())
    }

    pub async fn list_items(&self, token: &str, project_id: Option<&str>) -> Result<Vec<ItemDto>> {
        #[derive(serde::Deserialize)]
        struct Wrap {
            items: Vec<ItemDto>,
        }
        let mut req = self.http.get(self.url("/api/v1/items")).bearer_auth(token);
        if let Some(pid) = project_id {
            req = req.query(&[("project_id", pid)]);
        }
        let resp = req.send().await?;
        let w: Wrap = parse_json_response(resp).await?;
        Ok(w.items)
    }

    pub async fn put_item(
        &self,
        token: &str,
        item_id: &str,
        meta: &ItemUpsertMetaDto,
        ciphertext_blob: Vec<u8>,
    ) -> Result<ItemDto> {
        let meta_json = serde_json::to_string(meta)?;
        let form = multipart::Form::new()
            .text("meta", meta_json)
            .part(
                "blob",
                multipart::Part::bytes(ciphertext_blob)
                    .file_name("blob.bin")
                    .mime_str("application/octet-stream")?,
            );

        let resp = self
            .http
            .put(self.url(&format!("/api/v1/items/{item_id}")))
            .bearer_auth(token)
            .multipart(form)
            .send()
            .await?;
        parse_json_response(resp).await
    }

    pub async fn delete_item(&self, token: &str, item_id: &str) -> Result<()> {
        let resp = self
            .http
            .delete(self.url(&format!("/api/v1/items/{item_id}")))
            .bearer_auth(token)
            .send()
            .await?;
        let _: serde_json::Value = parse_json_response(resp).await?;
        Ok(())
    }

    pub async fn get_item_blob(
        &self,
        token: &str,
        item_id: &str,
        rev: Option<i64>,
    ) -> Result<(i64, Vec<u8>)> {
        let mut req = self
            .http
            .get(self.url(&format!("/api/v1/items/{item_id}/blob")))
            .bearer_auth(token);
        if let Some(r) = rev {
            req = req.query(&[("rev", r)]);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(map_error_response(resp).await);
        }
        let rev_hdr = resp
            .headers()
            .get("X-Envo-Rev")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(rev.unwrap_or(1));
        let bytes = resp.bytes().await?.to_vec();
        Ok((rev_hdr, bytes))
    }

    pub async fn list_item_revisions(
        &self,
        token: &str,
        item_id: &str,
    ) -> Result<Vec<ItemRevisionDto>> {
        #[derive(serde::Deserialize)]
        struct Wrap {
            revisions: Vec<ItemRevisionDto>,
        }
        let resp = self
            .http
            .get(self.url(&format!("/api/v1/items/{item_id}/revisions")))
            .bearer_auth(token)
            .send()
            .await?;
        let w: Wrap = parse_json_response(resp).await?;
        Ok(w.revisions)
    }

    pub async fn sync_changes(
        &self,
        token: &str,
        since: i64,
        limit: u32,
    ) -> Result<SyncChangesResponseDto> {
        let resp = self
            .http
            .get(self.url("/api/v1/sync/changes"))
            .bearer_auth(token)
            .query(&[("since", since), ("limit", limit as i64)])
            .send()
            .await?;
        parse_json_response(resp).await
    }
}

async fn parse_json_response<T: serde::de::DeserializeOwned>(resp: Response) -> Result<T> {
    let status = resp.status();
    if !status.is_success() {
        return Err(map_error_response(resp).await);
    }
    Ok(resp.json::<T>().await?)
}

async fn map_error_response(resp: Response) -> SyncError {
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    if let Ok(env) = serde_json::from_str::<ServerErrorEnvelope>(&text) {
        if env.error.code == "DEVICE_REVOKED" {
            return SyncError::DeviceRevoked;
        }
        if status == 409 && env.error.code == "CONFLICT" {
            let item_id = env
                .error
                .details
                .as_ref()
                .and_then(|d| d.get("item_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let current_rev = env
                .error
                .details
                .as_ref()
                .and_then(|d| d.get("current_rev"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            return SyncError::Conflict {
                item_id,
                current_rev,
            };
        }
        return SyncError::Server {
            status,
            code: env.error.code,
            message: env.error.message,
        };
    }

    SyncError::Server {
        status,
        code: "HTTP_ERROR".into(),
        message: text,
    }
}
