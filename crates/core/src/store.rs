use crate::{proc, Env};
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeSet;

pub async fn winget_version() -> Option<String> {
    let out = proc::run("winget", &["--version"]).await.ok()?;
    (out.code == 0).then(|| out.stdout.trim().to_string())
}

pub const PREREQUISITES: [(&str, &str, Option<&str>); 3] = [
    ("winget", "winget", None),
    ("node", "npx", Some("OpenJS.NodeJS.LTS")),
    ("uv", "uvx", Some("astral-sh.uv")),
];

pub async fn missing_prerequisites() -> Vec<&'static str> {
    let winget = winget_version().await.is_some();
    PREREQUISITES
        .iter()
        .filter(|(id, command, _)| if *id == "winget" { !winget } else { proc::which(command).is_none() })
        .map(|(id, ..)| *id)
        .collect()
}

pub fn parse_export(value: &Value) -> BTreeSet<String> {
    value
        .get("Sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("Packages")?.as_array())
        .flatten()
        .filter_map(|p| p.get("PackageIdentifier")?.as_str().map(String::from))
        .collect()
}

pub async fn installed(env: &Env) -> Result<BTreeSet<String>> {
    std::fs::create_dir_all(&env.data)?;
    let file = env.data.join("winget-export.json");
    let _ = std::fs::remove_file(&file);
    let path = file.to_string_lossy().into_owned();
    proc::run("winget", &["export", "-o", &path, "--source", "winget", "--disable-interactivity"]).await?;
    let text = std::fs::read_to_string(&file).context("winget could not list installed packages")?;
    Ok(parse_export(&serde_json::from_str(text.trim_start_matches('\u{feff}'))?))
}

pub async fn ollama_tags() -> Option<Value> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .no_proxy()
        .build()
        .ok()?
        .get("http://127.0.0.1:11434/api/tags")
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()
}

pub fn install_args(id: &str) -> Vec<String> {
    [
        "install", "--id", id, "--exact", "--source", "winget", "--accept-source-agreements",
        "--accept-package-agreements", "--disable-interactivity",
    ]
    .map(String::from)
    .to_vec()
}

pub fn uninstall_args(id: &str) -> Vec<String> {
    ["uninstall", "--id", id, "--exact", "--disable-interactivity"].map(String::from).to_vec()
}

pub const BOOTSTRAP_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try {
  Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe
  if (Get-Command winget -ErrorAction SilentlyContinue) { 'winget registered'; exit 0 }
} catch { 'not present, downloading' }
$dir = Join-Path $env:TEMP ('winget-setup-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
$base = 'https://github.com/microsoft/winget-cli/releases/latest/download'
foreach ($name in 'DesktopAppInstaller_Dependencies.zip', 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe.msixbundle') {
  "downloading $name"
  Invoke-WebRequest -UseBasicParsing "$base/$name" -OutFile (Join-Path $dir $name)
}
Expand-Archive (Join-Path $dir 'DesktopAppInstaller_Dependencies.zip') (Join-Path $dir 'deps')
$deps = Get-ChildItem (Join-Path $dir 'deps\x64') -Filter *.appx | ForEach-Object FullName
'installing'
Add-AppxPackage -Path (Join-Path $dir 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe.msixbundle') -DependencyPath $deps
Remove-Item -Recurse -Force $dir
'done'
"#;

pub async fn index_path() -> Option<std::path::PathBuf> {
    let script = "(Get-AppxPackage Microsoft.Winget.Source).InstallLocation";
    let out = proc::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", script]).await.ok()?;
    let path = std::path::Path::new(out.stdout.trim()).join("Public").join("index.db");
    path.is_file().then_some(path)
}

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
}

fn open_index(path: &std::path::Path) -> Result<rusqlite::Connection> {
    let uri = format!(
        "file:///{}?immutable=1",
        path.to_string_lossy().replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23")
    );
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI;
    Ok(rusqlite::Connection::open_with_flags(uri, flags)?)
}

pub fn search_index(path: &std::path::Path, query: &str, limit: u32) -> Result<Vec<Package>> {
    let query = query.trim().replace(['%', '_'], "");
    if query.len() < 2 {
        return Ok(Vec::new());
    }
    let db = open_index(path)?;
    let mut stmt = db.prepare(
        "select id, name, latest_version from packages where id like ?1 or name like ?1 or moniker like ?1
         order by (name like ?2) desc, length(name), name limit ?3",
    )?;
    let rows = stmt.query_map(rusqlite::params![format!("%{query}%"), format!("{query}%"), limit], |r| {
        Ok(Package { id: r.get(0)?, name: r.get(1)?, version: r.get(2)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn find_in_index(path: &std::path::Path, id: &str) -> Result<Option<Package>> {
    let db = open_index(path)?;
    let mut stmt = db.prepare("select id, name, latest_version from packages where id = ?1")?;
    let mut rows = stmt.query_map([id], |r| Ok(Package { id: r.get(0)?, name: r.get(1)?, version: r.get(2)? }))?;
    Ok(rows.next().transpose()?)
}

#[derive(serde::Serialize, Clone, Debug, Default)]
pub struct Details {
    pub version: String,
    pub homepage: Option<String>,
    pub description: Option<String>,
    pub license: Option<String>,
    pub publisher: Option<String>,
}

fn yaml_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim().trim_matches(['"', '\'']);
        (!value.is_empty() && !matches!(value, "|-" | "|" | ">-" | ">")).then(|| value.to_string())
    })
}

pub fn parse_manifest(text: &str, version: &str) -> Details {
    Details {
        version: version.to_string(),
        homepage: yaml_value(text, "PackageUrl")
            .or_else(|| yaml_value(text, "PublisherUrl"))
            .filter(|u| u.starts_with("https://") || u.starts_with("http://")),
        description: yaml_value(text, "Description").or_else(|| yaml_value(text, "ShortDescription")),
        license: yaml_value(text, "License"),
        publisher: yaml_value(text, "Publisher"),
    }
}

pub async fn details(package: &Package) -> Details {
    let empty = Details { version: package.version.clone(), ..Details::default() };
    let Some(first) = package.id.chars().next() else { return empty };
    let url = format!(
        "https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/{}/{}/{}/{}.locale.en-US.yaml",
        first.to_ascii_lowercase(),
        package.id.replace('.', "/"),
        package.version,
        package.id
    );
    let fetched = async {
        reqwest::Client::builder()
            .user_agent("alsoRE")
            .timeout(std::time::Duration::from_secs(10))
            .build()?
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await
    };
    match fetched.await {
        Ok(text) => parse_manifest(&text, &package.version),
        Err(_) => empty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_manifest_fields() {
        let d = parse_manifest("PackageUrl: https://x.example\nShortDescription: \"Tool\"\nLicense: MIT\n", "1");
        assert_eq!((d.homepage.as_deref(), d.description.as_deref(), d.license.as_deref()), (Some("https://x.example"), Some("Tool"), Some("MIT")));
    }

    #[test]
    fn reads_winget_export() {
        let v = serde_json::json!({"Sources":[{"Packages":[{"PackageIdentifier":"a.b"},{"PackageIdentifier":"c.d"}]}]});
        assert_eq!(parse_export(&v).len(), 2);
    }
}
