use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_OLED_MESSAGES: usize = 200;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum OledRole {
    Sys,
    Claude,
    User,
    Fault,
}

impl OledRole {
    pub fn as_str(self) -> &'static str {
        match self {
            OledRole::Sys => "sys",
            OledRole::Claude => "claude",
            OledRole::User => "user",
            OledRole::Fault => "fault",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OledMessage {
    pub id: u64,
    pub role: OledRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_id: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Guide {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default = "default_revision")]
    pub revision: u64,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<HandoffEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<OledMessage>,
}

fn default_revision() -> u64 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Step {
    #[serde(default)]
    pub id: String,
    pub title: String,
    /// Optional short channel label (e.g. "OAUTH APP") shown on the patchbay strip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_urls",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub urls: Vec<UrlItem>,
    #[serde(
        default,
        deserialize_with = "deserialize_path",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub path: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<CopyItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<InputField>,
    /// Where the agent will write this step's captured inputs (e.g. ".env.local").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caution: Option<String>,
    #[serde(default)]
    pub status: StepStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_output: Option<CommandResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandResult {
    pub command: String,
    pub exit_code: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stdout: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stderr: String,
    pub duration_ms: u64,
    pub ran_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StepPatch {
    pub title: Option<String>,
    pub short: Option<String>,
    pub action: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_urls")]
    pub urls: Option<Vec<UrlItem>>,
    #[serde(default, deserialize_with = "deserialize_opt_path")]
    pub path: Option<Vec<String>>,
    pub fields: Option<Vec<FieldItem>>,
    pub items: Option<Vec<CopyItem>>,
    pub inputs: Option<Vec<InputField>>,
    pub target: Option<String>,
    pub expect: Option<String>,
    pub verify: Option<String>,
    pub caution: Option<String>,
    pub status: Option<StepStatus>,
    pub note: Option<String>,
    pub agent_note: Option<String>,
}

impl StepPatch {
    pub fn patched_field_names(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.title.is_some() {
            names.push("title");
        }
        if self.short.is_some() {
            names.push("short");
        }
        if self.action.is_some() {
            names.push("action");
        }
        if self.urls.is_some() {
            names.push("urls");
        }
        if self.path.is_some() {
            names.push("path");
        }
        if self.fields.is_some() {
            names.push("fields");
        }
        if self.items.is_some() {
            names.push("items");
        }
        if self.inputs.is_some() {
            names.push("inputs");
        }
        if self.target.is_some() {
            names.push("target");
        }
        if self.expect.is_some() {
            names.push("expect");
        }
        if self.verify.is_some() {
            names.push("verify");
        }
        if self.caution.is_some() {
            names.push("caution");
        }
        if self.status.is_some() {
            names.push("status");
        }
        if self.note.is_some() {
            names.push("note");
        }
        if self.agent_note.is_some() {
            names.push("agent_note");
        }
        names
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
enum UrlInput {
    Simple(String),
    Detailed {
        #[serde(default)]
        label: Option<String>,
        url: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UrlItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub url: String,
}

impl UrlItem {
    pub fn display_label(&self) -> &str {
        self.label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.url)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
enum PathInput {
    List(Vec<String>),
    Delimited(String),
}

fn deserialize_urls<'de, D>(deserializer: D) -> Result<Vec<UrlItem>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<UrlInput>::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|item| match item {
            UrlInput::Simple(url) => {
                let trimmed = url.trim().to_string();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(UrlItem {
                        label: None,
                        url: trimmed,
                    })
                }
            }
            UrlInput::Detailed { label, url } => {
                let trimmed = url.trim().to_string();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(UrlItem {
                        label: label
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty()),
                        url: trimmed,
                    })
                }
            }
        })
        .collect())
}

fn deserialize_opt_urls<'de, D>(deserializer: D) -> Result<Option<Vec<UrlItem>>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    struct Wrapper(#[serde(deserialize_with = "deserialize_urls")] Vec<UrlItem>);
    Option::<Wrapper>::deserialize(deserializer).map(|opt| opt.map(|w| w.0))
}

