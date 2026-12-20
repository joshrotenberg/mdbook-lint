//! Per-rule fire/clean corpus run through the CLI (#470).
//!
//! Layout: `tests/rule-corpus/<provider>/<RULE>/{fire,clean}/<name>.md`. An
//! optional `<name>.toml` next to a fixture is passed as `--config`.
//!
//! Each fixture is copied into a fresh temporary directory, so no repository
//! configuration is discovered, and linted with
//! `mdbook-lint lint --output json --enable <RULE>`:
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
//! Rules whose documented behavior the CLI does not produce are listed in
//! `KNOWN_FAILURES` and asserted by equality. The list may only shrink.

mod common;

use common::cli_command;
use mdbook_lint_core::PluginRegistry;
use mdbook_lint_rulesets::{MdBookRuleProvider, StandardRuleProvider};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Providers whose every rule must have fire and clean fixtures.
const COMPLETE_PROVIDERS: &[&str] = &["standard"];

/// Fixtures that do not yet behave as documented, as `RULE/kind/name`.
/// Tracked by #549. May only shrink.
const KNOWN_FAILURES: &[&str] = &[
    "MD042/fire/empty-link",
    "MD043/clean/required-headings",
    "MD056/fire/extra-cell",
];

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

fn read_dir_sorted(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| e.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    };
    entries.sort();
    entries
}

/// Every fixture under `provider`, in path order.
fn fixtures(provider: &str) -> Vec<Fixture> {
    let mut found = Vec::new();
    for rule_dir in read_dir_sorted(&corpus_root().join(provider)) {
        if !rule_dir.is_dir() {
            continue;
        }
        let rule = rule_dir.file_name().unwrap().to_string_lossy().to_string();
        for kind in ["fire", "clean"] {
            for path in read_dir_sorted(&rule_dir.join(kind)) {
                if path.extension().is_some_and(|e| e == "md") {
                    let config = path.with_extension("toml");
                    found.push(Fixture {
                        rule: rule.clone(),
                        kind: kind.to_string(),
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
fn reported_rules(fixture: &Fixture) -> Vec<String> {
    let dir = TempDir::new().unwrap();
    // A Windows checkout may convert fixtures to CRLF; lint the bytes as
    // authored so line-ending sensitive rules see the same input everywhere.
    let markdown = std::fs::read_to_string(&fixture.markdown)
        .unwrap()
        .replace("\r\n", "\n");
    std::fs::write(dir.path().join("doc.md"), markdown).unwrap();

    let mut command = cli_command();
    command
        .current_dir(dir.path())
        .args(["lint", "--output", "json", "--enable", &fixture.rule]);
    if let Some(config) = &fixture.config {
        std::fs::copy(config, dir.path().join("rule.toml")).unwrap();
        command.args(["--config", "rule.toml"]);
    }
    command.arg("doc.md");

    let output = command.output().expect("CLI runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let json: serde_json::Value = serde_json::from_str(&stdout).unwrap_or_else(|e| {
        panic!(
            "{}: CLI did not print JSON ({e})\nstdout: {stdout}\nstderr: {}",
            fixture.key(),
            String::from_utf8_lossy(&output.stderr)
        )
    });

    json["files"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|file| file["violations"].as_array().into_iter().flatten())
        .filter_map(|v| v["rule_id"].as_str().map(str::to_string))
        .collect()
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

    let known: BTreeSet<String> = KNOWN_FAILURES.iter().map(|s| s.to_string()).collect();
    let new: Vec<String> = failures
        .iter()
        .filter(|(key, _)| !known.contains(*key))
        .map(|(key, problem)| format!("{key}: {problem}"))
        .collect();
    assert!(
        new.is_empty(),
        "corpus fixtures failed:\n  {}",
        new.join("\n  ")
    );

    let fixed: Vec<&String> = known
        .iter()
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
        let present = fixtures(provider);
        for rule in registered {
            for kind in ["fire", "clean"] {
                if !present.iter().any(|f| &f.rule == rule && f.kind == kind) {
                    missing.push(format!("{provider}/{rule}/{kind}"));
                }
            }
        }
    }

    assert!(
        missing.is_empty(),
        "rules without corpus fixtures (add a .md file under tests/rule-corpus/):\n  {}",
        missing.join("\n  ")
    );
}

#[test]
fn corpus_directories_name_registered_rules() {
    let rules = provider_rules();
    let mut unknown = Vec::new();

    for dir in read_dir_sorted(&corpus_root()) {
        let provider = dir.file_name().unwrap().to_string_lossy().to_string();
        let Some(registered) = rules.get(provider.as_str()) else {
            unknown.push(provider);
            continue;
        };
        for rule_dir in read_dir_sorted(&dir) {
            let rule = rule_dir.file_name().unwrap().to_string_lossy().to_string();
            if !registered.contains(&rule) {
                unknown.push(format!("{provider}/{rule}"));
            }
        }
    }

    assert!(
        unknown.is_empty(),
        "corpus directories that match no registered provider or rule: {unknown:?}"
    );
}
