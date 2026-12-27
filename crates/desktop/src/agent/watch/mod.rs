#![allow(dead_code)]
//! Learning by watching, off by default.
//! The person says "watch me" / "learn this", performs a task once, says "done", and names it.
//! Only semantic meaning is kept (app, window kind, control role+label+place, menu path, shortcut,
//! resulting field text, chosen file, sanitized URL). Never pixels, video, key logs, passwords,
//! secure input, private windows, kept-out apps/sites, codes or card numbers.
//! Replay always goes through the normal engine with all guards and consent rules.
pub mod record;
pub mod replay;
pub mod store;
pub mod voice;

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Maximum duration of a single recording session (15 minutes).
pub const MAX_RECORD_SECS: u64 = 15 * 60;
pub const MAX_RECORD_DURATION: Duration = Duration::from_secs(MAX_RECORD_SECS);

/// Message returned when the feature is switched off.
pub const OFF: &str = "Learn by watching is off. Turn it on in the menu first.";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    #[default]
    Normal,
    Browser,
    Dialog,
    Sheet,
    FilePicker,
    Menu,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlPlace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default)]
    pub toolbar: bool,
    /// Coarse window region ("top-left", "top-right", "bottom-left", "bottom-right", "center").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlRef {
    pub role: String,
    pub label: String,
    #[serde(default)]
    pub place: ControlPlace,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secure: bool,
}

/// One semantic user action observed while watching.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RawEvent {
    SwitchApp {
        app: String,
        #[serde(default)]
        window_kind: WindowKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        #[serde(default)]
        private_window: bool,
    },
    Navigate {
        app: String,
        url: String,
        #[serde(default)]
        private_window: bool,
    },
    Click {
        app: String,
        #[serde(default)]
        window_kind: WindowKind,
        control: ControlRef,
        #[serde(default)]
        private_window: bool,
    },
    Menu {
        app: String,
        path: Vec<String>,
        #[serde(default)]
        private_window: bool,
    },
    Shortcut {
        app: String,
        keys: String,
        #[serde(default)]
        private_window: bool,
    },
    /// Resulting text of an ordinary named field (never a keystroke log).
    FieldText {
        app: String,
        #[serde(default)]
        window_kind: WindowKind,
        control: ControlRef,
        text: String,
        #[serde(default)]
        private_window: bool,
        #[serde(default)]
        secure_input: bool,
    },
    FileChosen {
        app: String,
        path: String,
        #[serde(default)]
        private_window: bool,
    },
    AskMeHere {
        #[serde(default)]
        app: String,
        reason: String,
    },
}

/// A value that may vary when a routine is run again ("the date", "the file", etc.).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    pub key: String,
    pub label: String,
    /// Sanitized example seen during recording (never a secret).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub example: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StepAction {
    OpenApp {
        app: String,
    },
    OpenUrl {
        app: String,
        url: String,
    },
    Click {
        #[serde(default)]
        window_kind: WindowKind,
        control: ControlRef,
    },
    Menu {
        path: Vec<String>,
    },
    Shortcut {
        keys: String,
    },
    Fill {
        #[serde(default)]
        window_kind: WindowKind,
        control: ControlRef,
        value: String,
    },
    ChooseFile {
        path: String,
    },
    /// Sensitive or private step: always pause and ask the person at run time.
    AskMeHere {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineStep {
    pub summary: String,
    #[serde(default)]
    pub app: String,
    pub action: StepAction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    pub steps: Vec<RoutineStep>,
    #[serde(default)]
    pub created_at: i64,
}

impl Routine {
    /// Short plain-English list of steps and variable values for one-time user confirmation.
    pub fn plain_summary(&self) -> String {
        let mut out = String::new();
        if self.name.is_empty() {
            out.push_str("Here is what I learned:\n");
        } else {
            out.push_str(&format!("Routine “{}”:\n", self.name));
        }
        for (i, step) in self.steps.iter().enumerate() {
            out.push_str(&format!("{}. {}\n", i + 1, step.summary));
        }
        if !self.params.is_empty() {
            let names: Vec<String> = self.params.iter().map(|p| format!("{} ({})", p.label, p.key)).collect();
            out.push_str(&format!("Values that can change: {}.\n", names.join(", ")));
        }
        if self.name.is_empty() {
            out.push_str("Say a name to save it, change a step, or say “no” to discard.");
        } else {
            out.push_str(&format!("Save as “{}”? Say yes, no, or tell me what to change.", self.name));
        }
        out
    }
}