fn split_breadcrumb(s: &str) -> Vec<String> {
    let normalized = s.replace(" -> ", " › ").replace("→", "›").replace('>', "›");
    normalized
        .split('›')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn deserialize_path<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = PathInput::deserialize(deserializer)?;
    let parts = match raw {
        PathInput::List(list) => list
            .into_iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect(),
        PathInput::Delimited(s) => split_breadcrumb(&s),
    };
    Ok(parts)
}

fn deserialize_opt_path<'de, D>(deserializer: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    struct Wrapper(#[serde(deserialize_with = "deserialize_path")] Vec<String>);
    Option::<Wrapper>::deserialize(deserializer).map(|opt| opt.map(|w| w.0))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FieldItem {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CopyKind {
    Command,
    Query,
    #[default]
    Code,
    Text,
    Env,
}

impl CopyKind {
    pub fn label(self) -> &'static str {
        match self {
            CopyKind::Command => "COMMAND",
            CopyKind::Query => "QUERY",
            CopyKind::Code => "CODE",
            CopyKind::Text => "TEXT",
            CopyKind::Env => "ENV",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CopyItem {
    #[serde(default)]
    pub kind: CopyKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InputField {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

impl InputField {
    pub fn display_label(&self) -> &str {
        self.label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.key)
    }

    pub fn has_value(&self) -> bool {
        self.value.as_deref().is_some_and(|v| !v.trim().is_empty())
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    #[default]
    Pending,
    Active,
    Done,
    Skipped,
    Blocked,
}

impl StepStatus {
    pub fn glyph(self) -> &'static str {
        match self {
            StepStatus::Pending => "○",
            StepStatus::Active => "▸",
            StepStatus::Done => "✓",
            StepStatus::Skipped => "⊘",
            StepStatus::Blocked => "!",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            StepStatus::Pending => "TODO",
            StepStatus::Active => "ACTIVE",
            StepStatus::Done => "DONE",
            StepStatus::Skipped => "SKIPPED",
            StepStatus::Blocked => "BLOCKED",
        }
    }

    pub fn is_finished(self) -> bool {
        matches!(self, StepStatus::Done | StepStatus::Skipped)
    }
}

impl fmt::Display for StepStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            StepStatus::Pending => "pending",
            StepStatus::Active => "active",
            StepStatus::Done => "done",
            StepStatus::Skipped => "skipped",
            StepStatus::Blocked => "blocked",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HandoffReason {
    Completed,
    Ping,
    Blocked,
}

impl fmt::Display for HandoffReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            HandoffReason::Completed => "completed",
            HandoffReason::Ping => "ping",
            HandoffReason::Blocked => "blocked",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HandoffEvent {
    pub sequence: u64,
    pub reason: HandoffReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub timestamp: String,
}

impl Step {
    /// Uppercase patchbay label: the explicit `short` label, else the title.
    pub fn channel_label(&self) -> String {
        let raw = self
            .short
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.title.trim());
        raw.to_uppercase()
    }

    pub fn apply_patch(&mut self, patch: StepPatch) {
        if let Some(title) = patch.title {
            self.title = title;
        }
        if let Some(short) = patch.short {
            self.short = if short.trim().is_empty() {
                None
            } else {
                Some(short)
            };
        }
        if let Some(action) = patch.action {
            self.action = if action.trim().is_empty() {
                None
            } else {
                Some(action)
            };
        }
        if let Some(urls) = patch.urls {
            self.urls = urls;
        }
        if let Some(path) = patch.path {
            self.path = path;
        }
        if let Some(fields) = patch.fields {
            self.fields = fields;
        }
        if let Some(items) = patch.items {
            self.items = items;
        }
        if let Some(inputs) = patch.inputs {
            self.inputs = inputs;
        }
        if let Some(target) = patch.target {
            self.target = if target.trim().is_empty() {
                None
            } else {
                Some(target)
            };
        }
        if let Some(expect) = patch.expect {
            self.expect = if expect.trim().is_empty() {
                None
            } else {
                Some(expect)
            };
        }
        if let Some(verify) = patch.verify {
            self.verify = if verify.trim().is_empty() {
                None
            } else {
                Some(verify)
            };
        }
        if let Some(caution) = patch.caution {
            self.caution = if caution.trim().is_empty() {
                None
            } else {
                Some(caution)
            };
        }
        if let Some(status) = patch.status {
            self.status = status;
        }
        if let Some(note) = patch.note {
            self.note = if note.trim().is_empty() {
                None
            } else {
                Some(note)
            };
        }
        if let Some(agent_note) = patch.agent_note {
            self.agent_note = if agent_note.trim().is_empty() {
                None
            } else {
                Some(agent_note)
            };
        }
    }

    pub fn format_plain(&self, idx: usize) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "Step {}: {} [{}]\n",
            idx + 1,
            self.title,
            self.status.badge()
        ));
        if let Some(action) = &self.action {
            out.push_str(&format!("\n{}\n", action));
        }
        if let Some(caution) = &self.caution {
            out.push_str(&format!("\n! Caution: {}\n", caution));
        }
        if !self.urls.is_empty() {
            out.push_str("\nURLs:\n");
            for u in &self.urls {
                if let Some(label) = &u.label {
                    out.push_str(&format!("- {}: {}\n", label, u.url));
                } else {
                    out.push_str(&format!("- {}\n", u.url));
                }
            }
        }
        if !self.path.is_empty() {
            out.push_str(&format!("\nPath: {}\n", self.path.join(" › ")));
        }
        if !self.fields.is_empty() {
            out.push_str("\nFields:\n");
            for f in &self.fields {
                out.push_str(&format!("- {}: {}\n", f.label, f.value));
            }
        }
        for item in &self.items {
            let title = item.label.as_deref().unwrap_or(item.kind.label());
            out.push_str(&format!(
                "\n{} ({}):\n{}\n",
                title,
                item.kind.label(),
                item.content
            ));
        }
        if let Some(verify) = &self.verify {
            out.push_str(&format!("\nVerify: {}\n", verify));
        }
        if let Some(expect) = &self.expect {
            out.push_str(&format!("\nExpect: {}\n", expect));
        }
        out
    }
}

