use crate::model::{ReflectFilters, SourceMessage, SourceSession};
use crate::render::render_text;
use crate::report::build_reflect_report;

fn fixture_session(
    id: &str,
    source: &str,
    title: &str,
    started_at: i64,
    messages: Vec<SourceMessage>,
) -> SourceSession {
    SourceSession {
        id: id.to_string(),
        source: source.to_string(),
        title: title.to_string(),
        directory: Some("/tmp/reflect-repo".to_string()),
        started_at: Some(started_at),
        updated_at: None,
        messages,
    }
}

fn fixture_message(role: &str, content: &str, seq: u32, timestamp: i64) -> SourceMessage {
    SourceMessage {
        role: role.to_string(),
        content: content.to_string(),
        seq,
        timestamp: Some(timestamp),
    }
}

#[test]
fn reflect_empty_scope_returns_coverage_note() {
    let report = build_reflect_report(Vec::new(), &ReflectFilters::default());

    assert_eq!(report.coverage_note.as_deref(), Some("No sessions matched the reflect scope."));
    assert_eq!(report.summary.sessions, 0);
    assert_eq!(report.summary.timeline_moments, 0);
    assert_eq!(report.summary.phases, 0);
    assert!(report.phases.is_empty());
    assert!(report.observed_patterns.is_empty());
    assert!(report.proposals.is_empty());
    assert!(report.chunks.is_empty());
}

#[test]
fn reflect_builds_timeline_across_sessions() {
    let sessions = vec![
        fixture_session(
            "s1",
            "codex",
            "Codex session",
            1000,
            vec![
                fixture_message("user", "hello", 0, 1000),
                fixture_message("assistant", "hi there", 1, 1100),
            ],
        ),
        fixture_session(
            "s2",
            "opencode",
            "OpenCode session",
            500,
            vec![
                fixture_message("user", "how fix parser", 0, 600),
                fixture_message("assistant", "check imports", 1, 700),
            ],
        ),
    ];

    let report = build_reflect_report(sessions, &ReflectFilters::default());

    assert_eq!(report.summary.sessions, 2);
    assert_eq!(report.summary.timeline_moments, 4);
    assert_eq!(report.summary.phases, 1);
    assert_eq!(report.phases.len(), 1, "should have one timeline phase");

    let phase = &report.phases[0];
    assert_eq!(phase.id, "phase-1");
    assert_eq!(phase.title, "Project conversation timeline");
    assert_eq!(phase.moments.len(), 4);
    assert_eq!(phase.moments[0].id, "s2:0");
    assert_eq!(phase.moments[0].timestamp, 600);
    assert_eq!(phase.moments[0].role, "user");
    assert_eq!(phase.moments[0].session_id, "s2");
    assert_eq!(phase.moments[0].source, "opencode");
    assert_eq!(phase.moments[0].session_title, "OpenCode session");
    assert_eq!(phase.moments[1].id, "s2:1");
    assert_eq!(phase.moments[1].timestamp, 700);
    assert_eq!(phase.moments[1].role, "assistant");
    assert_eq!(phase.moments[2].id, "s1:0");
    assert_eq!(phase.moments[2].timestamp, 1000);
    assert_eq!(phase.moments[3].id, "s1:1");
    assert_eq!(phase.moments[3].timestamp, 1100);

    for moment in &phase.moments {
        assert!(!moment.summary.is_empty(), "moment {} should have summary", moment.id);
    }
    assert_eq!(phase.start_at, 600);
    assert_eq!(phase.end_at, 1100);
    assert!(phase.summary.contains("conversation moments"));
    assert!(phase.summary.contains("2 sessions"));
    assert!(report.observed_patterns.is_empty());
    assert!(report.proposals.is_empty());
    assert!(report.coverage_note.is_none());
}

#[test]
fn reflect_chunks_long_sessions_before_project_summary() {
    let messages = (0..25)
        .map(|i| {
            let role = if i % 2 == 0 { "user" } else { "assistant" };
            fixture_message(role, &format!("message {i}"), i, 1000 + i64::from(i) * 100)
        })
        .collect();
    let sessions = vec![fixture_session("s1", "codex", "Long session", 1000, messages)];

    let report = build_reflect_report(sessions, &ReflectFilters::default());

    assert!(report.chunks.len() > 1, "25 moments should produce multiple chunks");
    assert_eq!(report.summary.timeline_moments, 25);
    assert!(report.phases[0].summary.contains("chunks"));
}

