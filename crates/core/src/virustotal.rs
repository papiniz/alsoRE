use anyhow::{bail, Context, Result};
use base64::Engine;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

const API: &str = "https://www.virustotal.com/api/v3";
const UPLOAD_LIMIT: u64 = 32 * 1024 * 1024;

fn entry() -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(crate::paths::APP_ID, "virustotal")?)
}

pub fn set_key(key: &str) -> Result<()> {
    let key = key.trim();
    if key.is_empty() {
        return match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        };
    }
    if !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        bail!("that does not look like a VirusTotal key");
    }
    Ok(entry()?.set_password(key)?)
}

pub fn has_key() -> bool {
    entry().and_then(|e| Ok(e.get_password()?)).is_ok()
}

fn key() -> Result<String> {
    entry()?.get_password().map_err(|_| anyhow::anyhow!("vt-no-key"))
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub found: bool,
    pub malicious: u64,
    pub suspicious: u64,
    pub total: u64,
    pub label: Option<String>,
    pub kind: Option<String>,
    pub names: Vec<String>,
    pub tags: Vec<String>,
    pub first_seen: Option<i64>,
    pub last_analysis: Option<i64>,
    pub engines: Vec<(String, String)>,
    pub link: String,
}

pub fn locate(kind: &str, value: &str) -> Result<(String, String)> {
    let value = value.trim();
    let web = "https://www.virustotal.com/gui";
    Ok(match kind {
        "file" => {
            if value.len() != 64 || !value.chars().all(|c| c.is_ascii_hexdigit()) {
                bail!("not a SHA-256 hash");
            }
            (format!("files/{value}"), format!("{web}/file/{value}"))
        }
        "url" => {
            if !(value.starts_with("http://") || value.starts_with("https://")) || value.len() > 2000 {
                bail!("not a web address");
            }
            let id = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value);
            (format!("urls/{id}"), format!("{web}/url/{id}"))
        }
        "ip" => {
            let ip: std::net::IpAddr = value.parse().context("not an IP address")?;
            (format!("ip_addresses/{ip}"), format!("{web}/ip-address/{ip}"))
        }
        "domain" => {
            let ok = value.len() <= 253
                && value.contains('.')
                && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
                && !value.starts_with(['.', '-']);
            if !ok {
                bail!("not a domain name");
            }
            (format!("domains/{value}"), format!("{web}/domain/{value}"))
        }
        _ => bail!("unknown kind"),
    })
}

pub fn parse(response: &Value, link: String) -> Report {
    let a = &response["data"]["attributes"];
    let count = |k: &str| a["last_analysis_stats"][k].as_u64().unwrap_or(0);
    let strings = |v: &Value, n: usize| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).take(n).collect()
    };
    let mut engines: Vec<(String, String)> = a["last_analysis_results"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, r)| matches!(r["category"].as_str(), Some("malicious" | "suspicious")))
        .map(|(name, r)| (name.clone(), r["result"].as_str().unwrap_or("").to_string()))
        .collect();
    engines.sort();
    Report {
        found: true,
        malicious: count("malicious"),
        suspicious: count("suspicious"),
        total: count("malicious") + count("suspicious") + count("undetected") + count("harmless"),
        label: a["popular_threat_classification"]["suggested_threat_label"].as_str().map(String::from),
        kind: a["type_description"].as_str().map(String::from),
        names: strings(&a["names"], 8),
        tags: strings(&a["tags"], 12),
        first_seen: a["first_submission_date"].as_i64(),
        last_analysis: a["last_analysis_date"].as_i64(),
        engines,
        link,
    }
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent("alsoRE")
        .timeout(std::time::Duration::from_secs(120))
        .build()?)
}

fn check(status: u16) -> Result<()> {
    match status {
        200..=299 => Ok(()),
        401 | 403 => bail!("vt-bad-key"),
        429 => bail!("vt-rate-limit"),
        other => bail!("VirusTotal answered with HTTP {other}"),
    }
}

pub async fn lookup(kind: &str, value: &str) -> Result<Report> {
    let (path, link) = locate(kind, value)?;
    let response = client()?.get(format!("{API}/{path}")).header("x-apikey", key()?).send().await?;
    if response.status().as_u16() == 404 {
        return Ok(Report { link, ..Report::default() });
    }
    check(response.status().as_u16())?;
    Ok(parse(&response.json().await?, link))
}

pub async fn upload(path: &Path) -> Result<()> {
    let size = std::fs::metadata(path)?.len();
    if size > UPLOAD_LIMIT {
        bail!("files over 32 MB have to be uploaded on the website");
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let part = reqwest::multipart::Part::bytes(std::fs::read(path)?).file_name(name);
    let response = client()?
        .post(format!("{API}/files"))
        .header("x-apikey", key()?)
        .multipart(reqwest::multipart::Form::new().part("file", part))
        .send()
        .await?;
    check(response.status().as_u16())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_paths_and_rejects_other_input() {
        let hash = "a".repeat(64);
        assert_eq!(locate("file", &hash).unwrap().0, format!("files/{hash}"));
        assert_eq!(locate("url", "http://x.example/a").unwrap().0, "urls/aHR0cDovL3guZXhhbXBsZS9h");
        assert_eq!(locate("ip", "1.2.3.4").unwrap().0, "ip_addresses/1.2.3.4");
        for (kind, bad) in [("file", "xyz"), ("url", "file:///c"), ("ip", "a.b"), ("domain", "a/../b"), ("domain", "nodot"), ("x", "y")] {
            assert!(locate(kind, bad).is_err(), "{kind} {bad}");
        }
    }

    #[test]
    fn reads_a_report() {
        let v = serde_json::json!({"data":{"attributes":{
            "last_analysis_stats":{"malicious":2,"suspicious":1,"undetected":60,"harmless":0,"timeout":3},
            "popular_threat_classification":{"suggested_threat_label":"trojan.x"},
            "last_analysis_results":{"B":{"category":"malicious","result":"Trojan"},"A":{"category":"suspicious","result":"Susp"},"C":{"category":"undetected","result":null}},
            "names":["a.exe"],"first_submission_date":100}}});
        let r = parse(&v, "l".into());
        assert_eq!((r.malicious, r.suspicious, r.total, r.label.as_deref()), (2, 1, 63, Some("trojan.x")));
        assert_eq!(r.engines[0].0, "A");
        assert_eq!(r.engines.len(), 2);
    }
}
