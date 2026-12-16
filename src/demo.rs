use crate::model::{
    CopyItem, CopyKind, FieldItem, Guide, InputField, OledRole, Step, StepStatus, UrlItem,
};

pub fn demo_guide() -> Guide {
    let mut guide = Guide {
        id: "demo-github-oauth".to_string(),
        title: "Configure GitHub OAuth for Local App".to_string(),
        summary: Some(
            "Exact URLs, form values, live verification, and token capture with zero guesswork."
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
                expect: Some(
                    "GitHub shows your new Client ID and a 'Generate a new client secret' button."
                        .to_string(),
                ),
                caution: Some(
                    "Callback URL must match http://localhost:3000/api/auth/callback/github with no trailing slash."
                        .to_string(),
                ),
                status: StepStatus::Active,
                agent_note: Some(
                    "Trigger pads 1–4 above, press Space when done, Tab to switch DECK / CO-OP / OLED, or t to change faceplate."
                        .to_string(),
                ),
                ..Step::default()
            },
            Step {
                id: "capture-credentials".to_string(),
                title: "Paste Client ID & Client Secret".to_string(),
                action: Some(
                    "Generate a client secret, then press i (or click a slot) so Claude can write .env.local for you."
                        .to_string(),
                ),
                path: vec![
                    "OAuth App".to_string(),
                    "Client secrets".to_string(),
                    "Generate a new client secret".to_string(),
                ],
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
                expect: Some("Both slots show ● Saved.".to_string()),
                status: StepStatus::Pending,
                ..Step::default()
            },
            Step {
                id: "verify-db-schema".to_string(),
                title: "Verify local environment & session schema".to_string(),
                action: Some(
                    "Press x (or click ▶ Run) to execute the check inside stepwise, or click the SQL well to copy."
                        .to_string(),
                ),
                items: vec![
                    CopyItem {
                        kind: CopyKind::Command,
                        label: Some("Check local toolchain".to_string()),
                        content: "echo \"Ready on $(uname -s)/$(uname -m) at $(date -u +%H:%M:%SZ)\""
                            .to_string(),
                    },
                    CopyItem {
                        kind: CopyKind::Query,
                        label: Some("Inspect auth_sessions columns".to_string()),
                        content: "SELECT column_name, data_type FROM information_schema.columns WHERE table_name = 'auth_sessions' ORDER BY ordinal_position;".to_string(),
                    },
                ],
                verify: Some("echo \"auth_sessions OK: id, user_id, provider, expires_at\"".to_string()),
                expect: Some("Verify exits 0 and confirms id, user_id, provider, expires_at.".to_string()),
                status: StepStatus::Pending,
                ..Step::default()
            },
            Step {
                id: "handoff".to_string(),
                title: "Hand off back to Claude".to_string(),
                action: Some(
                    "Press S to send progress, or press m to message Claude from the OLED screen."
                        .to_string(),
                ),
                expect: Some("Footplate confirms progress sent to Claude.".to_string()),
                status: StepStatus::Pending,
                ..Step::default()
            },
        ],
        revision: 1,
        updated_at: String::new(),
        handoff: None,
        messages: Vec::new(),
    };
    guide.normalize();
    guide.push_message(OledRole::Sys, None, "Loaded demo guide (4 steps).");
    guide.push_message(
        OledRole::Claude,
        Some("register-app".to_string()),
        "Ready on port 3000. Trigger pads 1–4 above, press m to message me, or Tab to switch DECK / CO-OP / OLED.",
    );
    guide
}
