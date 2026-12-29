use crate::models::{RemoteTreeEntry, RepoInfo, RepoSettings, WorkflowRunInfo};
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

fn parse_repo_settings(v: &Value, fallback_full_name: &str) -> RepoSettings {
    let topics = v
        .get("topics")
        .and_then(|t| t.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();

    RepoSettings {
        full_name: v
            .get("full_name")
            .and_then(|s| s.as_str())
            .unwrap_or(fallback_full_name)
            .to_string(),
        description: v
            .get("description")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        homepage: v
            .get("homepage")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        private: v.get("private").and_then(|b| b.as_bool()).unwrap_or(false),
        default_branch: v
            .get("default_branch")
            .and_then(|s| s.as_str())
            .unwrap_or("main")
            .to_string(),
        topics,
        has_issues: v.get("has_issues").and_then(|b| b.as_bool()).unwrap_or(true),
        has_wiki: v.get("has_wiki").and_then(|b| b.as_bool()).unwrap_or(true),
        has_projects: v
            .get("has_projects")
            .and_then(|b| b.as_bool())
            .unwrap_or(true),
    }
}

fn percent_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(hex_upper(b >> 4));
                out.push(hex_upper(b & 0x0F));
            }
        }
    }
    out
}

fn encode_repo_path(path: &str) -> String {
    path.trim_start_matches('/')
        .split('/')
        .map(percent_encode_component)
        .collect::<Vec<_>>()
        .join("/")
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => '0',
    }
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64_TABLE[(n & 0x3F) as usize] as char);
    }
    let rem = chunks.remainder();
    if rem.len() == 1 {
        let n = (rem[0] as u32) << 16;
        out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem.len() == 2 {
        let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
        out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push('=');
    }
    out
}

