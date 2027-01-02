use crate::settings::Settings;
use crate::{fsx, github, hf, sources, Env};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const CATALOG: &str = include_str!("../../../catalog/plugins.json");
const IDA_TOOLKIT: [(&str, &str); 2] = [
    ("alsore_toolkit.py", include_str!("../../../plugins/ida/alsore_toolkit.py")),
    ("alsore_crypto.py", include_str!("../../../plugins/ida/alsore_crypto.py")),
];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ToolPlugin {
    pub id: String,
    pub host: String,
    pub name: String,
    #[serde(default)]
    pub repo: String,
    pub mode: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default, skip_serializing)]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing)]
    pub folder: Option<String>,
    #[serde(default)]
    pub ida: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default, skip_serializing)]
    pub asset: Option<String>,
    #[serde(default, skip_serializing)]
    pub extra: Option<String>,
    #[serde(default, skip_serializing)]
    pub commit: Option<String>,
    #[serde(default, skip_serializing)]
    pub paths: Vec<String>,
    pub description: BTreeMap<String, String>,
    #[serde(default)]
    pub note: Option<BTreeMap<String, String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Installed {
    pub version: String,
    pub files: Vec<PathBuf>,
    pub verified: bool,
}

pub fn catalog() -> Result<Vec<ToolPlugin>> {
    Ok(serde_json::from_str(CATALOG)?)
}

fn record_path(env: &Env) -> PathBuf {
    env.data.join("toolplugins.json")
}

pub fn installed(env: &Env) -> Result<BTreeMap<String, Installed>> {
    fsx::read_json(&record_path(env))
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Host {
    pub found: bool,
    pub dir: Option<PathBuf>,
    pub version: Option<String>,
}

fn children(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with(prefix))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn x64dbg_release(env: &Env, chosen: Option<&PathBuf>) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = chosen.into_iter().cloned().collect();
    roots.extend(children(&env.local_app_data.join("Microsoft/WinGet/Packages"), "x64dbg.x64dbg"));
    roots.extend([PathBuf::from("C:/x64dbg"), PathBuf::from("C:/Program Files/x64dbg")]);
    roots
        .into_iter()
        .flat_map(|r| [r.join("release"), r])
        .find(|r| r.join("x64").join("x64dbg.exe").is_file())
}

fn ida_version(chosen: Option<&PathBuf>) -> Option<String> {
    let mut dirs: Vec<PathBuf> = chosen.into_iter().cloned().collect();
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(var) {
            dirs.extend(children(Path::new(&root), "ida"));
        }
    }
    dirs.iter().rev().filter(|d| d.join("ida.exe").is_file()).find_map(|d| {
        let name = d.file_name()?.to_string_lossy().into_owned();
        let version = name.split_whitespace().last()?.to_string();
        version.chars().all(|c| c.is_ascii_digit() || c == '.').then_some(version)
    })
}

fn ghidra_version(dir: &Path) -> Option<String> {
    let name = dir.file_name()?.to_string_lossy().into_owned();
    Some(name.strip_prefix("ghidra_")?.split('_').next()?.to_string())
}

pub fn hosts(env: &Env) -> Result<BTreeMap<&'static str, Host>> {
    let settings = Settings::load(env)?;
    let x64 = x64dbg_release(env, settings.tool_dirs.get("x64dbg"));
    let version = ida_version(settings.tool_dirs.get("ida"));
    let ida_dir = env.home.join("AppData/Roaming/Hex-Rays/IDA Pro/plugins");
    let has_ida = version.is_some() || ida_dir.is_dir();
    let ghidra = settings
        .tool_dirs
        .get("ghidra")
        .cloned()
        .or_else(|| github::find_ghidra(&settings.tools_dir(env)))
        .or_else(|| std::env::var_os("GHIDRA_INSTALL_DIR").map(PathBuf::from))
        .filter(|d| d.join("ghidraRun.bat").is_file());
    let roaming = env.home.join("AppData/Roaming");
    let binja_root = roaming.join("Binary Ninja");
    let binja = binja_root.is_dir() || env.local_app_data.join("Vector35/BinaryNinja").is_dir();
    let imhex_root = env.local_app_data.join("imhex");
    let imhex = settings.tool_dirs.get("imhex").cloned().or_else(|| {
        (imhex_root.is_dir() || Path::new("C:/Program Files/ImHex/imhex-gui.exe").is_file()).then_some(imhex_root)
    });
    Ok(BTreeMap::from([
        ("binja", Host { found: binja, dir: binja.then(|| binja_root.join("plugins")), version: None }),
        ("burp", Host { found: true, dir: Some(env.data.join("bapps")), version: None }),
        ("imhex", Host { found: imhex.is_some(), dir: imhex, version: None }),
        ("x64dbg", Host { found: x64.is_some(), dir: x64, version: None }),
        ("ida", Host { found: has_ida, dir: has_ida.then_some(ida_dir), version }),
        (
            "ghidra",
            Host {
                found: ghidra.is_some(),
                version: ghidra.as_deref().and_then(ghidra_version),
                dir: ghidra.map(|g| g.join("Ghidra/Extensions")),
            },
        ),
    ]))
}

