use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::AsyncWriteExt;

const BASE: &str = "https://huggingface.co";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
    pub abliterated: bool,
    pub gated: bool,
}

pub fn is_abliterated(id: &str, tags: &[String]) -> bool {
    std::iter::once(id)
        .chain(tags.iter().map(String::as_str))
        .map(str::to_ascii_lowercase)
        .any(|s| ["abliterat", "obliterat", "heretic", "uncensored"].iter().any(|m| s.contains(m)))
}

fn client(token: Option<&str>) -> Result<reqwest::Client> {
    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(token) = token {
        let mut value: reqwest::header::HeaderValue = format!("Bearer {token}").parse()?;
        value.set_sensitive(true);
        headers.insert(reqwest::header::AUTHORIZATION, value);
    }
    Ok(reqwest::Client::builder()
        .user_agent("alsoRE")
        .default_headers(headers)
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()?)
}

fn parse_models(list: &[Value]) -> Vec<Model> {
    list.iter()
        .filter(|m| {
            !matches!(
                m.get("pipeline_tag").and_then(Value::as_str),
                Some("text-to-image" | "image-to-image" | "text-to-video" | "image-to-video" | "text-to-speech" | "text-to-audio")
            )
        })
        .filter_map(|m| {
            let id = m.get("id")?.as_str()?.to_string();
            let tags: Vec<String> = m
                .get("tags")
                .and_then(Value::as_array)
                .map(|t| t.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            Some(Model {
                abliterated: is_abliterated(&id, &tags),
                downloads: m.get("downloads").and_then(Value::as_u64).unwrap_or(0),
                likes: m.get("likes").and_then(Value::as_u64).unwrap_or(0),
                gated: m.get("gated").is_some_and(|g| g != &Value::Bool(false)),
                id,
            })
        })
        .collect()
}

pub const SORTS: [&str; 4] = ["likes", "downloads", "trendingScore", "lastModified"];

pub async fn search(query: &str, kind: &str, sort: &str, limit: usize, token: Option<&str>) -> Result<Vec<Model>> {
    let sort = if SORTS.contains(&sort) { sort } else { "likes" };
    let limit = limit.clamp(10, 200);
    let abliterated = kind == "abliterated";
    let terms: Vec<String> = if abliterated {
        ["abliterated", "heretic", "uncensored"].iter().map(|m| format!("{query} {m}").trim().to_string()).collect()
    } else {
        vec![query.trim().to_string()]
    };
    let http = client(token)?;
    let mut found: Vec<(Model, i64)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for term in &terms {
        let ask = if abliterated { limit } else { limit + limit / 2 }.to_string();
        let mut params = vec![("filter", "gguf"), ("sort", sort), ("direction", "-1"), ("limit", ask.as_str()), ("full", "true")];
        if !term.is_empty() {
            params.push(("search", term.as_str()));
        }
        let list: Vec<Value> = http
            .get(format!("{BASE}/api/models"))
            .query(&params)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        for (rank, model) in parse_models(&list).into_iter().enumerate() {
            if model.abliterated == abliterated && seen.insert(model.id.clone()) {
                found.push((model, rank as i64));
            }
        }
    }
    match sort {
        "downloads" => found.sort_by_key(|(m, _)| std::cmp::Reverse(m.downloads)),
        "likes" => found.sort_by_key(|(m, _)| std::cmp::Reverse(m.likes)),
        _ => found.sort_by_key(|(_, rank)| *rank),
    }
    Ok(found.into_iter().take(limit).map(|f| f.0).collect())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Part {
    pub path: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub quant: String,
    pub size: u64,
    pub parts: Vec<Part>,
}

pub fn quant_of(name: &str) -> String {
    let re = regex::Regex::new(r"(?i)(?:^|[-_./])(IQ\d[A-Z0-9_]*|Q\d(?:_[A-Z0-9]+)*|BF16|F16|F32)(?:[-_.]|$)")
        .expect("valid pattern");
    re.captures_iter(name)
        .last()
        .map(|c| c[1].to_ascii_uppercase())
        .unwrap_or_default()
}

pub fn variants(tree: &[Value]) -> Vec<Variant> {
    let shard = regex::Regex::new(r"-\d{5}-of-\d{5}\.gguf$").expect("valid pattern");
    let mut groups: BTreeMap<String, Vec<Part>> = BTreeMap::new();
    for item in tree {
        let Some(path) = item.get("path").and_then(Value::as_str) else { continue };
        let lower = path.to_ascii_lowercase();
        if !lower.ends_with(".gguf") || lower.contains("mmproj") || !safe_relative(path) {
            continue;
        }
        let name = shard.replace(path, ".gguf").into_owned();
        groups.entry(name).or_default().push(Part {
            path: path.to_string(),
            size: item.get("size").and_then(Value::as_u64).unwrap_or(0),
            sha256: item.pointer("/lfs/oid").and_then(Value::as_str).map(String::from),
        });
    }
    let mut out: Vec<Variant> = groups
        .into_iter()
        .map(|(name, mut parts)| {
            parts.sort_by(|a, b| a.path.cmp(&b.path));
            Variant { quant: quant_of(&name), size: parts.iter().map(|p| p.size).sum(), name, parts }
        })
        .collect();
    out.sort_by_key(|v| v.size);
    out
}

pub fn valid_repo(repo: &str) -> bool {
    let re = regex::Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]*/[A-Za-z0-9][A-Za-z0-9._-]*$").expect("valid pattern");
    re.is_match(repo)
}

pub fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && path.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

pub async fn files(repo: &str, token: Option<&str>) -> Result<Vec<Variant>> {
    if !valid_repo(repo) {
        bail!("invalid model id");
    }
    let response = client(token)?
        .get(format!("{BASE}/api/models/{repo}/tree/main?recursive=true"))
        .send()
        .await?;
    if matches!(response.status().as_u16(), 401 | 403) {
        bail!("gated");
    }
    let tree: Vec<Value> = response.error_for_status()?.json().await?;
    Ok(variants(&tree))
}

async fn hash_file(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        let mut file = std::fs::File::open(path)?;
        let mut hasher = Sha256::new();
        std::io::copy(&mut file, &mut hasher)?;
        Ok(format!("{:x}", hasher.finalize()))
    })
    .await?
}