fn base64_decode_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn base64_decode(input: &str) -> Result<Vec<u8>> {
    let filtered: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if filtered.is_empty() {
        return Ok(Vec::new());
    }
    if filtered.len() % 4 != 0 {
        bail!("Invalid base64 length: {}", filtered.len());
    }
    let mut out = Vec::with_capacity(filtered.len() / 4 * 3);
    for (i, chunk) in filtered.chunks_exact(4).enumerate() {
        let is_last = i + 1 == filtered.len() / 4;
        let a = base64_decode_val(chunk[0])
            .with_context(|| format!("Invalid base64 character at offset {}", i * 4))?;
        let b = base64_decode_val(chunk[1])
            .with_context(|| format!("Invalid base64 character at offset {}", i * 4 + 1))?;

        let c_pad = chunk[2] == b'=';
        let d_pad = chunk[3] == b'=';

        if c_pad && !d_pad {
            bail!("Invalid base64 padding at offset {}", i * 4 + 2);
        }
        if (c_pad || d_pad) && !is_last {
            bail!("Unexpected base64 padding before end at offset {}", i * 4);
        }

        if c_pad && d_pad {
            let n = ((a as u32) << 18) | ((b as u32) << 12);
            out.push((n >> 16) as u8);
        } else if d_pad {
            let c = base64_decode_val(chunk[2])
                .with_context(|| format!("Invalid base64 character at offset {}", i * 4 + 2))?;
            let n = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6);
            out.push((n >> 16) as u8);
            out.push((n >> 8) as u8);
        } else {
            let c = base64_decode_val(chunk[2])
                .with_context(|| format!("Invalid base64 character at offset {}", i * 4 + 2))?;
            let d = base64_decode_val(chunk[3])
                .with_context(|| format!("Invalid base64 character at offset {}", i * 4 + 3))?;
            let n = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
            out.push((n >> 16) as u8);
            out.push((n >> 8) as u8);
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// List all files and directories in a repository tree recursively.
pub fn list_repo_tree(
    token: &str,
    full_name: &str,
    git_ref: &str,
) -> Result<Vec<RemoteTreeEntry>> {
    let client = build_client(token)?;
    let encoded_ref = percent_encode_component(git_ref);
    let url = format!("{API_BASE}/repos/{full_name}/git/trees/{encoded_ref}?recursive=1");
    let resp = client
        .get(url)
        .send()
        .context("Failed to fetch repository tree")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to list repo tree ({status}): {body}");
    }

    let val: Value = resp.json()?;
    let mut entries = Vec::new();
    if let Some(arr) = val.get("tree").and_then(|v| v.as_array()) {
        for item in arr {
            let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if item_type != "tree" && item_type != "blob" {
                continue;
            }
            let Some(path) = item.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            let sha = item
                .get("sha")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let size = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            entries.push(RemoteTreeEntry {
                path: path.to_string(),
                is_dir: item_type == "tree",
                sha,
                size,
            });
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

/// Read a remote file's UTF-8 content and blob SHA via the GitHub Contents API.
pub fn get_remote_file(
    token: &str,
    full_name: &str,
    path: &str,
    git_ref: &str,
) -> Result<(String, String)> {
    let client = build_client(token)?;
    let encoded_path = encode_repo_path(path);
    let encoded_ref = percent_encode_component(git_ref);
    let url = format!("{API_BASE}/repos/{full_name}/contents/{encoded_path}?ref={encoded_ref}");
    let resp = client
        .get(url)
        .send()
        .context("Failed to fetch remote file")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to get remote file ({status}): {body}");
    }

    let val: Value = resp.json()?;
    if val.is_array() {
        bail!("Path '{path}' is a directory, not a file");
    }

    let sha = val
        .get("sha")
        .and_then(|v| v.as_str())
        .context("Missing 'sha' in GitHub Contents API response")?
        .to_string();

    let encoded_content = val
        .get("content")
        .and_then(|v| v.as_str())
        .context("Missing 'content' in GitHub Contents API response")?;

    let decoded = base64_decode(encoded_content)
        .context("Failed to decode base64 file content from GitHub")?;
    let utf8_content = String::from_utf8(decoded)
        .context("Remote file content is not valid UTF-8")?;

    Ok((utf8_content, sha))
}

/// Create or update a remote file via the GitHub Contents API, returning the new blob SHA.
pub fn put_remote_file(
    token: &str,
    full_name: &str,
    path: &str,
    content: &str,
    message: &str,
    branch: &str,
    sha: Option<&str>,
) -> Result<String> {
    let client = build_client(token)?;
    let encoded_path = encode_repo_path(path);
    let url = format!("{API_BASE}/repos/{full_name}/contents/{encoded_path}");

    let mut payload = json!({
        "message": message,
        "content": base64_encode(content.as_bytes()),
        "branch": branch,
    });
    if let Some(existing_sha) = sha {
        if !existing_sha.is_empty() {
            payload["sha"] = Value::String(existing_sha.to_string());
        }
    }

    let resp = client
        .put(url)
        .json(&payload)
        .send()
        .context("Failed to save remote file")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to update remote file ({status}): {body}");
    }

    let val: Value = resp.json()?;
    let new_sha = val
        .get("content")
        .and_then(|c| c.get("sha"))
        .and_then(|s| s.as_str())
        .context("Missing new blob 'sha' in GitHub Contents API response")?
        .to_string();

    Ok(new_sha)
}

/// Delete a remote file via the GitHub Contents API.
pub fn delete_remote_file(
    token: &str,
    full_name: &str,
    path: &str,
    message: &str,
    branch: &str,
    sha: &str,
) -> Result<()> {
    let client = build_client(token)?;
    let encoded_path = encode_repo_path(path);
    let url = format!("{API_BASE}/repos/{full_name}/contents/{encoded_path}");

    let payload = json!({
        "message": message,
        "sha": sha,
        "branch": branch,
    });

    let resp = client
        .delete(url)
        .json(&payload)
        .send()
        .context("Failed to delete remote file")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to delete remote file ({status}): {body}");
    }

    Ok(())
}

/// Fetch repository metadata, topics, and feature toggles.
pub fn get_repo_settings(token: &str, full_name: &str) -> Result<RepoSettings> {
    let client = build_client(token)?;
    let resp = client
        .get(format!("{API_BASE}/repos/{full_name}"))
        .send()
        .context("Failed to fetch repository settings")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to get repo settings ({status}): {body}");
    }

    let val: Value = resp.json()?;
    Ok(parse_repo_settings(&val, full_name))
}

