use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};

const QUERY: &str = "query($q:String!,$org:String!){organization(login:$org){repositories(privacy:PRIVATE){totalCount}} search(query:$q,type:ISSUE,first:100){nodes{... on PullRequest{number title url baseRefName repository{nameWithOwner}}}}}";
const MAX_ALERTS: usize = 3;

#[derive(Clone, Deserialize)]
pub struct Repository {
    #[serde(rename = "nameWithOwner")]
    pub name: String,
}

#[derive(Clone, Deserialize)]
pub struct Pr {
    pub repository: Repository,
    pub number: u64,
    pub title: String,
    pub url: String,
    #[serde(rename = "baseRefName")]
    pub base: String,
}

impl Pr {
    pub fn key(&self) -> String {
        format!("{}#{}@{}", self.repository.name, self.number, self.base)
    }
}

#[derive(Default)]
pub struct Report {
    pub open: usize,
    pub wrong: Vec<Pr>,
    pub organization_missing: bool,
    pub access_uncertain: bool,
}

fn gh(path: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .trim()
            .chars()
            .take(140)
            .collect());
    }
    String::from_utf8(out.stdout).map_err(|_| "Invalid GitHub response".into())
}

pub fn check(path: &Path, org: &str, base: &str) -> Result<Report, String> {
    if org.is_empty()
        || !org.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || base.trim().is_empty()
    {
        return Err("Enter a GitHub organization and base branch.".into());
    }
    let data = gh(
        path,
        &[
            "api",
            "graphql",
            "-f",
            &format!("q=is:pr is:open author:@me org:{org}"),
            "-f",
            &format!("org={org}"),
            "-f",
            &format!("query={QUERY}"),
        ],
    )?;
    let v: serde_json::Value =
        serde_json::from_str(&data).map_err(|_| "Invalid GitHub response")?;
    let nodes = v
        .pointer("/data/search/nodes")
        .and_then(|n| n.as_array())
        .ok_or("GitHub search returned no result")?;
    let prs = nodes
        .iter()
        .filter_map(|v| serde_json::from_value::<Pr>(v.clone()).ok())
        .filter(|p| {
            valid_repo(&p.repository.name)
                && p.repository
                    .name
                    .split('/')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case(org))
                && p.url == format!("https://github.com/{}/pull/{}", p.repository.name, p.number)
        })
        .collect::<Vec<_>>();
    Ok(Report {
        open: prs.len(),
        organization_missing: v.pointer("/data/organization").is_none_or(|n| n.is_null()),
        access_uncertain: prs.is_empty()
            && v.pointer("/data/organization/repositories/totalCount")
                .and_then(|n| n.as_u64())
                == Some(0),
        wrong: prs.into_iter().filter(|p| p.base != base).collect(),
    })
}

fn valid_repo(repo: &str) -> bool {
    let Some((org, name)) = repo.split_once('/') else {
        return false;
    };
    [org, name].iter().all(|s| {
        !s.is_empty()
            && !matches!(*s, "." | "..")
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })
}

pub fn retarget(path: &Path, pr: &Pr, base: &str) -> Result<(), String> {
    if !valid_repo(&pr.repository.name) || pr.number == 0 || base.trim().is_empty() {
        return Err("Invalid pull request".into());
    }
    let actual = gh(
        path,
        &[
            "api",
            "-X",
            "PATCH",
            &format!("repos/{}/pulls/{}", pr.repository.name, pr.number),
            "-f",
            &format!("base={base}"),
            "--jq",
            ".base.ref",
        ],
    )?;
    if actual.trim() == base {
        Ok(())
    } else {
        Err("GitHub did not confirm the new base.".into())
    }
}

pub fn notices(report: &Report, warned: &mut BTreeSet<String>) -> Vec<Pr> {
    let fresh = report
        .wrong
        .iter()
        .filter(|p| !warned.contains(&p.key()))
        .take(MAX_ALERTS)
        .cloned()
        .collect();
    *warned = report.wrong.iter().map(Pr::key).collect();
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pull(n: u64, b: &str) -> Pr {
        Pr {
            repository: Repository {
                name: "fixture/tools".into(),
            },
            number: n,
            title: "Sample change".into(),
            url: format!("https://github.com/fixture/tools/pull/{n}"),
            base: b.into(),
        }
    }
    #[test]
    fn sends_three_notifications_then_rearms_on_correction_and_base_change() {
        let mut warned = BTreeSet::new();
        let mut report = Report {
            wrong: (1..=4).map(|n| pull(n, "release")).collect(),
            ..Default::default()
        };
        assert_eq!(notices(&report, &mut warned).len(), 3);
        assert!(notices(&report, &mut warned).is_empty());
        report.wrong.remove(0);
        report.wrong[0].base = "staging".into();
        assert_eq!(notices(&report, &mut warned)[0].number, 2);
        report.wrong.push(pull(1, "release"));
        assert_eq!(notices(&report, &mut warned)[0].number, 1);
    }
    #[test]
    fn rejects_non_repository_paths_and_invalid_org_before_invoking_cli() {
        for repo in ["foo/..", "x/a/b", "/repo", "foo/", "foo/a?branch=x"] {
            assert!(!valid_repo(repo))
        }
        assert!(valid_repo("fixture/block-test.rs"));
        assert_eq!(
            check(Path::new("/not-a-cli"), "foo repo:other", "main")
                .err()
                .unwrap(),
            "Enter a GitHub organization and base branch."
        );
    }
}