fn is_noise(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or("");
    name.starts_with("license") || name.starts_with("readme") || [".md", ".png", ".jpg", ".gif"].iter().any(|e| name.ends_with(e))
}

fn zip_files(archive: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive)?)?;
    let mut out = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i)?;
        let name = file.name()?.replace('\\', "/");
        if !file.is_file() || !hf::safe_relative(&name) {
            continue;
        }
        total += file.size();
        if total > 500_000_000 {
            bail!("the archive is unexpectedly large");
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        out.push((name, bytes));
    }
    Ok(out)
}

pub fn ida_supports(constraint: &str, version: &str) -> bool {
    let parts = |v: &str| -> Vec<u32> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let have = parts(version);
    constraint.split(',').map(str::trim).filter(|c| !c.is_empty()).all(|clause| {
        let want = clause.trim_start_matches(['<', '>', '=', '!', '~']).trim();
        if !want.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return true;
        }
        let want = parts(want);
        let mut mine = have.clone();
        mine.resize(want.len(), 0);
        match clause {
            c if c.starts_with(">=") => mine >= want,
            c if c.starts_with("<=") => mine <= want,
            c if c.starts_with('>') => mine > want,
            c if c.starts_with('<') => mine < want,
            c if c.starts_with("!=") => mine != want,
            _ => mine == want,
        }
    })
}

fn ida_plugin_files(files: &[String]) -> Option<Vec<(usize, String)>> {
    let manifest = files
        .iter()
        .filter(|f| f.rsplit('/').next() == Some("ida-plugin.json"))
        .min_by_key(|f| f.matches('/').count())?;
    let prefix = &manifest[..manifest.len() - "ida-plugin.json".len()];
    Some(files.iter().enumerate().filter_map(|(i, f)| f.strip_prefix(prefix).map(|r| (i, r.to_string()))).collect())
}

fn strip_top(files: &[String]) -> Vec<(usize, String)> {
    let top = files.first().and_then(|f| f.split_once('/')).map(|p| format!("{}/", p.0));
    let shared = top.filter(|t| files.iter().all(|f| f.starts_with(t.as_str())));
    files
        .iter()
        .enumerate()
        .map(|(i, f)| (i, shared.as_deref().and_then(|t| f.strip_prefix(t)).unwrap_or(f).to_string()))
        .collect()
}

fn folder_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect::<String>().trim_matches('.').to_string()
}

async fn fetch(env: &Env, plugin: &ToolPlugin, file: &str, sha: Option<&str>) -> Result<PathBuf> {
    let url = plugin.url.as_deref().filter(|u| u.starts_with("https://")).context("no download address")?;
    let dest = env.data.join("cache").join("plugins").join(&plugin.id).join(file);
    let _ = std::fs::remove_file(&dest);
    hf::download_url(url, &dest, sha, None, &AtomicBool::new(false), |_| {}).await?;
    Ok(dest)
}

async fn plan_download(env: &Env, plugin: &ToolPlugin, host: &Host, root: &Path) -> Result<(Installed, Vec<Planned>)> {
    let version = plugin.version.clone().unwrap_or_else(|| "latest".into());
    let mut planned = Vec::new();
    let verified = match plugin.mode.as_str() {
        "archive" => {
            if let (Some(want), Some(have)) = (&plugin.ida, &host.version) {
                if !ida_supports(want, have) {
                    bail!("no-matching-release: IDA {want}, {have}");
                }
            }
            let sha = plugin.sha256.as_deref().context("no checksum in the index")?;
            let files = zip_files(&fetch(env, plugin, "plugin.zip", Some(sha)).await?)?;
            let names: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
            let layout = ida_plugin_files(&names).context("the archive has no ida-plugin.json")?;
            let folder = root.join(folder_name(&plugin.name));
            planned.extend(layout.into_iter().map(|(i, rel)| Planned { target: folder.join(rel), bytes: files[i].1.clone() }));
            true
        }
        "binja" => {
            let files = zip_files(&fetch(env, plugin, "plugin.zip", None).await?)?;
            let names: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
            let folder = root.join(folder_name(plugin.folder.as_deref().unwrap_or(&plugin.name)));
            planned.extend(strip_top(&names).into_iter().map(|(i, rel)| Planned { target: folder.join(rel), bytes: files[i].1.clone() }));
            false
        }
        "bapp" => {
            let file = fetch(env, plugin, "extension.bapp", None).await?;
            let target = root.join(format!("{}.bapp", folder_name(&plugin.name)));
            planned.push(Planned { target, bytes: std::fs::read(file)? });
            false
        }
        "imhex" => {
            let commit = plugin.commit.clone().context("no pinned commit")?;
            let archive = sources::archive(env, &plugin.repo, &commit).await?;
            let wanted = plugin.paths.first().context("no pattern path")?;
            for (path, bytes) in sources::entries(&archive, "")? {
                if &path == wanted || path.starts_with("includes/") {
                    planned.push(Planned { target: root.join(path), bytes });
                }
            }
            true
        }
        other => bail!("unsupported source {other}"),
    };
    Ok((Installed { version, files: Vec::new(), verified }, planned))
}

