use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub folder: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bookmark: Option<String>,
    #[serde(rename = "editorID", skip_serializing_if = "Option::is_none")]
    pub editor_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_link: Option<String>,
}
pub fn optional(value: &str) -> Option<String> {
    let v = value.trim();
    (!v.is_empty()).then(|| v.to_owned())
}
pub fn matches(project: &Project, folder_path: &str, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    [project.name.as_str(), folder_path]
        .iter()
        .any(|s| s.to_lowercase().contains(&q))
}
pub fn promote(projects: &mut Vec<Project>, id: &str) {
    if let Some(index) = projects.iter().position(|p| p.id == id) {
        let p = projects.remove(index);
        projects.insert(0, p);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_swift_projects_and_preserves_metadata() {
        let records = r#"[{"id":"a","folder":"file:///tmp/One/","name":"One","editorID":"test.editor","bookmark":"AQID","task":"Check mock"},{"id":"b","folder":"file:///tmp/Two/","name":"Two"}]"#;
        let mut p: Vec<Project> = serde_json::from_str(records).unwrap();
        assert!(matches(&p[1], "/tmp/Two", " TMP/TwO "));
        promote(&mut p, "b");
        assert_eq!(p[0].name, "Two");
        assert_eq!(p[1].bookmark.as_deref(), Some("AQID"));
        let value = serde_json::to_value(p).unwrap();
        assert_eq!(value[1]["editorID"], "test.editor");
        assert!(value[0].get("bookmark").is_none());
        assert_eq!(optional("   "), None);
    }
}
