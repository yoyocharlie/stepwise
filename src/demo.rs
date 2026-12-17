use crate::model::{
    CopyItem, CopyKind, FieldItem, Guide, InputField, OledRole, Step, StepStatus, UrlItem,
};

/// The bundled demo guide: a 4-channel GitHub OAuth unit that exercises every pad type
/// (launch + copy pads, masked inputs with a staged write, runnable commands, a verify unit).
pub fn demo_guide() -> Guide {
    let mut guide = Guide {
        id: "demo-github-oauth".to_string(),
        title: "GitHub OAuth Unit".to_string(),
        summary: None,
        cwd: None,
        steps: vec![
            Step {
                id: "register-app".to_string(),
                short: Some("OAUTH APP".to_string()),
                title: "Register GitHub OAuth Application".to_string(),
                action: Some("Open form in GitHub and trigger each copy pad below.".to_string()),
                caution: Some("CALLBACK URL MUST HAVE NO TRAILING SLASH".to_string()),
                urls: vec![UrlItem {
                    label: Some("GITHUB OAUTH FORM".to_string()),
                    url: "https://github.com/settings/applications/new".to_string(),
                }],
                fields: vec![
                    FieldItem {
                        label: "APP NAME".to_string(),
                        value: "Stepwise Local Dev".to_string(),
                    },
                    FieldItem {
                        label: "HOMEPAGE".to_string(),
                        value: "http://localhost:3000".to_string(),
                    },
                    FieldItem {
                        label: "CALLBACK".to_string(),
                        value: "http://localhost:3000/api/auth/callback/github".to_string(),
                    },
                ],
                status: StepStatus::Active,
                ..Step::default()
            },
            Step {
                id: "capture-credentials".to_string(),
                short: Some("KEY PATCH".to_string()),
                title: "Capture Client ID & Secret → .env.local".to_string(),
                action: Some(
                    "Engage INPUT [i] to enter your secret, then hit [S] COMMIT to write .env.local."
                        .to_string(),
                ),
                target: Some(".env.local".to_string()),
                inputs: vec![
                    InputField {
                        key: "GITHUB_CLIENT_ID".to_string(),
                        label: Some("CLIENT ID".to_string()),
                        placeholder: Some("Ov23li...".to_string()),
                        value: Some("Ov23liK8mP9qXz4r2T1v".to_string()),
                        secret: false,
                    },
                    InputField {
                        key: "GITHUB_CLIENT_SECRET".to_string(),
                        label: Some("CLIENT SECRET".to_string()),
                        placeholder: Some("PRESS [I] TO LOAD MASKED SECRET".to_string()),
                        value: None,
                        secret: true,
                    },
                ],
                status: StepStatus::Pending,
                ..Step::default()
            },
            Step {
                id: "verify-db-schema".to_string(),
                short: Some("DB SCHEMA".to_string()),
                title: "Verify Toolchain & auth_sessions Schema".to_string(),
                action: Some(
                    "Trigger EXEC [x] or VERIFY [v]. Fault LED auto-routes diagnostics to OLED."
                        .to_string(),
                ),
                items: vec![
                    CopyItem {
                        kind: CopyKind::Command,
                        label: Some("TOOLCHAIN CHECK".to_string()),
                        content:
                            "echo \"Ready on $(uname -s)/$(uname -m) at $(date -u +%H:%M:%SZ)\""
                                .to_string(),
                    },
                    CopyItem {
                        kind: CopyKind::Query,
                        label: Some("SCHEMA QUERY".to_string()),
                        content: "SELECT column_name, data_type FROM information_schema.columns WHERE table_name = 'auth_sessions';".to_string(),
                    },
                ],
                verify: Some(
                    "echo \"auth_sessions OK: id, user_id, provider, expires_at\"".to_string(),
                ),
                status: StepStatus::Pending,
                ..Step::default()
            },
            Step {
                id: "live-auth".to_string(),
                short: Some("LIVE AUTH".to_string()),
                title: "End-to-End Sign-In Verification".to_string(),
                action: Some(
                    "Launch /login and confirm session cookie + /dashboard redirect.".to_string(),
                ),
                urls: vec![UrlItem {
                    label: Some("LOCAL LOGIN".to_string()),
                    url: "http://localhost:3000/login".to_string(),
                }],
                verify: Some(
                    "curl -sf http://localhost:3000/api/auth/providers | grep -q github"
                        .to_string(),
                ),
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
    guide.push_message(
        OledRole::Sys,
        None,
        "LINK OK // READ next.config.ts (PORT 3000) + auth/route.ts",
    );
    guide.push_message(
        OledRole::Claude,
        Some("register-app".to_string()),
        "READY ON PORT 3000. USE KEY-PADS [1]–[4] ON CH 01, OR TYPE \"use port 3001\" INTO THIS OLED TERMINAL TO REWIRE CALLBACKS LIVE.",
    );
    guide
}

/// Values the demo treats as already copied when it is first loaded, so the opening
/// screen shows a live READY pad exactly like the hardware reference.
pub const DEMO_PRECOPIED: &[(&str, &str)] = &[("register-app", "http://localhost:3000")];