pub fn x64dbg_layout(files: &[String]) -> Vec<(usize, String)> {
    let arch_file = |name: &str| {
        let base = name.rsplit('/').next().unwrap_or(name).to_string();
        if base.ends_with(".dp32") {
            Some(format!("x32/plugins/{base}"))
        } else if base.ends_with(".dp64") {
            Some(format!("x64/plugins/{base}"))
        } else {
            None
        }
    };
    for pattern in [r"(?:^|/)x64dbg/(x32|x64)/plugins/(.+)$", r"(?:^|/)(x32|x64)/plugins/(.+)$"] {
        let re = regex::Regex::new(pattern).expect("valid pattern");
        let out: Vec<(usize, String)> = files
            .iter()
            .enumerate()
            .filter_map(|(i, f)| re.captures(f).map(|c| (i, format!("{}/plugins/{}", &c[1], &c[2]))))
            .collect();
        if !out.is_empty() {
            return out;
        }
    }
    files.iter().enumerate().filter_map(|(i, f)| arch_file(f).map(|t| (i, t))).collect()
}

pub fn ida_layout(files: &[String]) -> Vec<(usize, String)> {
    let inside: Vec<(usize, String)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let rest = f.strip_prefix("plugins/").or_else(|| f.split_once("/plugins/").map(|p| p.1))?;
            Some((i, rest.to_string()))
        })
        .collect();
    if !inside.is_empty() {
        return inside;
    }
    files
        .iter()
        .enumerate()
        .filter(|(_, f)| !is_noise(f))
        .map(|(i, f)| (i, f.clone()))
        .collect()
}

struct Planned {
    target: PathBuf,
    bytes: Vec<u8>,
}

async fn release_assets(env: &Env, plugin: &ToolPlugin, pattern: &str) -> Result<(String, Vec<(String, PathBuf, bool)>)> {
    let release: Value = reqwest::Client::builder()
        .user_agent("alsoRE")
        .build()?
        .get(format!("https://api.github.com/repos/{}/releases/latest", plugin.repo))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let tag = release["tag_name"].as_str().unwrap_or("latest").to_string();
    let re = regex::Regex::new(pattern)?;
    let mut out = Vec::new();
    for asset in release["assets"].as_array().into_iter().flatten() {
        let Some(name) = asset["name"].as_str().filter(|n| re.is_match(n) && !n.contains(['/', '\\', ':'])) else {
            continue;
        };
        let url = asset["browser_download_url"].as_str().context("no download link")?;
        let sha = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:"));
        let dest = env.data.join("cache").join("plugins").join(&plugin.id).join(&tag).join(name);
        hf::download_url(url, &dest, sha, None, &AtomicBool::new(false), |_| {}).await?;
        out.push((name.to_string(), dest, sha.is_some()));
    }
    Ok((tag, out))
}

fn single_target(host: &str, name: &str) -> Vec<String> {
    match host {
        "x64dbg" => x64dbg_layout(&[name.to_string()]).into_iter().map(|t| t.1).collect(),
        _ => vec![name.to_string()],
    }
}

