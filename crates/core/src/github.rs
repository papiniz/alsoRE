use crate::catalog::GithubSource;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

pub fn pick_asset(release: &Value, source: &GithubSource) -> Result<Asset> {
    let asset = release
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|a| {
            a.get("name").and_then(Value::as_str).is_some_and(|n| {
                n.starts_with(&source.asset_prefix) && n.ends_with(&source.asset_suffix)
            })
        })
        .context("the latest release has no matching file")?;
    let name = asset.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    if name.contains(['/', '\\', ':']) {
        bail!("unexpected file name");
    }
    let Some(sha256) = asset.get("digest").and_then(Value::as_str).and_then(|d| d.strip_prefix("sha256:")) else {
        bail!("the release does not publish a checksum for {name}");
    };
    Ok(Asset {
        url: asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .context("no download link")?
            .to_string(),
        size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
        sha256: sha256.to_string(),
        name,
    })
}

pub async fn latest(source: &GithubSource) -> Result<Asset> {
    let release: Value = reqwest::Client::builder()
        .user_agent("alsoRE")
        .build()?
        .get(format!("https://api.github.com/repos/{}/releases/latest", source.repo))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    pick_asset(&release, source)
}

pub fn unzip(archive: &Path, into: &Path) -> Result<()> {
    let staging = into.with_extension("unpacking");
    let _ = std::fs::remove_dir_all(&staging);
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive)?)?;
    zip.extract(&staging)?;
    let _ = std::fs::remove_dir_all(into);
    std::fs::rename(&staging, into)?;
    Ok(())
}

pub fn find_ghidra(tools: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(tools.join("ghidra"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("ghidraRun.bat").is_file())
        .collect();
    found.sort();
    found.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_matching_asset_and_requires_a_checksum() {
        let source = GithubSource { repo: "o/r".into(), asset_prefix: "ghidra_".into(), asset_suffix: ".zip".into() };
        let ok = serde_json::json!({"assets":[{"name":"ghidra_12_PUBLIC.zip","browser_download_url":"u","size":1,"digest":"sha256:ab"}]});
        assert_eq!(pick_asset(&ok, &source).unwrap().sha256, "ab");
        let no = serde_json::json!({"assets":[{"name":"ghidra_12_PUBLIC.zip","browser_download_url":"u"}]});
        assert!(pick_asset(&no, &source).is_err());
    }
}
