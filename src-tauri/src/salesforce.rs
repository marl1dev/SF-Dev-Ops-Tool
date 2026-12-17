use crate::{
    credentials::{self, OrgCredentials},
    database::Database,
    error::{AppError, Result},
    models::{Comparison, MetadataComponent, Org, TestLevel},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::sleep};
use walkdir::WalkDir;

const API_VERSION: &str = "61.0";

#[derive(Clone)]
pub struct SalesforceService {
    client: reqwest::Client,
    cli_path: String,
}

impl Default for SalesforceService {
    fn default() -> Self {
        Self {
            client: reqwest::Client::new(),
            cli_path: std::env::var("RELAY_SF_CLI_PATH").unwrap_or_else(|_| "sf".into()),
        }
    }
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    instance_url: String,
    #[serde(default)]
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct CliEnvelope {
    #[serde(default)]
    status: i64,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

impl SalesforceService {
    pub async fn access_token(&self, db: &Database, org: &Org) -> Result<String> {
        let credentials = credentials::load(&org.id)?;
        let still_valid = org
            .token_expires_at
            .map(|expiry| expiry > Utc::now() + chrono::Duration::minutes(5))
            .unwrap_or(true);
        if still_valid {
            return Ok(credentials.access_token);
        }
        let refresh_token = credentials.refresh_token.ok_or_else(|| {
            AppError::Validation(format!(
                "The session for {} expired. Reconnect the org.",
                org.name
            ))
        })?;
        let response = self
            .client
            .post(format!("{}/services/oauth2/token", org.instance_url))
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", org.oauth_client_id.as_str()),
                ("refresh_token", refresh_token.as_str()),
            ])
            .send()
            .await?;
        let response = error_for_status(response).await?;
        let token: TokenResponse = response.json().await?;
        let mut updated_org = org.clone();
        updated_org.token_expires_at =
            Some(Utc::now() + chrono::Duration::seconds(token.expires_in.unwrap_or(7200)));
        credentials::save(
            &org.id,
            &OrgCredentials {
                access_token: token.access_token.clone(),
                refresh_token: token.refresh_token.or(Some(refresh_token)),
            },
        )?;
        db.upsert_org(&updated_org)?;
        Ok(token.access_token)
    }

    async fn authenticate_cli(&self, db: &Database, org: &Org) -> Result<()> {
        let token = self.access_token(db, org).await?;
        let output = Command::new(&self.cli_path)
            .args([
                "org",
                "login",
                "access-token",
                "--alias",
                &org.alias,
                "--instance-url",
                &org.instance_url,
                "--no-prompt",
                "--json",
            ])
            .env("SF_ACCESS_TOKEN", token)
            .env("SF_NO_UPDATE_NOTIFIER", "true")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await?;
        if output.status.success() {
            Ok(())
        } else {
            Err(AppError::Salesforce(clean_output(&output.stderr)))
        }
    }

    async fn run_cli(&self, db: &Database, org: &Org, args: &[String]) -> Result<Value> {
        self.authenticate_cli(db, org).await?;
        let output = Command::new(&self.cli_path)
            .args(args)
            .env("SF_NO_UPDATE_NOTIFIER", "true")
            .env("SF_JSON_TO_STDOUT", "true")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await?;
        let stdout = clean_output(&output.stdout);
        let stderr = clean_output(&output.stderr);
        let envelope: CliEnvelope = serde_json::from_str(&stdout)
            .map_err(|_| AppError::Salesforce(if stderr.is_empty() { stdout } else { stderr }))?;
        if !output.status.success() || envelope.status != 0 {
            return Err(AppError::Salesforce(
                envelope.message.or(envelope.name).unwrap_or(stderr),
            ));
        }
        Ok(envelope.result)
    }