/// Update repository metadata/toggles (PATCH) and topics (PUT).
pub fn update_repo_settings(token: &str, settings: &RepoSettings) -> Result<RepoSettings> {
    let client = build_client(token)?;
    let payload = json!({
        "description": settings.description,
        "homepage": settings.homepage,
        "private": settings.private,
        "default_branch": settings.default_branch,
        "has_issues": settings.has_issues,
        "has_wiki": settings.has_wiki,
        "has_projects": settings.has_projects,
    });

    let resp = client
        .patch(format!("{API_BASE}/repos/{}", settings.full_name))
        .json(&payload)
        .send()
        .context("Failed to update repository settings")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to update repo settings ({status}): {body}");
    }

    let val: Value = resp.json()?;
    let mut updated = parse_repo_settings(&val, &settings.full_name);

    let topics_payload = json!({
        "names": settings.topics,
    });
    let topics_resp = client
        .put(format!("{API_BASE}/repos/{}/topics", settings.full_name))
        .json(&topics_payload)
        .send()
        .context("Failed to update repository topics")?;

    if !topics_resp.status().is_success() {
        let status = topics_resp.status();
        let body = topics_resp.text().unwrap_or_default();
        bail!("Failed to update repo topics ({status}): {body}");
    }

    let topics_val: Value = topics_resp.json()?;
    if let Some(arr) = topics_val.get("names").and_then(|v| v.as_array()) {
        updated.topics = arr
            .iter()
            .filter_map(|item| item.as_str().map(String::from))
            .collect();
    } else {
        updated.topics = settings.topics.clone();
    }

    Ok(updated)
}

/// List recent GitHub Actions workflow runs for a repository.
pub fn list_workflow_runs(
    token: &str,
    full_name: &str,
    per_page: usize,
) -> Result<Vec<WorkflowRunInfo>> {
    let client = build_client(token)?;
    let url = format!("{API_BASE}/repos/{full_name}/actions/runs?per_page={per_page}");
    let resp = client
        .get(url)
        .send()
        .context("Failed to fetch workflow runs")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to list workflow runs ({status}): {body}");
    }

    let val: Value = resp.json()?;
    let mut runs = Vec::new();
    if let Some(arr) = val.get("workflow_runs").and_then(|v| v.as_array()) {
        for item in arr {
            let Some(id) = item.get("id").and_then(|v| v.as_u64()) else {
                continue;
            };
            let name = item
                .get("name")
                .or_else(|| item.get("display_title"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let status = item
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let conclusion = item
                .get("conclusion")
                .and_then(|v| v.as_str())
                .map(String::from);
            let head_branch = item
                .get("head_branch")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let html_url = item
                .get("html_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let updated_at = item
                .get("updated_at")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            runs.push(WorkflowRunInfo {
                id,
                name,
                status,
                conclusion,
                head_branch,
                html_url,
                updated_at,
            });
        }
    }
    Ok(runs)
}

/// Trigger a rerun of a GitHub Actions workflow run.
pub fn rerun_workflow_run(token: &str, full_name: &str, run_id: u64) -> Result<()> {
    let client = build_client(token)?;
    let url = format!("{API_BASE}/repos/{full_name}/actions/runs/{run_id}/rerun");
    let resp = client
        .post(url)
        .send()
        .context("Failed to trigger workflow rerun")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        bail!("Failed to rerun workflow ({status}): {body}");
    }

    Ok(())
}