async fn plan_asset(env: &Env, plugin: &ToolPlugin, host: &Host, root: &Path) -> Result<(Installed, Vec<Planned>)> {
    let mut pattern = plugin.asset.clone().context("no file pattern")?;
    for (token, what) in [("{IDA}", "ida-version"), ("{GHIDRA}", "ghidra-version")] {
        if pattern.contains(token) {
            let version = host.version.as_deref().with_context(|| format!("missing:{what}"))?;
            pattern = pattern.replace(token, &regex::escape(version));
        }
    }
    let (tag, assets) = release_assets(env, plugin, &pattern).await?;
    if assets.is_empty() {
        bail!("no-matching-release: {tag} has no file for this version");
    }
    let mut record = Installed { version: tag.clone(), files: Vec::new(), verified: assets.iter().all(|a| a.2) };
    let mut planned = Vec::new();
    for (name, path, _) in &assets {
        if name.to_ascii_lowercase().ends_with(".zip") {
            let files = zip_files(path)?;
            let names: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
            let layout = match plugin.host.as_str() {
                "x64dbg" => x64dbg_layout(&names),
                "ida" => ida_layout(&names),
                _ => names.iter().cloned().enumerate().collect(),
            };
            for (i, target) in layout {
                planned.push(Planned { target: root.join(target), bytes: files[i].1.clone() });
            }
        } else {
            for target in single_target(&plugin.host, name) {
                planned.push(Planned { target: root.join(target), bytes: std::fs::read(path)? });
            }
        }
    }
    if let Some(extra) = &plugin.extra {
        let (_, assets) = release_assets(env, plugin, extra).await?;
        for (_, path, verified) in assets {
            record.verified &= verified;
            for (name, bytes) in zip_files(&path)? {
                for arch in ["x32", "x64"] {
                    planned.push(Planned { target: root.join(arch).join("plugins").join(&name), bytes: bytes.clone() });
                }
            }
        }
    }
    Ok((record, planned))
}

async fn plan_source(env: &Env, plugin: &ToolPlugin, root: &Path) -> Result<(Installed, Vec<Planned>)> {
    let commit = plugin.commit.clone().context("no pinned commit")?;
    let archive = sources::archive(env, &plugin.repo, &commit).await?;
    let files = sources::entries(&archive, "")?;
    let mut planned = Vec::new();
    for wanted in &plugin.paths {
        let base = wanted.rsplit('/').next().unwrap_or(wanted);
        for (path, bytes) in &files {
            let target = if path == wanted {
                base.to_string()
            } else if let Some(rest) = path.strip_prefix(wanted).and_then(|r| r.strip_prefix('/')) {
                if wanted == "plugins" {
                    rest.to_string()
                } else {
                    format!("{base}/{rest}")
                }
            } else {
                continue;
            };
            if !is_noise(&target) {
                planned.push(Planned { target: root.join(target), bytes: bytes.clone() });
            }
        }
    }
    let record = Installed { version: commit.chars().take(7).collect(), files: Vec::new(), verified: true };
    Ok((record, planned))
}

fn plan_bundled(plugin: &ToolPlugin, root: &Path) -> Result<(Installed, Vec<Planned>)> {
    if plugin.id != "alsore-toolkit" {
        bail!("this plugin has to be set up by hand");
    }
    let planned = IDA_TOOLKIT.iter().map(|(name, text)| Planned { target: root.join(name), bytes: text.as_bytes().to_vec() }).collect();
    Ok((Installed { version: env!("CARGO_PKG_VERSION").to_string(), files: Vec::new(), verified: true }, planned))
}

fn write_planned(env: &Env, id: &str, mut record: Installed, planned: Vec<Planned>) -> Result<Installed> {
    if planned.is_empty() {
        bail!("nothing in the download matches the expected layout");
    }
    let mut all = installed(env)?;
    let ours = all.get(id).map(|r| r.files.clone()).unwrap_or_default();
    for file in &planned {
        let shared = all.iter().any(|(k, r)| k != id && r.files.contains(&file.target));
        let same = std::fs::read(&file.target).is_ok_and(|old| old == file.bytes);
        if file.target.exists() && !same && !shared && !ours.contains(&file.target) {
            bail!("conflict:{}", file.target.display());
        }
    }
    for file in planned {
        fsx::write_atomic(&file.target, &file.bytes)?;
        record.files.push(file.target);
    }
    record.files.sort();
    record.files.dedup();
    for stale in ours.iter().filter(|f| !record.files.contains(f)) {
        let _ = std::fs::remove_file(stale);
    }
    all.insert(id.to_string(), record.clone());
    fsx::write_json(&record_path(env), &all)?;
    Ok(record)
}

pub async fn install(env: &Env, id: &str) -> Result<Installed> {
    let plugin = catalog()?.into_iter().find(|p| p.id == id).context("unknown plugin")?;
    let hosts = hosts(env)?;
    let host = hosts.get(plugin.host.as_str()).context("unsupported host")?;
    let root = host.dir.clone().with_context(|| format!("missing:{}", plugin.host))?;
    let (record, planned) = match plugin.mode.as_str() {
        "asset" => plan_asset(env, &plugin, host, &root).await?,
        "source" => plan_source(env, &plugin, &root).await?,
        "bundled" => plan_bundled(&plugin, &root)?,
        "archive" | "binja" | "bapp" | "imhex" => plan_download(env, &plugin, host, &root).await?,
        _ => bail!("this plugin has to be set up by hand"),
    };
    write_planned(env, id, record, planned)
}

