use crate::models::RepoInfo;
use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, USER_AGENT};
use serde_json::{json, Value};

const API_BASE: &str = "https://api.github.com";

fn build_client(token: &str) -> Result<Client> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static("GitPush-Studio/0.1"));
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    let auth_val = format!("Bearer {}", token.trim());
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_str(&auth_val).context("Invalid characters in GitHub token")?,
    );
    headers.insert(
        "X-GitHub-Api-Version",
        HeaderValue::from_static("2022-11-28"),
    );

    Client::builder()
        .default_headers(headers)
        .build()
        .context("Failed to initialize HTTP client")
}

/// Verify GitHub PAT and return (username, oauth_scopes).
pub fn verify_token(token: &str) -> Result<(String, Vec<String>)> {
    let client = build_client(token)?;
    let resp = client
        .get(format!("{API_BASE}/user"))
        .send()
        .context("Failed to connect to GitHub API")?;

    let scopes = resp
        .headers()
        .get("x-oauth-scopes")
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            s.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| vec!["fine-grained".to_string()]);

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("GitHub authentication failed ({status}): {body}");
    }

    let user: Value = resp.json()?;
    let login = user
        .get("login")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    Ok((login, scopes))
}

/// Fetch authenticated user's accessible repositories (sorted by recently updated).
pub fn list_repos(token: &str) -> Result<Vec<RepoInfo>> {
    let client = build_client(token)?;
    let mut repos = Vec::new();
    for page in 1..=20 {
        let resp = client
            .get(format!("{API_BASE}/user/repos?per_page=100&sort=updated&page={page}"))
            .send()
            .context("Failed to fetch repositories")?;
        if !resp.status().is_success() {
            bail!("Failed to list repositories ({})", resp.status());
        }
        let arr: Vec<Value> = resp.json()?;
        let last = arr.len() < 100;
        repos.extend(arr.into_iter().filter_map(parse_repo));
        if last {
            break;
        }
    }
    Ok(repos)
}

pub fn create_repo(
    token: &str,
    name: &str,
    description: &str,
    private: bool,
) -> Result<RepoInfo> {
    let client = build_client(token)?;
    let payload = json!({
        "name": name.trim(),
        "description": description.trim(),
        "private": private,
        "auto_init": false
    });
    let resp = client
        .post(format!("{API_BASE}/user/repos"))
        .json(&payload)
        .send()
        .context("Failed to create repository")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Create repo failed ({status}): {body}");
    }

    let val: Value = resp.json()?;
    parse_repo(val).context("Unexpected repository response format")
}

pub fn list_branches(token: &str, full_name: &str) -> Result<Vec<String>> {
    let client = build_client(token)?;
    let resp = client
        .get(format!("{API_BASE}/repos/{full_name}/branches?per_page=100"))
        .send()
        .context("Failed to fetch branches")?;

    if !resp.status().is_success() {
        return Ok(vec!["main".to_string()]);
    }

    let arr: Vec<Value> = resp.json()?;
    let branches: Vec<String> = arr
        .into_iter()
        .filter_map(|v| v.get("name").and_then(|n| n.as_str()).map(String::from))
        .collect();
    if branches.is_empty() {
        Ok(vec!["main".to_string()])
    } else {
        Ok(branches)
    }
}

pub fn create_pull_request(
    token: &str,
    full_name: &str,
    title: &str,
    head: &str,
    base: &str,
    body: &str,
) -> Result<String> {
    let client = build_client(token)?;
    let payload = json!({
        "title": title,
        "head": head,
        "base": base,
        "body": body,
    });
    let resp = client
        .post(format!("{API_BASE}/repos/{full_name}/pulls"))
        .json(&payload)
        .send()
        .context("Failed to create Pull Request")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        bail!("PR creation failed ({status}): {text}");
    }

    let val: Value = resp.json()?;
    let url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("Pull Request created")
        .to_string();
    Ok(url)
}

pub fn create_release(
    token: &str,
    full_name: &str,
    tag_name: &str,
    name: &str,
    body: &str,
) -> Result<String> {
    let client = build_client(token)?;
    let payload = json!({
        "tag_name": tag_name.trim(),
        "name": name.trim(),
        "body": body.trim(),
        "draft": false,
        "prerelease": false
    });
    let resp = client
        .post(format!("{API_BASE}/repos/{full_name}/releases"))
        .json(&payload)
        .send()
        .context("Failed to publish release")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        bail!("Release creation failed ({status}): {text}");
    }

    let val: Value = resp.json()?;
    let url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("Release created")
        .to_string();
    Ok(url)
}

fn parse_repo(v: Value) -> Option<RepoInfo> {
    Some(RepoInfo {
        name: v.get("name")?.as_str()?.to_string(),
        full_name: v.get("full_name")?.as_str()?.to_string(),
        default_branch: v
            .get("default_branch")
            .and_then(|s| s.as_str())
            .unwrap_or("main")
            .to_string(),
        private: v.get("private").and_then(|b| b.as_bool()).unwrap_or(false),
        clone_url: v.get("clone_url")?.as_str()?.to_string(),
        html_url: v
            .get("html_url")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        description: v
            .get("description")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
    })
}
