use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::model::{
    ConversationChunk, ProjectActivitySummary, ReflectFilters, ReflectReport, ReflectScope,
    ReflectScopeKind, ReflectSummary, SourceRoleSummary, SourceSession, TaskShapeSummary,
    TimelineMoment, TimelinePhase,
};
use crate::patterns::detect_observed_patterns;

pub const REFLECT_CHUNK_MOMENT_LIMIT: usize = 10;

pub fn build_reflect_report(
    sessions: Vec<SourceSession>,
    filters: &ReflectFilters,
) -> ReflectReport {
    let scope = ReflectScope {
        kind: filters.scope_kind,
        project: filters.directory.clone(),
        repo: filters.repo.clone(),
        time_range: if filters.time_range.is_empty() {
            "All".to_string()
        } else {
            filters.time_range.clone()
        },
        sources: filters.sources.clone().unwrap_or_default(),
    };

    if sessions.is_empty() {
        return ReflectReport {
            scope,
            summary: ReflectSummary { sessions: 0, timeline_moments: 0, phases: 0 },
            chunks: Vec::new(),
            phases: Vec::new(),
            source_roles: Vec::new(),
            project_summaries: Vec::new(),
            task_shapes: Vec::new(),
            observed_patterns: Vec::new(),
            proposals: Vec::new(),
            coverage_note: Some("No sessions matched the reflect scope.".to_string()),
        };
    }

    let session_count = sessions.len();
    let mut moments = Vec::new();

    for session in &sessions {
        let _ = (&session.directory, &session.updated_at);
        for msg in &session.messages {
            let timestamp = msg.timestamp.unwrap_or_else(|| {
                session
                    .started_at
                    .or(session.updated_at)
                    .unwrap_or(0)
                    .saturating_add(i64::from(msg.seq))
            });

            let Some(cleaned) = sanitize_conversation_content(&msg.content) else {
                continue;
            };

            moments.push(TimelineMoment {
                id: format!("{}:{}", session.id, msg.seq),
                timestamp,
                source: session.source.clone(),
                session_id: session.id.clone(),
                session_title: session.title.clone(),
                role: msg.role.clone(),
                summary: compact_content(&cleaned, 180),
            });
        }
    }

    moments.sort_by(|a, b| {
        a.timestamp
            .cmp(&b.timestamp)
            .then_with(|| a.session_id.cmp(&b.session_id))
            .then_with(|| a.id.cmp(&b.id))
    });

    let timeline_moments_count = moments.len();
    let source_roles = build_source_roles(&sessions, &moments);
    let project_summaries = build_project_summaries(&sessions, &moments);
    let task_shapes = build_task_shapes(&moments);

    let mut sessions_by_id: BTreeMap<String, Vec<&TimelineMoment>> = BTreeMap::new();
    for moment in &moments {
        sessions_by_id.entry(moment.session_id.clone()).or_default().push(moment);
    }

    let mut chunks = Vec::new();
    for (session_id, session_moments) in &sessions_by_id {
        for (chunk_idx, chunk_moments) in session_moments
            .chunks(REFLECT_CHUNK_MOMENT_LIMIT)
            .enumerate()
            .filter(|(_, chunk)| !chunk.is_empty())
        {
            let start_at = chunk_moments.first().map(|m| m.timestamp).unwrap_or(0);
            let end_at = chunk_moments.last().map(|m| m.timestamp).unwrap_or(0);
            let moment_ids = chunk_moments.iter().map(|m| m.id.clone()).collect();
            chunks.push(ConversationChunk {
                id: format!("{}:chunk-{}", session_id, chunk_idx + 1),
                session_id: session_id.clone(),
                start_at,
                end_at,
                moment_ids,
                summary: format!(
                    "{} conversation moments from {}.",
                    chunk_moments.len(),
                    session_id
                ),
            });
        }
    }
    chunks.sort_by(|a, b| a.start_at.cmp(&b.start_at).then_with(|| a.id.cmp(&b.id)));

    let observed_patterns = detect_observed_patterns(&moments);
    let mut phases = Vec::new();

    if !moments.is_empty() {
        let start_at = moments.first().map(|m| m.timestamp).unwrap_or(0);
        let end_at = moments.last().map(|m| m.timestamp).unwrap_or(0);
        let session_ids: HashSet<&str> = moments.iter().map(|m| m.session_id.as_str()).collect();

        phases.push(TimelinePhase {
            id: "phase-1".to_string(),
            title: timeline_title(filters.scope_kind).to_string(),
            start_at,
            end_at,
            summary: format!(
                "{} conversation moments in {} chunks across {} sessions.",
                timeline_moments_count,
                chunks.len(),
                session_ids.len()
            ),
            moments,
        });
    }

    ReflectReport {
        scope,
        summary: ReflectSummary {
            sessions: session_count,
            timeline_moments: timeline_moments_count,
            phases: phases.len(),
        },
        chunks,
        phases,
        source_roles,
        project_summaries,
        task_shapes,
        observed_patterns,
        proposals: Vec::new(),
        coverage_note: None,
    }
}