    pub fn write_manifest(directory: &Path, components: &[MetadataComponent]) -> Result<PathBuf> {
        let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for component in components {
            groups
                .entry(&component.metadata_type)
                .or_default()
                .push(&component.name);
        }
        let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Package xmlns=\"http://soap.sforce.com/2006/04/metadata\">\n");
        for (metadata_type, members) in groups {
            xml.push_str("  <types>\n");
            for member in members {
                xml.push_str(&format!("    <members>{}</members>\n", escape_xml(member)));
            }
            xml.push_str(&format!(
                "    <name>{}</name>\n  </types>\n",
                escape_xml(metadata_type)
            ));
        }
        xml.push_str(&format!("  <version>{API_VERSION}</version>\n</Package>\n"));
        std::fs::create_dir_all(directory)?;
        let path = directory.join("package.xml");
        std::fs::write(&path, xml)?;
        std::fs::write(directory.join("sfdx-project.json"), serde_json::json!({
            "packageDirectories": [{ "path": "source", "default": true }], "sourceApiVersion": API_VERSION
        }).to_string())?;
        Ok(path)
    }

    pub async fn retrieve(
        &self,
        db: &Database,
        org: &Org,
        workspace: &Path,
        output: &Path,
        components: &[MetadataComponent],
    ) -> Result<Value> {
        let manifest = Self::write_manifest(workspace, components)?;
        std::fs::create_dir_all(output)?;
        self.run_cli(
            db,
            org,
            &[
                "project".into(),
                "retrieve".into(),
                "start".into(),
                "--manifest".into(),
                manifest.to_string_lossy().into_owned(),
                "--target-org".into(),
                org.alias.clone(),
                "--output-dir".into(),
                output.to_string_lossy().into_owned(),
                "--wait".into(),
                "30".into(),
                "--json".into(),
            ],
        )
        .await
    }

    pub async fn deploy(
        &self,
        db: &Database,
        org: &Org,
        source: &Path,
        test_level: TestLevel,
        tests: &[String],
        check_only: bool,
    ) -> Result<String> {
        let mut args = vec![
            "project".into(),
            "deploy".into(),
            "start".into(),
            "--source-dir".into(),
            source.to_string_lossy().into_owned(),
            "--target-org".into(),
            org.alias.clone(),
            "--test-level".into(),
            test_level.as_cli_arg().into(),
            "--async".into(),
            "--json".into(),
        ];
        if check_only {
            args.push("--dry-run".into());
        }
        if test_level == TestLevel::RunSpecifiedTests {
            args.push("--tests".into());
            args.extend(tests.iter().cloned());
        }
        let result = self.run_cli(db, org, &args).await?;
        result
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                AppError::Salesforce(format!(
                    "Deploy started but no job id was returned: {result}"
                ))
            })
    }

    pub async fn wait_for_deploy(&self, db: &Database, org: &Org, job_id: &str) -> Result<Value> {
        for _ in 0..360 {
            let result = self
                .run_cli(
                    db,
                    org,
                    &[
                        "project".into(),
                        "deploy".into(),
                        "report".into(),
                        "--job-id".into(),
                        job_id.into(),
                        "--target-org".into(),
                        org.alias.clone(),
                        "--json".into(),
                    ],
                )
                .await?;
            let status = result
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("InProgress");
            if matches!(
                status,
                "Succeeded" | "Failed" | "Canceled" | "SucceededPartial"
            ) {
                if status == "Succeeded" {
                    return Ok(result);
                }
                return Err(AppError::Salesforce(format_deploy_errors(&result)));
            }
            sleep(Duration::from_secs(5)).await;
        }
        Err(AppError::Salesforce(
            "Deployment polling exceeded 30 minutes; the Salesforce job may still be running"
                .into(),
        ))
    }

    pub async fn tooling_query(&self, db: &Database, org: &Org, query: &str) -> Result<Value> {
        if !query
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("select")
        {
            return Err(AppError::Validation(
                "Only read-only SELECT queries are allowed".into(),
            ));
        }
        let token = self.access_token(db, org).await?;
        let response = self
            .client
            .get(format!(
                "{}/services/data/v{API_VERSION}/tooling/query",
                org.instance_url
            ))
            .bearer_auth(token)
            .query(&[("q", query)])
            .send()
            .await?;
        Ok(error_for_status(response).await?.json().await?)
    }

    pub async fn list_metadata(
        &self,
        db: &Database,
        org: &Org,
        metadata_type: &str,
    ) -> Result<Vec<String>> {
        if !metadata_type
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
        {
            return Err(AppError::Validation("Invalid metadata type".into()));
        }
        let result = self
            .run_cli(
                db,
                org,
                &[
                    "org".into(),
                    "list".into(),
                    "metadata".into(),
                    "--metadata-type".into(),
                    metadata_type.into(),
                    "--target-org".into(),
                    org.alias.clone(),
                    "--json".into(),
                ],
            )
            .await?;
        let values = result
            .as_array()
            .or_else(|| result.get("records").and_then(Value::as_array))
            .cloned()
            .unwrap_or_default();
        let mut names: Vec<String> = values
            .iter()
            .filter_map(|item| {
                item.get("fullName")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    }

    pub async fn compare(
        &self,
        db: &Database,
        source: &Org,
        target: &Org,
        components: &[MetadataComponent],
    ) -> Result<Vec<Comparison>> {
        let workspace = tempfile::tempdir()?;
        let source_dir = workspace.path().join("source");
        let target_dir = workspace.path().join("target");
        self.retrieve(db, source, workspace.path(), &source_dir, components)
            .await?;
        self.retrieve(db, target, workspace.path(), &target_dir, components)
            .await?;
        compare_directories(&source_dir, &target_dir)
    }
}

pub fn compare_directories(source: &Path, target: &Path) -> Result<Vec<Comparison>> {
    let source_files = hash_directory(source)?;
    let target_files = hash_directory(target)?;
    let mut paths = source_files
        .keys()
        .chain(target_files.keys())
        .cloned()
        .collect::<Vec<_>>();
    paths.sort();
    paths.dedup();
    Ok(paths
        .into_iter()
        .map(|path| {
            let source_hash = source_files.get(&path);
            let target_hash = target_files.get(&path);
            let status = match (source_hash, target_hash) {
                (Some(_), None) => "added",
                (None, Some(_)) => "removed",
                (Some(left), Some(right)) if left != right => "changed",
                _ => "unchanged",
            };
            let metadata_type = path.split('/').next().unwrap_or("Metadata").to_string();
            Comparison {
                metadata_type,
                name: path,
                status: status.into(),
                source_hash: source_hash.cloned(),
                target_hash: target_hash.cloned(),
            }
        })
        .collect())
}

fn hash_directory(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    if !root.exists() {
        return Ok(result);
    }
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_file())
    {
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| AppError::Internal(error.to_string()))?;
        let relative = relative.to_string_lossy().replace('\\', "/");
        if relative == "package.xml" {
            continue;
        }
        let digest = Sha256::digest(std::fs::read(entry.path())?);
        result.insert(
            relative,
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, digest),
        );
    }
    Ok(result)
}

