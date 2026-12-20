//! Per-rule fire/clean corpus run through the CLI (#470).
//!
//! Layout: `tests/rule-corpus/<provider>/<RULE>/{fire,clean}/<name>.md`. An
//! optional `<name>.toml` next to a fixture is passed as `--config`.
//!
//! Each fixture is copied into a fresh temporary directory and linted with
//! `mdbook-lint lint --output json --enable <RULE> --config rule.toml`, where
//! `rule.toml` is the sidecar or an empty file, so no other config is
//! discovered. A run with unexpected stderr output, an exit status that
//! disagrees with `has_errors`, or a malformed report fails outright. Then:
//!
//! - a `fire` fixture must report the rule at least once;
//! - a `clean` fixture must not report it;
//! - neither may report any other rule, which would mean `--enable` or the
//!   provider wiring let another rule through.
//!
//! Unit tests call rules directly. This corpus covers the path users take:
//! provider registration, `--enable`, config files and JSON output.
//!
//! ## Coverage
//!
//! Every registered rule of a provider in `COMPLETE_PROVIDERS` must have at
//! least one `fire` and one `clean` fixture. Providers are added to that list
//! as they are migrated.
//!
//! ## Known gaps
//!
//! Fixtures whose documented behavior the CLI does not produce are listed in
//! `KNOWN_FAILURES` with the exact problem, and asserted by equality. They do
//! not count as coverage. A rule and kind left with no passing fixture is
//! listed in `KNOWN_COVERAGE_GAPS`. Both lists may only shrink.

mod common;

use common::cli_command;
use mdbook_lint_core::PluginRegistry;
use mdbook_lint_rulesets::{MdBookRuleProvider, StandardRuleProvider};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Providers whose every rule must have fire and clean fixtures.
const COMPLETE_PROVIDERS: &[&str] = &["standard"];

/// Fixtures that do not yet behave as documented: `RULE/kind/name` and the
/// exact problem the runner reports. A known failure that starts failing a
/// different way fails the test. Tracked by #549. May only shrink.
const KNOWN_FAILURES: &[(&str, &str)] = &[
    ("MD042/fire/empty-link", "rule did not fire"),
    ("MD043/clean/required-headings", "rule fired 2 time(s)"),
    ("MD056/fire/extra-cell", "rule did not fire"),
];

/// `provider/RULE/kind` entries with no passing fixture, because every
/// fixture for them is in `KNOWN_FAILURES`. Asserted by equality, so removing
/// a working fixture elsewhere fails the test. May only shrink.
const KNOWN_COVERAGE_GAPS: &[&str] = &["standard/MD056/fire"];

/// Subdirectories a rule directory may contain.
const KINDS: &[&str] = &["fire", "clean"];

fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/rule-corpus")
}

/// Rule IDs registered by each provider, keyed by corpus directory name.
fn provider_rules() -> BTreeMap<&'static str, BTreeSet<String>> {
    let mut providers: Vec<(&'static str, Box<dyn mdbook_lint_core::RuleProvider>)> = vec![
        ("standard", Box::new(StandardRuleProvider)),
        ("mdbook", Box::new(MdBookRuleProvider)),
    ];
    #[cfg(feature = "content")]
    providers.push((
        "content",
        Box::new(mdbook_lint_rulesets::ContentRuleProvider),
    ));
    #[cfg(feature = "adr")]
    providers.push(("adr", Box::new(mdbook_lint_rulesets::AdrRuleProvider)));

    let mut rules = BTreeMap::new();
    for (name, provider) in providers {
        let mut registry = PluginRegistry::new();
        registry
            .register_provider(provider)
            .expect("provider registers");
        let engine = registry.create_engine().expect("engine builds");
        let mut ids: BTreeSet<String> = engine
            .available_rules()
            .into_iter()
            .map(str::to_string)
            .collect();
        ids.extend(
            engine
                .registry()
                .collection_rule_ids()
                .into_iter()
                .map(str::to_string),
        );
        rules.insert(name, ids);
    }
    rules
}

struct Fixture {
    rule: String,
    kind: String,
    name: String,
    markdown: PathBuf,
    config: Option<PathBuf>,
}

impl Fixture {
    fn key(&self) -> String {
        format!("{}/{}/{}", self.rule, self.kind, self.name)
    }
}

