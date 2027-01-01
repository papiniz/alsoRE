use crate::catalog::{Remote, SkillItem};
use crate::{hf, Env};
use anyhow::{bail, Context, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const MAX_FILE: u64 = 1_000_000;

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent("alsoRE")
        .timeout(std::time::Duration::from_secs(60))
        .build()?)
}

pub async fn archive(env: &Env, repo: &str, commit: &str) -> Result<PathBuf> {
    if !hf::valid_repo(repo) || commit.len() < 7 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("invalid repository reference");
    }
    let dest = env.data.join("cache").join(format!("{}_{commit}.zip", repo.replace('/', "_")));
    let url = format!("https://codeload.github.com/{repo}/zip/{commit}");
    hf::download_url(&url, &dest, None, None, &AtomicBool::new(false), |_| {}).await?;
    Ok(dest)
}

pub fn entries(archive: &Path, folder: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive)?)?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i)?;
        if !file.is_file() || file.size() > MAX_FILE * 8 {
            continue;
        }
        let name = file.name()?.to_string();
        let Some((_, path)) = name.split_once('/') else { continue };
        let rel = if folder.is_empty() {
            path
        } else {
            match path.strip_prefix(folder).and_then(|r| r.strip_prefix('/')) {
                Some(rel) => rel,
                None => continue,
            }
        };
        if !hf::safe_relative(rel) {
            continue;
        }
        let rel = rel.to_string();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        out.push((rel, bytes));
        if out.len() > 2000 {
            bail!("the folder has too many files");
        }
    }
    Ok(out)
}

pub async fn load_skill(env: &Env, skill: &mut SkillItem) -> Result<()> {
    let Some(Remote { repo, commit, path, .. }) = skill.remote.clone() else { return Ok(()) };
    let zip = archive(env, &repo, &commit).await?;
    let files = entries(&zip, &path)?;
    skill.files = files
        .into_iter()
        .filter(|(_, b)| b.len() as u64 <= MAX_FILE)
        .filter_map(|(p, b)| String::from_utf8(b).ok().map(|t| (p, t.replace("\r\n", "\n"))))
        .collect();
    if !skill.files.iter().any(|(p, _)| p == "SKILL.md") {
        bail!("the skill has no SKILL.md at that commit");
    }
    Ok(())
}

pub async fn preview(skill: &SkillItem) -> Result<String> {
    if let Some((_, text)) = skill.files.iter().find(|(p, _)| p == "SKILL.md") {
        return Ok(text.clone());
    }
    let r = skill.remote.as_ref().context("no source")?;
    let url = format!("https://raw.githubusercontent.com/{}/{}/{}/SKILL.md", r.repo, r.commit, r.path);
    Ok(client()?.get(url).send().await?.error_for_status()?.text().await?)
}
