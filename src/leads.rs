use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use serde::Serialize;

use crate::model::SourceMessage;
use crate::protocol::{ExportRecord, RecallClient, ReflectArgs};
use crate::report::is_low_level_transcript_log;

#[derive(Default, Serialize)]
pub struct Report {
    records: usize,
    subagents: usize,
    automated_openers: usize,
    missing_project: usize,
    scanned: usize,
    leads: Vec<Lead>,
}

#[derive(Serialize)]
struct Lead {
    project: String,
    signal: String,
    sessions: usize,
    evidence: Vec<Anchor>,
    contrasts: Vec<Anchor>,
}

#[derive(Serialize, Ord, PartialOrd, Eq, PartialEq)]
struct Anchor {
    session_id: String,
    seq: u32,
    role: String,
    source: String,
}

#[derive(Default)]
struct Matches {
    evidence: BTreeSet<Anchor>,
    contrasts: BTreeSet<Anchor>,
}

fn distinct(anchors: BTreeSet<Anchor>) -> Vec<Anchor> {
    let mut anchors: Vec<_> = anchors.into_iter().collect();
    anchors.dedup_by(|a, b| a.session_id == b.session_id);
    anchors
}

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq)]
enum Project {
    SelectedScope,
    Repo(String),
    Directory(String),
}

pub fn scan(client: &RecallClient, args: &ReflectArgs) -> Result<Report> {
    let mut report = Report::default();
    let mut groups = BTreeMap::<(Project, String), Matches>::new();
    client.scan_sessions(args, |ExportRecord { session, messages }| {
        report.records += 1;
        if session.topology.and_then(|t| t.thread_role).as_deref() == Some("subagent") {
            report.subagents += 1;
            return;
        }
        let first =
            messages.iter().filter(|m| m.role == "user" && !skip(&m.content)).min_by_key(|m| m.seq);
        if first.is_some_and(|m| automated(&m.content)) {
            report.automated_openers += 1;
            return;
        }
        let project = if let Some(repo) = session.repo_slug.filter(|s| !s.is_empty()) {
            Project::Repo(repo)
        } else if let Some(path) = session.directory.filter(|s| !s.is_empty()) {
            Project::Directory(path)
        } else {
            report.missing_project += 1;
            return;
        };
        report.scanned += 1;
        let mut hits = BTreeMap::new();
        for message in &messages {
            if !matches!(message.role.as_str(), "assistant" | "user")
                || skip(&message.content)
                || automated(&message.content)
            {
                continue;
            }
            collect(message, |signal, negative| {
                let hit = hits.entry((signal, negative)).or_insert(message);
                if message.seq < hit.seq {
                    *hit = message;
                }
            });
        }
        for ((signal, negative), message) in hits {
            let scope =
                if signal.starts_with("user ") { Project::SelectedScope } else { project.clone() };
            let group = groups.entry((scope, signal)).or_default();
            let anchors = if negative { &mut group.contrasts } else { &mut group.evidence };
            anchors.insert(Anchor {
                session_id: session.id.clone(),
                source: session.source.clone(),
                seq: message.seq,
                role: message.role.clone(),
            });
        }
    })?;
    let mut directories = BTreeMap::new();
    for ((project, signal), group) in groups {
        let evidence = distinct(group.evidence);
        if evidence.len() < 2 {
            continue;
        }
        let project = match project {
            Project::SelectedScope => "selected scope".to_owned(),
            Project::Repo(repo) => repo,
            Project::Directory(path) => {
                let next = directories.len() + 1;
                format!("directory #{}", directories.entry(path).or_insert(next))
            }
        };
        report.leads.push(Lead {
            project,
            signal,
            sessions: evidence.len(),
            evidence,
            contrasts: distinct(group.contrasts),
        });
    }
    report
        .leads
        .sort_by_key(|lead| (!lead.signal.starts_with("code "), std::cmp::Reverse(lead.sessions)));
    Ok(report)
}

fn automated(text: &str) -> bool {
    [
        "[Lody] This message was sent by another agent",
        "Do not call Confer MCP tools. Respond directly",
        "You generate titles for coding sessions.",
    ]
    .iter()
    .any(|prefix| text.trim_start().starts_with(prefix))
}

fn skip(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('<') || text.starts_with("# AGENTS.md") || is_low_level_transcript_log(text)
}