/// Entries of `dir`, sorted. A directory that is missing reads as empty; any
/// other read error fails the test rather than skipping fixtures.
fn read_dir_sorted(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| e.unwrap().path()).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => panic!("cannot read {}: {e}", dir.display()),
    };
    entries.sort();
    entries
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().to_string()
}

/// Every fixture under `provider`, in path order.
fn fixtures(provider: &str) -> Vec<Fixture> {
    let mut found = Vec::new();
    for rule_dir in read_dir_sorted(&corpus_root().join(provider)) {
        if !rule_dir.is_dir() {
            continue;
        }
        let rule = file_name(&rule_dir);
        for kind in KINDS {
            for path in read_dir_sorted(&rule_dir.join(kind)) {
                if path.extension().is_some_and(|e| e == "md") {
                    let config = path.with_extension("toml");
                    found.push(Fixture {
                        rule: rule.clone(),
                        kind: (*kind).to_string(),
                        name: path.file_stem().unwrap().to_string_lossy().to_string(),
                        config: config.exists().then_some(config),
                        markdown: path,
                    });
                }
            }
        }
    }
    found
}

/// Lint one fixture through the CLI and return the rule IDs it reported.
///
/// Panics unless the run is well formed: no stderr output (a file that cannot
/// be read is reported there with exit status 0), an exit status that agrees
/// with `has_errors`, and a JSON report whose per-file violations add up to
/// `total_violations`.
fn reported_rules(fixture: &Fixture) -> Vec<String> {
    let dir = TempDir::new().unwrap();
    // A Windows checkout may convert fixtures to CRLF; lint the bytes as
    // authored so line-ending sensitive rules see the same input everywhere.
    let markdown = std::fs::read_to_string(&fixture.markdown)
        .unwrap()
        .replace("\r\n", "\n");
    std::fs::write(dir.path().join("doc.md"), markdown).unwrap();

    // Always pass a config file, so no parent directory's config is
    // discovered. Fixtures without a sidecar get an empty one.
    let config = match &fixture.config {
        Some(path) => std::fs::read_to_string(path).unwrap(),
        None => String::new(),
    };
    std::fs::write(dir.path().join("rule.toml"), config).unwrap();

    let output = cli_command()
        .current_dir(dir.path())
        .args(["lint", "--output", "json", "--enable", &fixture.rule])
        .args(["--config", "rule.toml", "doc.md"])
        .output()
        .expect("CLI runs");
    let key = fixture.key();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // The only stderr output allowed is the notice for a deprecated target rule.
    let deprecation = format!("Warning: Rule {} is deprecated", fixture.rule);
    let unexpected: Vec<&str> = stderr
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with(&deprecation))
        .collect();
    assert!(
        unexpected.is_empty(),
        "{key}: CLI wrote to stderr: {stderr}"
    );

    let json: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("{key}: CLI did not print JSON ({e})\nstdout: {stdout}"));
    let files = json["files"]
        .as_array()
        .unwrap_or_else(|| panic!("{key}: report has no files array: {stdout}"));
    let total = json["total_violations"]
        .as_u64()
        .unwrap_or_else(|| panic!("{key}: report has no total_violations: {stdout}"));
    let has_errors = json["has_errors"]
        .as_bool()
        .unwrap_or_else(|| panic!("{key}: report has no has_errors: {stdout}"));

    let mut reported = Vec::new();
    for file in files {
        assert_eq!(file["file"], "doc.md", "{key}: report names another file");
        let violations = file["violations"]
            .as_array()
            .unwrap_or_else(|| panic!("{key}: file entry has no violations array"));
        for violation in violations {
            let id = violation["rule_id"]
                .as_str()
                .unwrap_or_else(|| panic!("{key}: violation without rule_id"));
            reported.push(id.to_string());
        }
    }
    assert_eq!(
        reported.len() as u64,
        total,
        "{key}: total_violations disagrees with the listed violations"
    );
    assert_eq!(
        output.status.code(),
        Some(i32::from(has_errors)),
        "{key}: exit status does not match has_errors"
    );
    reported
}