fn format_deploy_errors(result: &Value) -> String {
    let details = result
        .pointer("/details/componentFailures")
        .or_else(|| result.pointer("/deployResult/details/componentFailures"));
    if let Some(failures) = details.and_then(Value::as_array) {
        return failures
            .iter()
            .map(|failure| {
                format!(
                    "{} {}: {}",
                    failure
                        .get("componentType")
                        .and_then(Value::as_str)
                        .unwrap_or("Component"),
                    failure
                        .get("fullName")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown"),
                    failure
                        .get("problem")
                        .and_then(Value::as_str)
                        .unwrap_or("Deployment failed")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    serde_json::to_string_pretty(result).unwrap_or_else(|_| "Deployment failed".into())
}

async fn error_for_status(response: reqwest::Response) -> Result<reqwest::Response> {
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    Err(AppError::Salesforce(format!("HTTP {status}: {body}")))
}

fn clean_output(output: &[u8]) -> String {
    String::from_utf8_lossy(output).trim().to_string()
}
fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_identifies_add_remove_and_change() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let target = temp.path().join("target");
        std::fs::create_dir_all(source.join("classes")).unwrap();
        std::fs::create_dir_all(target.join("classes")).unwrap();
        std::fs::write(source.join("classes/New.cls"), "new").unwrap();
        std::fs::write(source.join("classes/Changed.cls"), "source").unwrap();
        std::fs::write(target.join("classes/Changed.cls"), "target").unwrap();
        std::fs::write(target.join("classes/Old.cls"), "old").unwrap();
        let comparisons = compare_directories(&source, &target).unwrap();
        assert_eq!(
            comparisons
                .iter()
                .find(|item| item.name.ends_with("New.cls"))
                .unwrap()
                .status,
            "added"
        );
        assert_eq!(
            comparisons
                .iter()
                .find(|item| item.name.ends_with("Old.cls"))
                .unwrap()
                .status,
            "removed"
        );
        assert_eq!(
            comparisons
                .iter()
                .find(|item| item.name.ends_with("Changed.cls"))
                .unwrap()
                .status,
            "changed"
        );
    }
}
