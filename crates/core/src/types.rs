use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub platform_id: String,
    pub account_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Media {
    pub path: PathBuf,
    pub mime: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Schedule {
    pub at: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Draft {
    pub revision: u64,
    pub publisher: String,
    pub target: Target,
    pub text: String,
    pub media: Vec<Media>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            revision: 0,
            publisher: "zernio".into(),
            target: Target {
                platform_id: "x".into(),
                account_id: "default".into(),
            },
            text: String::new(),
            media: vec![],
            schedule: None,
        }
    }
}
impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.media.is_empty() && self.schedule.is_none()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    pub platform_id: String,
    pub account_id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_label: Option<String>,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub limit: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub schedule: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub version: u32,
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub command: Vec<String>,
    #[serde(default)]
    pub targets: Vec<Destination>,
    pub name: Option<String>,
    #[serde(default)]
    pub methods: Vec<Action>,
}
impl Manifest {
    pub fn supports_publisher_method(&self, method: &str) -> bool {
        self.kind == "publisher" && self.methods.iter().any(|m| m.id == method)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostInput {
    pub request_id: String,
    pub target: Target,
    pub text: String,
    pub media: Vec<Media>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
}
impl From<&Draft> for PostInput {
    fn from(d: &Draft) -> Self {
        Self {
            request_id: uuid::Uuid::new_v4().to_string(),
            target: d.target.clone(),
            text: d.text.clone(),
            media: d.media.clone(),
            schedule: d.schedule.clone(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Receipt {
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FooterItem {
    pub text: String,
    #[serde(default = "normal_tone")]
    pub tone: String,
}
fn normal_tone() -> String {
    "normal".into()
}
