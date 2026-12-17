//! Self-signed certificate generation (rcgen) and TLS file validation.

use crate::config::default_data_dir;
use std::path::PathBuf;

#[derive(serde::Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedCert {
    pub cert_path: String,
    pub key_path: String,
}

/// Generate a self-signed certificate + private key (PEM) for the given
/// hostnames / IP addresses. Writes `cert.pem` and `key.pem` into `target_dir`
/// (defaults to `<data dir>/certs`).
pub fn generate_self_signed(
    target_dir: Option<String>,
    hostnames: Vec<String>,
) -> Result<GeneratedCert, String> {
    let mut names: Vec<String> = hostnames
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if names.is_empty() {
        names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    }
    // Always include localhost + loopback for local access.
    for extra in ["localhost", "127.0.0.1"] {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(extra)) {
            names.push(extra.to_string());
        }
    }
    // Basic sanity: reject anything that is not hostname/IP-ish.
    for n in &names {
        if n.len() > 253
            || !n
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':' || c == '_')
        {
            return Err(format!("无效的主机名或 IP: {}", n));
        }
    }

    let key = rcgen::generate_simple_self_signed(names)
        .map_err(|e| format!("生成自签证书失败: {}", e))?;
    let cert_pem = key.cert.pem();
    let key_pem = key.signing_key.serialize_pem();

    let dir = match target_dir {
        Some(d) if !d.trim().is_empty() => PathBuf::from(d.trim()),
        _ => default_data_dir().join("certs"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建证书目录失败: {}", e))?;
    let cert_path = dir.join("cert.pem");
    let key_path = dir.join("key.pem");
    std::fs::write(&cert_path, cert_pem).map_err(|e| format!("写入证书失败: {}", e))?;
    std::fs::write(&key_path, key_pem).map_err(|e| format!("写入私钥失败: {}", e))?;

    Ok(GeneratedCert {
        cert_path: cert_path.to_string_lossy().to_string(),
        key_path: key_path.to_string_lossy().to_string(),
    })
}

/// Validate that the given cert/key pair can be loaded by rustls.
pub async fn validate_tls_files(cert_path: &str, key_path: &str) -> Result<(), String> {
    if cert_path.trim().is_empty() || key_path.trim().is_empty() {
        return Err("请先选择证书文件与私钥文件".into());
    }
    let cert = std::fs::read(cert_path.trim()).map_err(|e| format!("读取证书文件失败: {}", e))?;
    let key = std::fs::read(key_path.trim()).map_err(|e| format!("读取私钥文件失败: {}", e))?;
    axum_server::tls_rustls::RustlsConfig::from_pem(cert, key)
        .await
        .map_err(|e| format!("证书或私钥无效: {}", e))?;
    Ok(())
}
