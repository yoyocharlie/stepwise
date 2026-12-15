use crate::model::{CopyItem, CopyKind, FieldItem, Guide, InputField, Step, StepStatus, UrlItem};

pub fn demo_guide() -> Guide {
    let mut guide = Guide {
        id: "demo-github-oauth".to_string(),
        title: "Configure GitHub OAuth for Local App".to_string(),
        summary: Some(
            "Exact URLs, form values, database check, and token capture — zero guesswork."
                .to_string(),
        ),
        cwd: None,
        steps: vec![
            Step {
                id: "register-app".to_string(),
                title: "Register a new GitHub OAuth App".to_string(),
                action: Some(
                    "Open the exact creation page below and fill in each field verbatim."
                        .to_string(),
                ),
                urls: vec![UrlItem {
                    label: Some("GitHub New OAuth App".to_string()),
                    url: "https://github.com/settings/applications/new".to_string(),
                }],
                path: vec![
                    "Settings".to_string(),
                    "Developer settings".to_string(),
                    "OAuth Apps".to_string(),
                    "New OAuth App".to_string(),
                ],
                fields: vec![
                    FieldItem {
                        label: "Application name".to_string(),
                        value: "Stepwise Local Dev".to_string(),
                    },
                    FieldItem {
                        label: "Homepage URL".to_string(),
                        value: "http://localhost:3000".to_string(),
                    },
                    FieldItem {
                        label: "Authorization callback URL".to_string(),
                        value: "http://localhost:3000/api/auth/callback/github".to_string(),
                    },
                ],
                items: vec![],
                inputs: vec![],
                expect: Some(
                    "GitHub shows your new Client ID and a 'Generate a new client secret' button."
                        .to_string(),
                ),
                caution: Some(
                    "Callback URL must match http://localhost:3000/api/auth/callback/github with no trailing slash."
                        .to_string(),
                ),
                status: StepStatus::Active,
                note: None,
                agent_note: Some(
                    "Press `o` to open the URL, `1`..`3` or `y` to copy each field, and `Space` when done."
                        .to_string(),
                ),
            },
            Step {
                id: "capture-credentials".to_string(),
                title: "Paste Client ID & Client Secret".to_string(),
                action: Some(
                    "Generate a client secret, then press `i` (or click the fields below) so the agent can write .env.local for you."
                        .to_string(),
                ),
                urls: vec![],
                path: vec![
                    "OAuth App".to_string(),
                    "Client secrets".to_string(),
                    "Generate a new client secret".to_string(),
                ],
                fields: vec![],
                items: vec![],
                inputs: vec![
                    InputField {
                        key: "github_client_id".to_string(),
                        label: Some("Client ID".to_string()),
                        placeholder: Some("Ov23li...".to_string()),
                        value: None,
                        secret: false,
                    },
                    InputField {
                        key: "github_client_secret".to_string(),
                        label: Some("Client Secret".to_string()),
                        placeholder: Some("Paste generated secret (masked)".to_string()),
                        value: None,
                        secret: true,
                    },
                ],
                expect: Some("Both inputs show a green saved checkmark.".to_string()),
                caution: None,
                status: StepStatus::Pending,
                note: None,
                agent_note: None,
            },
            Step {
                id: "verify-db-schema".to_string(),
                title: "Verify OAuth session table in Postgres".to_string(),
                action: Some("Run the exact SQL query below in your local psql shell.".to_string()),
                urls: vec![],
                path: vec![],
                fields: vec![],
                items: vec![
                    CopyItem {
                        kind: CopyKind::Command,
                        label: Some("Connect to local DB".to_string()),
                        content: "psql \"$DATABASE_URL\" -P pager=off".to_string(),
                    },
                    CopyItem {
                        kind: CopyKind::Query,
                        label: Some("Check auth_sessions columns".to_string()),
                        content: "SELECT column_name, data_type FROM information_schema.columns WHERE table_name = 'auth_sessions' ORDER BY ordinal_position;".to_string(),
                    },
                ],
                inputs: vec![],
                expect: Some("Returns rows for id, user_id, provider, expires_at.".to_string()),
                caution: None,
                status: StepStatus::Pending,
                note: None,
                agent_note: None,
            },
            Step {
                id: "handoff".to_string(),
                title: "Hand off back to Claude".to_string(),
                action: Some(
                    "Press `S` (or click 'Send to Agent') once all steps are done or if you hit a blocker."
                        .to_string(),
                ),
                urls: vec![],
                path: vec![],
                fields: vec![],
                items: vec![],
                inputs: vec![],
                expect: Some("Status bar confirms '↗ Sent progress to agent'.".to_string()),
                caution: None,
                status: StepStatus::Pending,
                note: None,
                agent_note: None,
            },
        ],
        revision: 1,
        updated_at: String::new(),
        handoff: None,
    };
    guide.normalize();
    guide
}