impl Guide {
    pub fn normalize(&mut self) {
        let raw_id = self.id.trim();
        let clean_id = if raw_id.is_empty() {
            slugify(&self.title)
        } else {
            slugify(raw_id)
        };
        self.id = if clean_id.is_empty() {
            "guide".to_string()
        } else {
            clean_id
        };

        if self.revision == 0 {
            self.revision = 1;
        }
        if self.updated_at.trim().is_empty() {
            self.updated_at = utc_now_iso();
        }

        let mut seen_ids = HashSet::new();
        for (idx, step) in self.steps.iter_mut().enumerate() {
            let candidate = if step.id.trim().is_empty() {
                format!("step-{}", idx + 1)
            } else {
                slugify(&step.id)
            };
            let mut final_id = if candidate.is_empty() {
                format!("step-{}", idx + 1)
            } else {
                candidate
            };
            if !seen_ids.insert(final_id.clone()) {
                let mut suffix = 2usize;
                loop {
                    let alt = format!("{final_id}-{suffix}");
                    if seen_ids.insert(alt.clone()) {
                        final_id = alt;
                        break;
                    }
                    suffix += 1;
                }
            }
            step.id = final_id;
        }

        let mut last_msg_id = 0u64;
        for msg in &mut self.messages {
            if msg.id <= last_msg_id {
                last_msg_id = last_msg_id.saturating_add(1);
                msg.id = last_msg_id;
            } else {
                last_msg_id = msg.id;
            }
        }
        if self.messages.len() > MAX_OLED_MESSAGES {
            let excess = self.messages.len() - MAX_OLED_MESSAGES;
            self.messages.drain(0..excess);
        }
    }