fn collect(message: &SourceMessage, mut emit: impl FnMut(String, bool)) {
    static SEPARATOR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[。；;！？!?，,]|\.\s").unwrap());
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"-[1-9][0-9]{1,5}|E[0-9]{3,5}|(?i:http(?:/[12](?:\.[0-9])?)?\s+[45][0-9]{2})")
            .unwrap()
    });
    static NON_CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\+[0-9]+[`* |/]*$|\b(?:head|tail|grep|log)\s+$").unwrap()
    });
    static ERROR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)error|fail|exception|returned|exit|status|报错|报了|错误|出错|失败|返回|异常|遇到|故障").unwrap()
    });
    static NEGATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)没有(?:再|出现|发生|报|遇到)|没再|未再|不再|未出现|未复现|no (?:more|longer|further|error)|did(?: not|n't) (?:recur|fail|see)|without (?:an? )?error").unwrap()
    });
    static SIGNALS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        [
            ("timeout", r"(?i)timed out|deadline exceeded|ETIMEDOUT|超时了|请求超时|连接超时"),
            ("access denied", r"(?i)permission denied|access denied|EACCES|权限不足|没有权限|拒绝访问"),
            ("connection failure", r"(?i)connection (?:refused|reset)|ECONN(?:REFUSED|RESET)|连接失败|连接被拒绝"),
            ("retry and success", r"(?i)(重试|重跑|重启|再试|重新执行|retry|retried|rerun|second attempt).{0,32}(成功|通过|恢复|正常|succeeded|passed|worked)"),
            ("user requests verification", r"(?i)你(?:真的|实际|自己)?(?:跑过|测过|验证过|试过|确认过)|(?:did|have) you (?:actually )?(?:test|verify|run)\b"),
            ("user restates intent", r"(?i)我(?:想要|要|问|说)的是|我的意思是|I (?:asked for|meant)\b|what I (?:asked for|meant)"),
            ("user reports persistence", r"(?i)还是不行|仍然不行|还是有问题|依然不行|还是报错|还是没|怎么又|根本没|又出现了|still (?:fails|broken|doesn.t work|not working)"),
            ("user intervened", r"(?i)我(?:已经|刚刚|刚)?手动|我自己(?:改|修|重启|处理)了|I (?:manually|had to) (?:restart|change|fix|run|reset)"),
        ].map(|(name, pattern)| (name, Regex::new(pattern).unwrap())).into()
    });
    let mut fenced = false;
    for line in message.content.lines().map(str::trim) {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.starts_with('>') {
            continue;
        }
        for clause in SEPARATOR.split(line) {
            for code in CODE.find_iter(clause) {
                let before = &clause[..code.start()];
                let after = &clause[code.end()..];
                let embedded = |c: char| c.is_ascii_alphanumeric() || "_/+-".contains(c);
                if before.ends_with(embedded)
                    || before.ends_with('.')
                    || after.starts_with(embedded)
                    || after
                        .strip_prefix('.')
                        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
                {
                    continue;
                }
                let value = code.as_str();
                let label = if value.starts_with(['H', 'h']) {
                    format!("HTTP {}", &value[value.len() - 3..])
                } else {
                    if NON_CODE.is_match(before) || !ERROR.is_match(clause) {
                        continue;
                    }
                    value.to_owned()
                };
                emit(format!("code {label}"), NEGATION.is_match(clause));
            }
            for (signal, pattern) in SIGNALS.iter() {
                if (message.role == "user" || !signal.starts_with("user "))
                    && pattern.is_match(clause)
                {
                    emit(signal.to_string(), NEGATION.is_match(clause));
                }
            }
        }
    }
}

impl Report {
    pub fn render(&self) -> String {
        let mut text = format!(
            "Scanned {} of {} records. Skipped {} subagents, {} automated openers and {} records without a project.\n",
            self.scanned,
            self.records,
            self.subagents,
            self.automated_openers,
            self.missing_project
        );
        writeln!(text, "{} recurring signals. Counts refer to sessions. Check for shared tasks and counterexamples.\n", self.leads.len()).unwrap();
        for lead in self.leads.iter().take(20) {
            let anchor = &lead.evidence[0];
            writeln!(
                text,
                "{} · {} · {} sessions · {}:{} ({})",
                lead.project,
                lead.signal,
                lead.sessions,
                anchor.session_id,
                anchor.seq,
                anchor.role
            )
            .unwrap();
        }
        if !self.leads.is_empty() {
            text.push_str(
                "\nUse --format json for all signals, evidence and possible counterexamples.\n",
            );
        }
        text
    }
}