#[test]
fn every_fixture_behaves_as_its_directory_says() {
    let mut failures = BTreeMap::new();
    let mut seen = 0;

    for provider in provider_rules().keys() {
        for fixture in fixtures(provider) {
            seen += 1;
            let reported = reported_rules(&fixture);
            let target = reported.iter().filter(|id| **id == fixture.rule).count();
            let others: BTreeSet<_> = reported.iter().filter(|id| **id != fixture.rule).collect();

            let problem = if !others.is_empty() {
                Some(format!("other rules reported: {others:?}"))
            } else if fixture.kind == "fire" && target == 0 {
                Some("rule did not fire".to_string())
            } else if fixture.kind == "clean" && target > 0 {
                Some(format!("rule fired {target} time(s)"))
            } else {
                None
            };
            if let Some(problem) = problem {
                failures.insert(fixture.key(), problem);
            }
        }
    }

    assert!(seen > 0, "no fixtures found under {:?}", corpus_root());

    let known: BTreeMap<String, String> = KNOWN_FAILURES
        .iter()
        .map(|(key, problem)| (key.to_string(), problem.to_string()))
        .collect();
    let new: Vec<String> = failures
        .iter()
        .filter(|(key, problem)| known.get(*key) != Some(*problem))
        .map(|(key, problem)| format!("{key}: {problem}"))
        .collect();
    assert!(
        new.is_empty(),
        "corpus fixtures failed:\n  {}",
        new.join("\n  ")
    );

    let fixed: Vec<&String> = known
        .keys()
        .filter(|key| !failures.contains_key(*key))
        .collect();
    assert!(
        fixed.is_empty(),
        "these fixtures now pass and must be removed from KNOWN_FAILURES: {fixed:?}"
    );
}

#[test]
fn complete_providers_cover_every_rule() {
    let rules = provider_rules();
    let mut missing = Vec::new();

    for provider in COMPLETE_PROVIDERS {
        let registered = rules
            .get(provider)
            .unwrap_or_else(|| panic!("unknown provider {provider}"));
        // A fixture listed in KNOWN_FAILURES does not show the rule working,
        // so it does not count as coverage.
        let present: Vec<Fixture> = fixtures(provider)
            .into_iter()
            .filter(|f| !KNOWN_FAILURES.iter().any(|(key, _)| *key == f.key()))
            .collect();
        for rule in registered {
            for kind in KINDS {
                if !present.iter().any(|f| &f.rule == rule && f.kind == *kind) {
                    missing.push(format!("{provider}/{rule}/{kind}"));
                }
            }
        }
    }

    let missing: BTreeSet<&str> = missing.iter().map(String::as_str).collect();
    let known: BTreeSet<&str> = KNOWN_COVERAGE_GAPS.iter().copied().collect();
    let unexplained: Vec<&str> = missing.difference(&known).copied().collect();
    let closed: Vec<&str> = known.difference(&missing).copied().collect();

    assert!(
        unexplained.is_empty(),
        "rules without corpus fixtures (add a .md file under tests/rule-corpus/):\n  {}",
        unexplained.join("\n  ")
    );
    assert!(
        closed.is_empty(),
        "these gaps are covered now and must be removed from KNOWN_COVERAGE_GAPS: {closed:?}"
    );
}

#[test]
fn corpus_directories_name_registered_rules() {
    let rules = provider_rules();
    let mut unknown = Vec::new();

    for dir in read_dir_sorted(&corpus_root()) {
        let provider = file_name(&dir);
        let Some(registered) = rules.get(provider.as_str()) else {
            unknown.push(provider);
            continue;
        };
        for rule_dir in read_dir_sorted(&dir) {
            let rule = file_name(&rule_dir);
            if !registered.contains(&rule) {
                unknown.push(format!("{provider}/{rule}"));
            }
            // Anything other than fire/ and clean/ would be skipped silently.
            for kind_dir in read_dir_sorted(&rule_dir) {
                let kind = file_name(&kind_dir);
                if !kind_dir.is_dir() || !KINDS.contains(&kind.as_str()) {
                    unknown.push(format!("{provider}/{rule}/{kind}"));
                    continue;
                }
                for file in read_dir_sorted(&kind_dir) {
                    let ok = match file.extension().and_then(|e| e.to_str()) {
                        Some("md") => true,
                        Some("toml") => file.with_extension("md").exists(),
                        _ => false,
                    };
                    if !ok {
                        unknown.push(format!("{provider}/{rule}/{kind}/{}", file_name(&file)));
                    }
                }
            }
        }
    }

    assert!(
        unknown.is_empty(),
        "corpus entries that are not a registered provider, a registered rule, \
         fire/ or clean/, or a fixture (.md, or .toml next to one): {unknown:?}"
    );
}