pub fn remove(env: &Env, id: &str) -> Result<()> {
    let mut all = installed(env)?;
    let Some(record) = all.remove(id) else { return Ok(()) };
    for file in &record.files {
        if all.values().any(|r| r.files.contains(file)) || !file.exists() {
            continue;
        }
        std::fs::remove_file(file).with_context(|| format!("cannot remove {}", file.display()))?;
        let mut dir = file.parent();
        while let Some(d) = dir {
            if matches!(d.file_name().and_then(|n| n.to_str()), Some("plugins" | "Extensions")) || std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
    fsx::write_json(&record_path(env), &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn lays_out_x64dbg_archives() {
        let multi = strings(&["x64dbg/x64/plugins/S.dp64", "x64dbg/x32/plugins/h.dll", "olly/plugins/S.dll"]);
        let out: Vec<String> = x64dbg_layout(&multi).into_iter().map(|t| t.1).collect();
        assert_eq!(out, ["x64/plugins/S.dp64", "x32/plugins/h.dll"]);
        let flat = strings(&["a/Check.dp32", "a/readme.md", "Check.dp64"]);
        let out: Vec<String> = x64dbg_layout(&flat).into_iter().map(|t| t.1).collect();
        assert_eq!(out, ["x32/plugins/Check.dp32", "x64/plugins/Check.dp64"]);
    }

    #[test]
    fn lays_out_ida_archives() {
        let nested = strings(&["x/plugins/a.py", "x/plugins/a/b.py", "x/README.md"]);
        assert_eq!(ida_layout(&nested).len(), 2);
        let flat = strings(&["CI64.dll", "LICENSE", "doc.png"]);
        assert_eq!(ida_layout(&flat), vec![(0, "CI64.dll".to_string())]);
    }

    #[test]
    fn install_records_and_removes_only_its_files() {
        let env = crate::paths::temp_env("toolplugins");
        let root = env.home.join("plugins");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("theirs.py"), "x").unwrap();
        let blocked = vec![Planned { target: root.join("theirs.py"), bytes: b"ours".to_vec() }];
        assert!(write_planned(&env, "p", Installed::default(), blocked).is_err());
        let planned = vec![Planned { target: root.join("sub/a.py"), bytes: b"a".to_vec() }];
        write_planned(&env, "p", Installed::default(), planned).unwrap();
        remove(&env, "p").unwrap();
        assert!(!root.join("sub").exists() && root.join("theirs.py").exists());
    }

    #[test]
    fn catalog_is_consistent() {
        let all = catalog().unwrap();
        assert!(all.len() > 1000);
        let ids: std::collections::BTreeSet<&str> = all.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids.len(), all.len(), "duplicate id");
        for p in &all {
            assert!(p.description.contains_key("en"), "{}", p.id);
            match p.mode.as_str() {
                "asset" => regex::Regex::new(p.asset.as_deref().unwrap().replace("{IDA}", "1").replace("{GHIDRA}", "1").as_str()).map(|_| ()).unwrap(),
                "source" | "imhex" => assert!(p.commit.is_some() && !p.paths.is_empty()),
                "archive" => assert!(p.sha256.is_some() && p.url.as_deref().unwrap().starts_with("https://")),
                "bundled" => assert!(p.repo == "papiniz/alsoRE"),
                "binja" | "bapp" => assert!(p.url.as_deref().unwrap().starts_with("https://")),
                mode => assert_eq!(mode, "guide"),
            }
        }
    }

    #[test]
    fn checks_ida_versions_and_finds_the_plugin_folder() {
        assert!(ida_supports(">=9.0", "9.4"));
        assert!(!ida_supports("==9.5", "9.4"));
        assert!(ida_supports(">=8.3,<9.5", "9.4"));
        assert!(ida_supports("", "9.4"));
        let files = strings(&["r-abc/README.md", "r-abc/src/ida-plugin.json", "r-abc/src/p.py"]);
        let out: Vec<String> = ida_plugin_files(&files).unwrap().into_iter().map(|t| t.1).collect();
        assert_eq!(out, ["ida-plugin.json", "p.py"]);
        assert_eq!(strip_top(&strings(&["a/x", "a/y/z"])), vec![(0, "x".into()), (1, "y/z".into())]);
    }
}