    pub fn push_message(
        &mut self,
        role: OledRole,
        step_id: Option<String>,
        text: impl Into<String>,
    ) -> Option<u64> {
        let trimmed = text.into().trim().to_string();
        if trimmed.is_empty() {
            return None;
        }
        let id = self
            .messages
            .iter()
            .map(|m| m.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.messages.push(OledMessage {
            id,
            role,
            step_id,
            text: trimmed,
            timestamp: utc_now_iso(),
        });
        if self.messages.len() > MAX_OLED_MESSAGES {
            let excess = self.messages.len() - MAX_OLED_MESSAGES;
            self.messages.drain(0..excess);
        }
        Some(id)
    }

    pub fn progress(&self) -> (usize, usize) {
        let total = self.steps.len();
        let done = self.steps.iter().filter(|s| s.status.is_finished()).count();
        (done, total)
    }

    pub fn all_finished(&self) -> bool {
        !self.steps.is_empty() && self.steps.iter().all(|s| s.status.is_finished())
    }

    pub fn any_blocked(&self) -> bool {
        self.steps.iter().any(|s| s.status == StepStatus::Blocked)
    }

    pub fn find_step_index(&self, selector: &str) -> Option<usize> {
        let trimmed = selector.trim();
        if let Ok(one_based) = trimmed.parse::<usize>() {
            if one_based >= 1 && one_based <= self.steps.len() {
                return Some(one_based - 1);
            }
        }
        self.steps.iter().position(|s| s.id == trimmed)
    }

    pub fn redact_secrets_clone(&self) -> Self {
        let mut copy = self.clone();
        let mut secret_vals: Vec<String> = Vec::new();
        for step in &mut copy.steps {
            for input in &mut step.inputs {
                if input.secret && input.has_value() {
                    if let Some(val) = input.value.as_deref() {
                        if val.len() >= 4 {
                            secret_vals.push(val.to_string());
                        }
                    }
                    input.value = Some("[REDACTED]".to_string());
                }
            }
        }
        if !secret_vals.is_empty() {
            // Sort longest first so shorter substrings do not partially corrupt longer secrets.
            secret_vals.sort_by_key(|s| std::cmp::Reverse(s.len()));
            secret_vals.dedup();
            for msg in &mut copy.messages {
                for secret in &secret_vals {
                    if msg.text.contains(secret.as_str()) {
                        msg.text = msg.text.replace(secret.as_str(), "[REDACTED]");
                    }
                }
            }
            if let Some(ref mut handoff) = copy.handoff {
                if let Some(ref mut text) = handoff.message {
                    for secret in &secret_vals {
                        if text.contains(secret.as_str()) {
                            *text = text.replace(secret.as_str(), "[REDACTED]");
                        }
                    }
                }
            }
        }
        copy
    }

    pub fn format_markdown(&self, redact_secrets: bool) -> String {
        let source_owned;
        let source = if redact_secrets {
            source_owned = self.redact_secrets_clone();
            &source_owned
        } else {
            self
        };

        let (done, total) = source.progress();
        let mut out = String::new();
        out.push_str(&format!("# {} (`{}`)\n", source.title, source.id));
        out.push_str(&format!(
            "Progress: {}/{} | Revision: {} | Updated: {}\n",
            done, total, source.revision, source.updated_at
        ));
        if let Some(handoff) = &source.handoff {
            out.push_str(&format!(
                "Last handoff #{}: {} ({})\n",
                handoff.sequence,
                handoff.reason,
                handoff.message.as_deref().unwrap_or("no message")
            ));
        }
        out.push('\n');

        for (i, step) in source.steps.iter().enumerate() {
            out.push_str(&format!(
                "{}. [{}] {} (`{}`)\n",
                i + 1,
                step.status.glyph(),
                step.title,
                step.id
            ));
            if let Some(note) = &step.note {
                out.push_str(&format!("   User note: {}\n", note));
            }
            if let Some(agent_note) = &step.agent_note {
                out.push_str(&format!("   Agent reply: {}\n", agent_note));
            }
            for input in &step.inputs {
                if let Some(val) = &input.value {
                    if !val.is_empty() {
                        let shown = if input.secret && redact_secrets {
                            "[REDACTED]".to_string()
                        } else {
                            val.clone()
                        };
                        out.push_str(&format!("   Input `{}` = {}\n", input.key, shown));
                    }
                }
            }
            if let Some(res) = &step.last_output {
                out.push_str(&format!(
                    "   Last run (`{}`) → exit {} ({}ms)\n",
                    res.command, res.exit_code, res.duration_ms
                ));
                if !res.stdout.trim().is_empty() {
                    let preview: String =
                        res.stdout.lines().take(4).collect::<Vec<_>>().join(" | ");
                    out.push_str(&format!("   stdout: {}\n", preview));
                }
                if !res.stderr.trim().is_empty() {
                    let preview: String =
                        res.stderr.lines().take(4).collect::<Vec<_>>().join(" | ");
                    out.push_str(&format!("   stderr: {}\n", preview));
                }
            }
        }

        if !source.messages.is_empty() {
            out.push_str("\nRecent OLED messages:\n");
            let start = source.messages.len().saturating_sub(6);
            for msg in &source.messages[start..] {
                if let Some(ref sid) = msg.step_id {
                    out.push_str(&format!(
                        "- [{} @ {}] {}\n",
                        msg.role.as_str(),
                        sid,
                        msg.text
                    ));
                } else {
                    out.push_str(&format!("- [{}] {}\n", msg.role.as_str(), msg.text));
                }
            }
        }
        out
    }

    pub fn format_export_markdown(&self) -> String {
        let (done, total) = self.progress();
        let mut out = format!("# {} ({done}/{total})\n", self.title);
        if let Some(summary) = &self.summary {
            out.push_str(&format!("\n{summary}\n"));
        }
        for (idx, step) in self.steps.iter().enumerate() {
            out.push_str(&format!("\n---\n\n{}", step.format_plain(idx)));
        }
        out
    }
}

pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace() || ch == '.' || ch == '/')
            && !prev_dash
            && !out.is_empty()
        {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() > 64 {
        out.truncate(64);
        while out.ends_with('-') {
            out.pop();
        }
    }
    out
}