pub async fn download_url(
    url: &str,
    dest: &Path,
    sha256: Option<&str>,
    token: Option<&str>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    if dest.exists() {
        progress(std::fs::metadata(dest)?.len());
        return Ok(());
    }
    std::fs::create_dir_all(dest.parent().context("no parent folder")?)?;
    let partial = PathBuf::from(format!("{}.part", dest.display()));
    let mut have = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
    let mut request = client(token)?.get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let response = request.send().await?;
    let status = response.status().as_u16();
    if status != 416 {
        if matches!(status, 401 | 403) {
            bail!("gated");
        }
        let response = response.error_for_status()?;
        if status != 206 {
            have = 0;
        }
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(have > 0)
            .truncate(have == 0)
            .open(&partial)
            .await?;
        let mut stream = response.bytes_stream();
        progress(have);
        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::SeqCst) {
                file.flush().await?;
                bail!("cancelled");
            }
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            have += chunk.len() as u64;
            progress(have);
        }
        file.flush().await?;
    }
    if let Some(expected) = sha256 {
        if !hash_file(&partial).await?.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&partial);
            bail!("checksum mismatch; the partial file was removed");
        }
    }
    std::fs::rename(&partial, dest)?;
    Ok(())
}

pub fn resolve_url(repo: &str, path: &str) -> String {
    let encoded: Vec<String> = path.split('/').map(encode).collect();
    format!("{BASE}/{repo}/resolve/main/{}", encoded.join("/"))
}

fn encode(segment: &str) -> String {
    segment
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_models() {
        assert!(is_abliterated("a/Qwen-abliterated-GGUF", &[]));
        assert!(is_abliterated("a/x", &["heretic".into()]));
        assert!(!is_abliterated("a/Qwen-Instruct-GGUF", &["gguf".into()]));
    }

    #[test]
    fn groups_shards_and_reads_quant() {
        let tree = [
            serde_json::json!({"path":"m-Q4_K_M-00001-of-00002.gguf","size":5}),
            serde_json::json!({"path":"m-Q4_K_M-00002-of-00002.gguf","size":7}),
            serde_json::json!({"path":"m.f16.gguf","size":100}),
            serde_json::json!({"path":"mmproj-F16.gguf","size":1}),
            serde_json::json!({"path":"../evil.gguf","size":1}),
        ];
        let v = variants(&tree);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].quant.as_str(), v[0].size, v[0].parts.len()), ("Q4_K_M", 12, 2));
        assert_eq!(v[1].quant, "F16");
    }

    #[test]
    fn rejects_unsafe_repo_ids_and_encodes_paths() {
        assert!(valid_repo("org/model-1.5"));
        assert!(!valid_repo("org/../x") && !valid_repo("x"));
        assert_eq!(resolve_url("o/m", "a b.gguf"), "https://huggingface.co/o/m/resolve/main/a%20b.gguf");
    }
}