#[test]
fn reflect_scope_pattern_is_discussion_prompt_only() {
    let sessions = vec![
        fixture_session(
            "s1",
            "codex",
            "Scope session one",
            1000,
            vec![
                fixture_message("user", "Keep it small; do not expand scope.", 0, 1100),
                fixture_message("assistant", "Understood, staying focused.", 1, 1200),
            ],
        ),
        fixture_session(
            "s2",
            "codex",
            "Scope session two",
            2000,
            vec![
                fixture_message("user", "Again, don't expand scope this time.", 0, 2100),
                fixture_message("assistant", "Got it.", 1, 2200),
            ],
        ),
    ];

    let report = build_reflect_report(sessions, &ReflectFilters::default());

    assert_eq!(report.observed_patterns.len(), 1);
    let pattern = &report.observed_patterns[0];
    assert_eq!(pattern.id, "pattern-scope-boundary");
    assert!(pattern.summary.to_lowercase().contains("scope"));
    assert_eq!(pattern.timeline_moments.len(), 2);
    assert!(pattern.discussion_prompt.to_lowercase().contains("workflow issue"));
    assert!(report.proposals.is_empty(), "proposals must remain empty");
}

#[test]
fn reflect_scope_pattern_requires_repeated_signal() {
    let sessions = vec![fixture_session(
        "s1",
        "codex",
        "Single scope session",
        1000,
        vec![
            fixture_message("user", "Please do not expand scope.", 0, 1100),
            fixture_message("assistant", "Got it.", 1, 1200),
        ],
    )];

    let report = build_reflect_report(sessions, &ReflectFilters::default());

    assert!(report.observed_patterns.is_empty());
}

#[test]
fn reflect_report_summarizes_project_activity() {
    let mut app_a = fixture_session(
        "s1",
        "codex",
        "App A session",
        1000,
        vec![fixture_message("assistant", "Plan the app work", 0, 1100)],
    );
    app_a.directory = Some("/tmp/app-a".to_string());
    let mut app_a_subdir = fixture_session(
        "s2",
        "opencode",
        "App A subdir session",
        2000,
        vec![fixture_message("assistant", "Implemented the app work", 0, 2100)],
    );
    app_a_subdir.directory = Some("/tmp/app-a/subdir".to_string());
    let mut app_b = fixture_session(
        "s3",
        "codex",
        "App B session",
        3000,
        vec![fixture_message("assistant", "Review the release notes", 0, 3100)],
    );
    app_b.directory = Some("/tmp/app-b".to_string());
    let mut app_b_second_source = fixture_session(
        "s4",
        "opencode",
        "App B second source session",
        4000,
        vec![fixture_message("assistant", "Check the release notes", 0, 4100)],
    );
    app_b_second_source.directory = Some("/tmp/app-b".to_string());

    let report = build_reflect_report(
        vec![app_a, app_a_subdir, app_b, app_b_second_source],
        &ReflectFilters::default(),
    );

    assert_eq!(report.project_summaries.len(), 3);
    assert_eq!(report.project_summaries[0].project, "/tmp/app-a");
    assert_eq!(report.project_summaries[0].sessions, 1);
    assert_eq!(report.project_summaries[0].timeline_moments, 1);
    assert_eq!(report.project_summaries[0].sources, ["codex"]);
    assert_eq!(report.project_summaries[1].project, "/tmp/app-a/subdir");
    assert_eq!(report.project_summaries[1].sources, ["opencode"]);
    assert_eq!(report.project_summaries[2].project, "/tmp/app-b");
    assert_eq!(report.project_summaries[2].sessions, 2);
    assert_eq!(report.project_summaries[2].timeline_moments, 2);
    assert_eq!(report.project_summaries[2].sources, ["codex", "opencode"]);
}

#[test]
fn reflect_report_summarizes_task_shapes() {
    let sessions = vec![fixture_session(
        "s1",
        "codex",
        "Mixed task session",
        1000,
        vec![
            fixture_message("assistant", "Plan the implementation approach", 0, 1100),
            fixture_message("assistant", "Implemented the migration and tests", 1, 1200),
            fixture_message("assistant", "Review the diff and verify the build", 2, 1300),
        ],
    )];

    let report = build_reflect_report(sessions, &ReflectFilters::default());

    let shapes: Vec<&str> = report.task_shapes.iter().map(|shape| shape.shape.as_str()).collect();
    assert_eq!(shapes, ["implementation", "planning", "review"]);
    for shape in &report.task_shapes {
        assert_eq!(shape.timeline_moments, 1);
        assert_eq!(shape.evidence_moments.len(), 1);
    }
}

