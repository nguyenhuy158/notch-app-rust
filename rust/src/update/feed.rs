use serde::Deserialize;
use std::process::Command;
pub const PROJECT: &str = "https://github.com/nguyenhuy158/notch-app-rust";
const RELEASES: &str = "https://api.github.com/repos/nguyenhuy158/notch-app-rust/releases";
const PREFIX: &str = "macos-v";
const PAGE_SIZE: usize = 100;
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
}
#[derive(Copy, Clone, PartialOrd, Ord, PartialEq, Eq, Debug)]
pub struct Version([u32; 3]);
impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let mut nums = s.split('.');
        let mut numbers = [0; 3];
        for n in &mut numbers {
            let v = nums.next()?;
            if v.is_empty()
                || !v.bytes().all(|b| b.is_ascii_digit())
                || (v.len() > 1 && v.starts_with('0'))
            {
                return None;
            }
            *n = v.parse().ok()?;
        }
        nums.next().is_none().then_some(Self(numbers))
    }
    pub fn page(self) -> String {
        format!("{PROJECT}/releases/tag/{PREFIX}{self}")
    }
}
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}
fn newest(releases: &[Release]) -> Option<Version> {
    releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let version = Version::parse(r.tag_name.strip_prefix(PREFIX)?)?;
            let name = format!("Notch-macOS-{version}-arm64.zip");
            r.assets.iter().any(|a| a.name == name).then_some(version)
        })
        .max()
}
pub fn latest() -> Option<Version> {
    let mut best = None;
    for page in 1.. {
        let url = format!("{RELEASES}?per_page={PAGE_SIZE}&page={page}");
        let out = Command::new("/usr/bin/curl")
            .args([
                "-q",
                "--silent",
                "--fail",
                "--max-time",
                "12",
                "--proto",
                "=https",
                "--user-agent",
                "Notch-macOS-update-check",
                &url,
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let releases: Vec<Release> = serde_json::from_slice(&out.stdout).ok()?;
        best = best.max(newest(&releases));
        if releases.len() < PAGE_SIZE {
            return best;
        }
    }
    None
}
#[test]
fn only_shipped_stable_macos_assets_are_candidates() {
    let entry = |tag: &str, asset: &str| Release {
        tag_name: String::from(tag),
        draft: false,
        prerelease: false,
        assets: vec![Asset {
            name: String::from(asset),
        }],
    };
    let mut draft = entry("macos-v5.0.0", "Notch-macOS-5.0.0-arm64.zip");
    draft.draft = true;
    let mut preview = entry("macos-v4.0.0", "Notch-macOS-4.0.0-arm64.zip");
    preview.prerelease = true;
    assert_eq!(
        newest(&[
            entry("ubuntu-v9.0.0", "notch.deb"),
            draft,
            preview,
            entry("macos-v3.0.0", "Source.tar.gz"),
            entry("macos-v1.9.0", "Notch-macOS-1.9.0-arm64.zip"),
            entry("macos-v1.10.0", "Notch-macOS-1.10.0-arm64.zip")
        ]),
        Version::parse("1.10.0")
    );
    for invalid in ["1.2", "-1.2.3", "1.0.0-beta", "01.2.3", "1.2.3/next"] {
        assert_eq!(Version::parse(invalid), None)
    }
}