pub fn utc_now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_unix_utc(secs)
}

fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

// Howard Hinnant's civil_from_days algorithm (days since 1970-01-01)
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgiving_url_and_path_deserialization() {
        let json = r#"{
            "title": "Setup OAuth & DB",
            "steps": [
                {
                    "title": "Open Credentials",
                    "urls": [
                        "https://console.cloud.google.com/apis/credentials",
                        { "label": "Docs", "url": "https://developers.google.com" }
                    ],
                    "path": "APIs & Services > Credentials -> + Create",
                    "items": [
                        { "content": "SELECT * FROM users;" }
                    ]
                },
                {
                    "id": "custom-id",
                    "title": "Array Path",
                    "path": ["Settings", "API Keys"]
                }
            ]
        }"#;

        let mut guide: Guide = serde_json::from_str(json).expect("valid guide JSON");
        guide.normalize();

        assert_eq!(guide.id, "setup-oauth-db");
        assert_eq!(guide.revision, 1);
        assert!(!guide.updated_at.is_empty());
        assert_eq!(guide.steps[0].id, "step-1");
        assert_eq!(guide.steps[1].id, "custom-id");
        assert_eq!(guide.steps[0].urls.len(), 2);
        assert_eq!(guide.steps[0].urls[0].label, None);
        assert_eq!(guide.steps[0].urls[1].label.as_deref(), Some("Docs"));
        assert_eq!(
            guide.steps[0].path,
            vec!["APIs & Services", "Credentials", "+ Create"]
        );
        assert_eq!(guide.steps[1].path, vec!["Settings", "API Keys"]);
        assert_eq!(guide.steps[0].items[0].kind, CopyKind::Code);
    }

    #[test]
    fn step_lookup_by_one_based_index_and_id() {
        let mut guide: Guide = serde_json::from_str(
            r#"{
                "title": "Test",
                "steps": [
                    { "id": "create-app", "title": "Create" },
                    { "title": "Verify" }
                ]
            }"#,
        )
        .unwrap();
        guide.normalize();

        assert_eq!(guide.find_step_index("1"), Some(0));
        assert_eq!(guide.find_step_index("create-app"), Some(0));
        assert_eq!(guide.find_step_index("2"), Some(1));
        assert_eq!(guide.find_step_index("step-2"), Some(1));
        assert_eq!(guide.find_step_index("3"), None);
        assert_eq!(guide.find_step_index("missing"), None);
    }

    #[test]
    fn format_markdown_redacts_secrets_when_requested() {
        let mut guide: Guide = serde_json::from_str(
            r#"{
                "title": "Secrets",
                "steps": [
                    {
                        "title": "Paste Key",
                        "status": "done",
                        "inputs": [
                            { "key": "client_id", "value": "pub-123", "secret": false },
                            { "key": "client_secret", "value": "top-secret-xyz", "secret": true }
                        ]
                    }
                ]
            }"#,
        )
        .unwrap();
        guide.normalize();

        let redacted = guide.format_markdown(true);
        assert!(redacted.contains("pub-123"));
        assert!(!redacted.contains("top-secret-xyz"));
        assert!(redacted.contains("[REDACTED]"));

        let unredacted = guide.format_markdown(false);
        assert!(unredacted.contains("top-secret-xyz"));
    }

    #[test]
    fn unix_epoch_formats_cleanly() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_765_841_000), "2025-12-15T23:23:20Z");
    }

    #[test]
    fn legacy_guide_without_messages_deserializes_and_skips_empty_messages() {
        let json = r#"{
            "title": "Legacy Guide",
            "steps": [{ "title": "Step One" }]
        }"#;
        let mut guide: Guide = serde_json::from_str(json).unwrap();
        guide.normalize();
        assert!(guide.messages.is_empty());

        let serialized = serde_json::to_string(&guide).unwrap();
        assert!(!serialized.contains("\"messages\""));
    }

    #[test]
    fn push_message_assigns_monotonic_ids_and_caps_at_max() {
        let mut guide: Guide = serde_json::from_str(r#"{"title":"Cap Test","steps":[]}"#).unwrap();
        guide.normalize();
        assert_eq!(guide.push_message(OledRole::Sys, None, "   "), None);

        for i in 1..=(MAX_OLED_MESSAGES + 15) {
            let id = guide
                .push_message(OledRole::Sys, Some("s1".to_string()), format!("Msg {i}"))
                .unwrap();
            assert_eq!(id, i as u64);
        }
        assert_eq!(guide.messages.len(), MAX_OLED_MESSAGES);
        assert_eq!(guide.messages.first().unwrap().id, 16);
        assert_eq!(
            guide.messages.last().unwrap().id,
            (MAX_OLED_MESSAGES + 15) as u64
        );

        // Normalize fixes zero or non-monotonic IDs
        guide.messages[0].id = 0;
        guide.messages[1].id = 0;
        guide.normalize();
        assert!(guide.messages[0].id >= 1);
        assert!(guide.messages[1].id > guide.messages[0].id);
    }

    #[test]
    fn redact_secrets_scrubs_inputs_messages_and_handoff() {
        let mut guide: Guide = serde_json::from_str(
            r#"{
                "title": "Secret Leak Guard",
                "steps": [
                    {
                        "id": "keys",
                        "title": "Keys",
                        "inputs": [
                            { "key": "client_id", "value": "pub-9999", "secret": false },
                            { "key": "client_secret", "value": "ghp_superSecret1234", "secret": true },
                            { "key": "pin", "value": "123", "secret": true }
                        ]
                    }
                ]
            }"#,
        )
        .unwrap();
        guide.normalize();
        guide.push_message(
            OledRole::User,
            Some("keys".to_string()),
            "Check token ghp_superSecret1234 with pub-9999 and 123",
        );
        guide.handoff = Some(HandoffEvent {
            sequence: 1,
            reason: HandoffReason::Ping,
            step_id: Some("keys".to_string()),
            message: Some("Using ghp_superSecret1234 now".to_string()),
            timestamp: utc_now_iso(),
        });

        let redacted = guide.redact_secrets_clone();
        assert_eq!(
            redacted.steps[0].inputs[1].value.as_deref(),
            Some("[REDACTED]")
        );
        assert_eq!(
            redacted.steps[0].inputs[2].value.as_deref(),
            Some("[REDACTED]")
        );
        assert!(!redacted.messages[0].text.contains("ghp_superSecret1234"));
        assert!(redacted.messages[0].text.contains("[REDACTED]"));
        assert!(redacted.messages[0].text.contains("pub-9999"));
        assert!(redacted.messages[0].text.contains("123")); // <4 chars not scrubbed from prose
        assert_eq!(
            redacted.handoff.as_ref().unwrap().message.as_deref(),
            Some("Using [REDACTED] now")
        );

        let md = guide.format_markdown(true);
        assert!(md.contains("Recent OLED messages:"));
        assert!(!md.contains("ghp_superSecret1234"));
        assert!(md.contains("[REDACTED]"));
    }
}