fn timeline_title(scope_kind: ReflectScopeKind) -> &'static str {
    match scope_kind {
        ReflectScopeKind::Project => "Project conversation timeline",
        ReflectScopeKind::Personal => "Personal conversation timeline",
    }
}

fn build_source_roles(
    sessions: &[SourceSession],
    moments: &[TimelineMoment],
) -> Vec<SourceRoleSummary> {
    let mut session_ids_by_source: BTreeMap<String, HashSet<&str>> = BTreeMap::new();
    for session in sessions {
        session_ids_by_source
            .entry(session.source.clone())
            .or_default()
            .insert(session.id.as_str());
    }

    let mut moments_by_source: BTreeMap<String, Vec<&TimelineMoment>> = BTreeMap::new();
    for moment in moments {
        moments_by_source.entry(moment.source.clone()).or_default().push(moment);
    }

    session_ids_by_source
        .into_iter()
        .map(|(source, session_ids)| {
            let source_moments = moments_by_source.remove(&source).unwrap_or_default();
            SourceRoleSummary {
                source,
                observed_role: classify_source_role(&source_moments).to_string(),
                sessions: session_ids.len(),
                timeline_moments: source_moments.len(),
                evidence_moments: source_moments.iter().take(3).map(|m| m.id.clone()).collect(),
            }
        })
        .collect()
}

fn classify_source_role(moments: &[&TimelineMoment]) -> &'static str {
    let planning_signals = ["plan", "approach", "outline", "analyze", "tradeoff"];
    let implementation_signals = ["implement", "fix", "test", "verify", "build", "migration"];
    let mut planning_hits = 0;
    let mut implementation_hits = 0;

    for moment in moments {
        let summary = moment.summary.to_lowercase();
        planning_hits += planning_signals.iter().filter(|signal| summary.contains(*signal)).count();
        implementation_hits +=
            implementation_signals.iter().filter(|signal| summary.contains(*signal)).count();
    }

    if implementation_hits >= planning_hits && implementation_hits > 0 {
        "Implementation and verification"
    } else if planning_hits > 0 {
        "Planning and analysis"
    } else {
        "General conversation"
    }
}

fn build_project_summaries(
    sessions: &[SourceSession],
    moments: &[TimelineMoment],
) -> Vec<ProjectActivitySummary> {
    let mut summaries: BTreeMap<String, (HashSet<&str>, usize, BTreeSet<String>)> = BTreeMap::new();
    let mut project_by_session: BTreeMap<&str, String> = BTreeMap::new();

    for session in sessions {
        let project = session.directory.clone().unwrap_or_else(|| "-".to_string());
        project_by_session.insert(session.id.as_str(), project.clone());
        let entry = summaries.entry(project).or_default();
        entry.0.insert(session.id.as_str());
        entry.2.insert(session.source.clone());
    }

    for moment in moments {
        if let Some(project) = project_by_session.get(moment.session_id.as_str()) {
            summaries.entry(project.clone()).or_default().1 += 1;
        }
    }

    summaries
        .into_iter()
        .map(|(project, (session_ids, timeline_moments, sources))| ProjectActivitySummary {
            project,
            sessions: session_ids.len(),
            timeline_moments,
            sources: sources.into_iter().collect(),
        })
        .collect()
}

