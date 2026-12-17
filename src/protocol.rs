use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;

use crate::model::{ReflectFilters, ReflectScopeKind, SourceMessage, SourceSession};

#[derive(Clone, Debug)]
pub struct ReflectArgs {
    pub scope_kind: ReflectScopeKind,
    pub source: Option<String>,
    pub time: Option<String>,
    pub project: Option<String>,
    pub repo: Option<String>,
}

impl Default for ReflectArgs {
    fn default() -> Self {
        Self {
            scope_kind: ReflectScopeKind::Project,
            source: None,
            time: None,
            project: None,
            repo: None,
        }
    }
}

impl ReflectArgs {
    pub fn filters(&self) -> ReflectFilters {
        ReflectFilters {
            scope_kind: self.scope_kind,
            sources: self
                .source
                .as_ref()
                .map(|source| source.split(',').map(|value| value.trim().to_string()).collect()),
            time_range: self.time.clone().unwrap_or_else(|| "All".to_string()),
            directory: self.project.clone(),
            repo: self.repo.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RecallClient {
    bin: PathBuf,
}

impl RecallClient {
    pub fn from_env() -> Self {
        let bin = std::env::var_os("RECALL_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("recall"));
        Self { bin }
    }

    pub fn current_scope(&self) -> Result<serde_json::Value> {
        let args = vec!["info".to_string(), "--format".to_string(), "json".to_string()];
        let output = self.run(&args)?;
        let info: serde_json::Value = serde_json::from_str(&ensure_success("info", &args, output)?)
            .context("Recall info did not return JSON")?;
        if info["protocol_version"] != 2
            || !info.get("scope").is_some_and(|scope| scope.is_object() || scope.is_null())
        {
            return Err(anyhow!(
                "Recall info must return a protocol 2 scope; rebuild or upgrade Recall"
            ));
        }
        Ok(info["scope"].clone())
    }

    pub fn sync(&self, args: &ReflectArgs) -> Result<()> {
        let mut command_args = vec!["sync".to_string()];
        push_optional_arg(&mut command_args, "--project", scope_selector(args));
        push_optional_arg(&mut command_args, "--source", args.source.as_deref());

        let output = self.run(&command_args)?;
        ensure_success("sync", &command_args, output).map(|_| ())
    }

    fn export_args(args: &ReflectArgs) -> Vec<String> {
        let mut command_args = vec![
            "export".to_string(),
            "--limit".to_string(),
            "0".to_string(),
            "--include".to_string(),
            "metadata,messages".to_string(),
        ];
        push_optional_arg(&mut command_args, "--project", scope_selector(args));
        push_optional_arg(&mut command_args, "--source", args.source.as_deref());
        push_optional_arg(&mut command_args, "--time", args.time.as_deref());

        command_args
    }

    pub(crate) fn scan_sessions(
        &self,
        args: &ReflectArgs,
        mut visit: impl FnMut(ExportRecord),
    ) -> Result<()> {
        let mut child = Command::new(&self.bin)
            .args(Self::export_args(args))
            .stdout(Stdio::piped())
            .spawn()
            .context("Could not start recall export")?;
        let reader = BufReader::new(child.stdout.take().unwrap());
        let result = reader.lines().enumerate().try_for_each(|(index, line)| -> Result<()> {
            let line = line?;
            if !line.trim().is_empty() {
                let record = serde_json::from_str(&line)
                    .map_err(|_| anyhow!("Invalid Recall export record {}", index + 1))?;
                visit(record);
            }
            Ok(())
        });
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait()?;
        result?;
        if !status.success() {
            anyhow::bail!("Recall export failed ({status})");
        }
        Ok(())
    }

    pub fn export_sessions(&self, args: &ReflectArgs) -> Result<Vec<SourceSession>> {
        let command_args = Self::export_args(args);
        let output = self.run(&command_args)?;
        let stdout = ensure_success("export", &command_args, output)?;
        parse_jsonl(&stdout)
    }

    fn run(&self, args: &[String]) -> Result<Output> {
        Command::new(&self.bin).args(args).output().with_context(|| {
            format!("failed to spawn Recall command `{}`", command_label(&self.bin, args))
        })
    }
}

fn scope_selector(args: &ReflectArgs) -> Option<&str> {
    if args.scope_kind == ReflectScopeKind::Personal {
        Some("all")
    } else {
        args.project.as_deref().or(args.repo.as_deref())
    }
}

fn push_optional_arg(args: &mut Vec<String>, flag: &str, value: Option<&str>) {
    if let Some(value) = value {
        args.push(flag.to_string());
        args.push(value.to_string());
    }
}

fn ensure_success(action: &str, args: &[String], output: Output) -> Result<String> {
    if output.status.success() {
        return String::from_utf8(output.stdout)
            .with_context(|| format!("Recall {action} output was not valid UTF-8"));
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut details = stderr.trim().to_string();
    if details.is_empty() {
        details = stdout.trim().to_string();
    }
    if details.is_empty() {
        details = format!("exit status {}", output.status);
    }

    Err(anyhow!(
        "Recall command failed while running `{}`: {}",
        command_label(PathBuf::from("recall").as_path(), args),
        details
    ))
}

fn command_label(bin: &std::path::Path, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(bin.display().to_string());
    parts.extend(args.iter().cloned());
    parts.join(" ")
}

fn parse_jsonl(stdout: &str) -> Result<Vec<SourceSession>> {
    stdout
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(idx, line)| {
            let record: ExportRecord = serde_json::from_str(line).with_context(|| {
                format!("failed to parse Recall export JSONL record {}", idx + 1)
            })?;
            Ok(record.into_source_session())
        })
        .collect()
}

#[derive(Debug, Deserialize)]
pub(crate) struct ExportRecord {
    pub(crate) session: ExportSession,
    #[serde(default)]
    pub(crate) messages: Vec<SourceMessage>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ExportSession {
    pub(crate) id: String,
    pub(crate) source: String,
    pub(crate) repo_slug: Option<String>,
    pub(crate) topology: Option<Topology>,
    title: String,
    pub(crate) directory: Option<String>,
    started_at: Option<i64>,
    updated_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Topology {
    pub(crate) thread_role: Option<String>,
}

impl ExportRecord {
    fn into_source_session(self) -> SourceSession {
        SourceSession {
            id: self.session.id,
            source: self.session.source,
            title: self.session.title,
            directory: self.session.directory,
            started_at: self.session.started_at,
            updated_at: self.session.updated_at,
            messages: self.messages,
        }
    }
}