#[test]
fn reflect_excludes_low_level_transcript_logs_by_default() {
    let sessions = vec![fixture_session(
        "s1",
        "opencode",
        "Mixed session",
        1000,
        vec![
            fixture_message("user", "Please review the timeline design", 0, 1100),
            fixture_message("assistant", "I will review the design at a high level", 1, 1200),
            fixture_message("assistant", "[Bash] {\"command\":\"git status\"}", 2, 1300),
            fixture_message(
                "assistant",
                "[Read] {\"file_path\":\"docs/extensions/reflect.md\"}",
                3,
                1400,
            ),
            fixture_message("assistant", "[Write] {\"file_path\":\"x\"}", 4, 1500),
            fixture_message(
                "assistant",
                "<command-message>ui-ux-pro-max</command-message>",
                5,
                1600,
            ),
            fixture_message(
                "assistant",
                "<local-command-stdout>Copied</local-command-stdout>",
                6,
                1700,
            ),
            fixture_message(
                "assistant",
                "The file /tmp/example.md has been updated successfully.",
                7,
                1800,
            ),
            fixture_message("assistant", "(Bash completed with no output)", 8, 1900),
            fixture_message(
                "assistant",
                "I ran a quick bash script to verify the read paths and write output.",
                9,
                2000,
            ),
        ],
    )];

    let report = build_reflect_report(sessions, &ReflectFilters::default());
    let surviving_summaries: Vec<&str> =
        report.phases[0].moments.iter().map(|m| m.summary.as_str()).collect();

    assert_eq!(surviving_summaries.len(), 3);
    assert!(surviving_summaries.iter().any(|s| s.contains("review the timeline")));
    assert!(surviving_summaries.iter().any(|s| s.contains("review the design")));
    assert!(surviving_summaries.iter().any(|s| s.contains("bash script")));
    for summary in &surviving_summaries {
        assert!(!summary.starts_with("[Bash]"), "tool log prefix leaked: {summary}");
        assert!(!summary.starts_with("[Read]"), "tool log prefix leaked: {summary}");
        assert!(!summary.starts_with("[Write]"), "tool log prefix leaked: {summary}");
        assert!(!summary.starts_with("<command-message>"), "command envelope leaked: {summary}");
        assert!(
            !summary.starts_with("<local-command-stdout>"),
            "stdout envelope leaked: {summary}"
        );
        assert!(!summary.starts_with("(Bash completed"), "bash completion leaked: {summary}");
    }
    let text = render_text(&report);
    assert!(!text.contains("[Bash]"));
    assert!(!text.contains("[Read]"));
    assert!(!text.contains("<command-message>"));
    assert!(!text.contains("<local-command-stdout>"));
}

#[test]
fn reflect_sanitizes_inline_tool_artifacts() {
    let sessions = vec![fixture_session(
        "s1",
        "opencode",
        "Inline artifacts session",
        1000,
        vec![
            fixture_message(
                "assistant",
                "I'll review the docs. [Read] {\"file_path\":\"docs/extensions/reflect.md\"}",
                0,
                1100,
            ),
            fixture_message(
                "user",
                "The user doesn't want to proceed with this tool use...",
                1,
                1200,
            ),
            fixture_message("user", "[Request interrupted by user for tool use]", 2, 1300),
            fixture_message("user", "1 # Heading 2 3 content from file", 3, 1400),
            fixture_message("assistant", "I ran a bash script to read the file", 4, 1500),
            fixture_message("user", "Please check the output", 5, 1600),
        ],
    )];

    let report = build_reflect_report(sessions, &ReflectFilters::default());
    let surviving_summaries: Vec<&str> =
        report.phases[0].moments.iter().map(|m| m.summary.as_str()).collect();

    assert_eq!(surviving_summaries.len(), 3);
    let sanitized = surviving_summaries
        .iter()
        .find(|s| s.contains("review the docs"))
        .expect("sanitized inline-tool message must survive");
    assert!(!sanitized.contains("[Read]"));
    assert!(!sanitized.contains("file_path"));
    assert!(!sanitized.contains("{\""));
    for summary in &surviving_summaries {
        assert!(!summary.contains("doesn't want to proceed"));
        assert!(!summary.contains("Request interrupted"));
        assert!(!summary.starts_with("1 #"));
    }
    assert!(surviving_summaries.iter().any(|s| s.contains("bash script")));
    assert!(surviving_summaries.iter().any(|s| s.contains("check the output")));

    let text = render_text(&report);
    assert!(!text.contains("[Read]"));
    assert!(!text.contains("file_path"));
    assert!(!text.contains("doesn't want to proceed"));
    assert!(!text.contains("Request interrupted"));
    assert!(text.contains("review the docs"));
}