fn build_task_shapes(moments: &[TimelineMoment]) -> Vec<TaskShapeSummary> {
    let shape_signals: [(&str, &[&str]); 4] = [
        ("planning", &["plan", "approach", "outline", "strategy"]),
        ("implementation", &["implement", "fix", "code", "migration", "test"]),
        ("review", &["review", "diff", "verify", "check"]),
        ("research", &["research", "docs", "compare", "investigate"]),
    ];
    let mut evidence_by_shape: BTreeMap<&str, Vec<String>> = BTreeMap::new();

    for moment in moments {
        let summary = moment.summary.to_lowercase();
        for (shape, signals) in &shape_signals {
            if signals.iter().any(|signal| summary.contains(*signal)) {
                evidence_by_shape.entry(*shape).or_default().push(moment.id.clone());
                break;
            }
        }
    }

    evidence_by_shape
        .into_iter()
        .map(|(shape, evidence_moments)| TaskShapeSummary {
            shape: shape.to_string(),
            timeline_moments: evidence_moments.len(),
            evidence_moments,
        })
        .collect()
}

fn compact_content(content: &str, max_chars: usize) -> String {
    let collapsed = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.len() <= max_chars {
        collapsed
    } else {
        let mut truncated: String = collapsed.chars().take(max_chars).collect();
        truncated.push_str("...");
        truncated
    }
}

fn sanitize_conversation_content(content: &str) -> Option<String> {
    if is_low_level_transcript_log(content) {
        return None;
    }

    let tool_names = [
        "Bash",
        "Read",
        "Write",
        "Edit",
        "Grep",
        "Glob",
        "LS",
        "TodoWrite",
        "Task",
        "WebFetch",
        "WebSearch",
    ];

    let mut cut_pos = content.len();
    for name in &tool_names {
        let marker = format!("[{name}]");
        if let Some(pos) = content.find(&marker)
            && pos > 0
            && pos < cut_pos
        {
            cut_pos = pos;
        }
    }

    if cut_pos < content.len() {
        let sanitized = content[..cut_pos].trim_end();
        if sanitized.is_empty() {
            return None;
        }
        return Some(sanitized.to_string());
    }

    Some(content.to_string())
}

pub(crate) fn is_low_level_transcript_log(content: &str) -> bool {
    let tool_prefixes = [
        "[Bash]",
        "[Read]",
        "[Write]",
        "[Edit]",
        "[Grep]",
        "[Glob]",
        "[LS]",
        "[TodoWrite]",
        "[Task]",
        "[WebFetch]",
        "[WebSearch]",
    ];

    if tool_prefixes.iter().any(|p| content.starts_with(p)) {
        return true;
    }

    let envelope_prefixes =
        ["<command-message>", "<command-name>", "<local-command-stdout>", "<local-command-stderr>"];

    if envelope_prefixes.iter().any(|p| content.starts_with(p)) {
        return true;
    }

    if content.starts_with("The file ") && content.contains(" has been updated successfully.") {
        return true;
    }

    if content.starts_with("File created successfully at:") {
        return true;
    }

    if content.starts_with("Tool execution aborted") {
        return true;
    }

    if content.starts_with("(Bash completed with no output)") {
        return true;
    }

    if content.starts_with("The user doesn't want to proceed with this tool use") {
        return true;
    }

    if content.starts_with("[Request interrupted by user for tool use]") {
        return true;
    }

    is_line_numbered_file_dump(content)
}

fn is_line_numbered_file_dump(content: &str) -> bool {
    let trimmed = content.trim_start();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_digit() {
        return false;
    }
    for i in 1..bytes.len().min(6) {
        let b = bytes[i];
        if b == b'#' || (b.is_ascii_whitespace() && i + 1 < bytes.len() && bytes[i + 1] == b'#') {
            return true;
        }
        if !b.is_ascii_digit() && !b.is_ascii_whitespace() {
            break;
        }
    }
    false
}

#[cfg(test)]
mod tests;
