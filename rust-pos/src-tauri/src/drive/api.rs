//! Cliente mínimo de Google Drive v3 (subir, listar, bajar, borrar) con `drive.file`.

use std::time::Duration;

use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::json;

use super::oauth::{refresh_access_token, ClientCreds, TOKEN_ENDPOINT};
use super::{RemoteFile, RemoteStore};

const API_BASE: &str = "https://www.googleapis.com/drive/v3";
const UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";
const BOUNDARY: &str = "zyra_respaldo_7f3a";

pub struct DriveClient {
    http: Client,
    client_id: String,
    client_secret: String,
    refresh_token: String,
    token_endpoint: String,
    api_base: String,
    upload_base: String,
}

#[derive(Deserialize)]
struct FileRow {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct FileList {
    #[serde(default)]
    files: Vec<FileRow>,
}

impl DriveClient {
    pub fn new(client_id: &str, client_secret: &str, refresh_token: &str) -> Self {
        Self::with_endpoints(
            client_id,
            client_secret,
            refresh_token,
            (TOKEN_ENDPOINT, API_BASE, UPLOAD_BASE),
        )
    }

    /// Permite apuntar a un servidor local en pruebas.
    pub fn with_endpoints(
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
        (token, api, upload): (&str, &str, &str),
    ) -> Self {
        Self {
            http: Client::builder()
                .timeout(Duration::from_secs(120))
                .build()
                .unwrap_or_default(),
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
            refresh_token: refresh_token.to_string(),
            token_endpoint: token.to_string(),
            api_base: api.to_string(),
            upload_base: upload.to_string(),
        }
    }

    fn access_token(&self) -> Result<String, String> {
        let creds = ClientCreds {
            client_id: &self.client_id,
            client_secret: &self.client_secret,
        };
        refresh_access_token(&self.token_endpoint, &creds, &self.refresh_token)
            .map(|t| t.access_token)
    }
}

fn url_with(base: &str, pairs: &[(&str, &str)]) -> Result<String, String> {
    reqwest::Url::parse_with_params(base, pairs)
        .map(|u| u.to_string())
        .map_err(|e| e.to_string())
}

/// Los ids de Drive son alfanuméricos; cualquier otra cosa no entra a la ruta.
fn safe_id(id: &str) -> Result<&str, String> {
    if !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(id)
    } else {
        Err("Identificador de archivo no válido.".into())
    }
}

fn check(resp: reqwest::blocking::Response) -> Result<reqwest::blocking::Response, String> {
    if resp.status().is_success() {
        Ok(resp)
    } else {
        Err(format!("Google Drive respondió {}.", resp.status()))
    }
}

fn multipart_body(name: &str, data: &[u8]) -> Vec<u8> {
    let meta = json!({ "name": name }).to_string();
    let mut body = Vec::with_capacity(data.len() + meta.len() + 256);
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n\
             --{BOUNDARY}\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--").as_bytes());
    body
}

impl RemoteStore for DriveClient {
    fn upload(&self, name: &str, data: &[u8]) -> Result<RemoteFile, String> {
        let url = format!(
            "{}/files?uploadType=multipart&fields=id,name",
            self.upload_base
        );
        let resp = self
            .http
            .post(url)
            .bearer_auth(self.access_token()?)
            .header(
                "Content-Type",
                format!("multipart/related; boundary={BOUNDARY}"),
            )
            .body(multipart_body(name, data))
            .send()
            .map_err(|e| format!("Sin conexión con Google Drive: {e}"))?;
        let row: FileRow = check(resp)?.json().map_err(|e| e.to_string())?;
        Ok(RemoteFile {
            id: row.id,
            name: row.name,
        })
    }

    fn list(&self) -> Result<Vec<RemoteFile>, String> {
        let resp = self
            .http
            .get(url_with(
                &format!("{}/files", self.api_base),
                &[
                    ("q", "name contains 'zyra-' and trashed = false"),
                    ("fields", "files(id,name)"),
                    ("pageSize", "100"),
                    ("spaces", "drive"),
                ],
            )?)
            .bearer_auth(self.access_token()?)
            .send()
            .map_err(|e| format!("Sin conexión con Google Drive: {e}"))?;
        let list: FileList = check(resp)?.json().map_err(|e| e.to_string())?;
        Ok(list
            .files
            .into_iter()
            .map(|f| RemoteFile {
                id: f.id,
                name: f.name,
            })
            .collect())
    }

    fn download(&self, id: &str) -> Result<Vec<u8>, String> {
        let resp = self
            .http
            .get(url_with(
                &format!("{}/files/{}", self.api_base, safe_id(id)?),
                &[("alt", "media")],
            )?)
            .bearer_auth(self.access_token()?)
            .send()
            .map_err(|e| format!("Sin conexión con Google Drive: {e}"))?;
        let bytes = check(resp)?.bytes().map_err(|e| e.to_string())?;
        Ok(bytes.to_vec())
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        let resp = self
            .http
            .delete(format!("{}/files/{}", self.api_base, safe_id(id)?))
            .bearer_auth(self.access_token()?)
            .send()
            .map_err(|e| format!("Sin conexión con Google Drive: {e}"))?;
        check(resp).map(|_| ())
    }
}
