//! Sweep every rule for frontmatter line offsets (#500, #507).
//!
//! Lints one fixture with every registered document rule, plain and behind a
//! YAML frontmatter block, and requires every violation and every fix range to
//! move down by exactly the frontmatter height. Per-rule tests only protect
//! rules someone thought to test; this one covers every rule the fixture
//! triggers, including rules added later.
//!
//! ## Known gaps
//!
//! Rules that still report the wrong line are listed in `KNOWN_FAILURES` and
//! asserted by equality, not as a floor. A new failure fails the test, and so
//! does fixing a listed rule until it is removed. The list may only shrink.

use mdbook_lint_core::{Document, PluginRegistry, Violation};
use mdbook_lint_rulesets::{MdBookRuleProvider, StandardRuleProvider};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Rules that do not yet offset their lines correctly. Tracked by #546.
/// May only shrink.
const KNOWN_FAILURES: &[&str] = &["MD046", "MD048", "MD058", "MDBOOK002"];

/// Rules whose violations legitimately change with frontmatter.
///
/// MD041 is satisfied by a `title:` key, as in markdownlint, so it correctly
/// does not fire when the frontmatter is present.
const EXCLUDED: &[&str] = &["MD041"];

/// The fixture must trigger at least this many rules, so an edit to it cannot
/// quietly shrink coverage.
const MIN_RULES_TRIGGERED: usize = 50;

/// Two keys and a flow sequence: the shapes that broke MD003 and MD052.
const FRONTMATTER: &str = "---\ntitle: T\ntags: [a, b]\n---\n\n";

fn fixture() -> String {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontmatter_offset/body.md");
    // A Windows checkout may convert the fixture to CRLF. Mixing that with the
    // LF frontmatter would change how the document parses, not the offsets.
    std::fs::read_to_string(&path)
        .expect("fixture reads")
        .replace("\r\n", "\n")
}

fn registry() -> PluginRegistry {
    let mut registry = PluginRegistry::new();
    registry
        .register_provider(Box::new(StandardRuleProvider))
        .expect("standard provider registers");
    registry
        .register_provider(Box::new(MdBookRuleProvider))
        .expect("mdbook provider registers");
    #[cfg(feature = "content")]
    registry
        .register_provider(Box::new(mdbook_lint_rulesets::ContentRuleProvider))
        .expect("content provider registers");
    #[cfg(feature = "adr")]
    registry
        .register_provider(Box::new(mdbook_lint_rulesets::AdrRuleProvider))
        .expect("adr provider registers");
    registry
}

/// Compare one rule's violations plain and with frontmatter. Returns a
/// description of the first mismatch.
fn compare(plain: &[Violation], shifted: &[Violation], offset: usize) -> Option<String> {
    if plain.len() != shifted.len() {
        return Some(format!(
            "{} violation(s) plain, {} with frontmatter",
            plain.len(),
            shifted.len()
        ));
    }

    let key = |v: &Violation| (v.line, v.column, v.message.clone());
    let mut plain: Vec<_> = plain.iter().collect();
    let mut shifted: Vec<_> = shifted.iter().collect();
    plain.sort_by_key(|v| key(v));
    shifted.sort_by_key(|v| key(v));

    for (p, s) in plain.iter().zip(&shifted) {
        if s.line != p.line + offset {
            return Some(format!(
                "line {} plain, {} with frontmatter, expected {}: {}",
                p.line,
                s.line,
                p.line + offset,
                p.message
            ));
        }
        match (&p.fix, &s.fix) {
            (Some(pf), Some(sf)) => {
                if sf.start.line != pf.start.line + offset || sf.end.line != pf.end.line + offset {
                    return Some(format!(
                        "fix range {}..{} plain, {}..{} with frontmatter: {}",
                        pf.start.line, pf.end.line, sf.start.line, sf.end.line, p.message
                    ));
                }
            }
            (None, None) => {}
            _ => return Some(format!("fix presence differs: {}", p.message)),
        }
    }
    None
}

#[test]
fn every_rule_offsets_lines_by_frontmatter_height() {
    let body = fixture();
    let offset = FRONTMATTER.matches('\n').count();
    let plain_doc = Document::new(body.clone(), PathBuf::from("chapter.md")).unwrap();
    let shifted_doc =
        Document::new(format!("{FRONTMATTER}{body}"), PathBuf::from("chapter.md")).unwrap();

    let registry = registry();
    let engine = registry.create_engine().expect("engine builds");

    let mut triggered = BTreeSet::new();
    let mut failures = BTreeSet::new();
    let mut details = Vec::new();

    for id in engine.available_rules() {
        if EXCLUDED.contains(&id) {
            continue;
        }
        let rule = engine.registry().get_rule(id).expect("rule resolves");
        let plain = rule.check(&plain_doc).expect("rule runs on plain body");
        let shifted = rule
            .check(&shifted_doc)
            .expect("rule runs with frontmatter");

        if !plain.is_empty() || !shifted.is_empty() {
            triggered.insert(id.to_string());
        }
        if let Some(detail) = compare(&plain, &shifted, offset) {
            failures.insert(id.to_string());
            details.push(format!("{id}: {detail}"));
        }
    }

    assert!(
        triggered.len() >= MIN_RULES_TRIGGERED,
        "the fixture triggers {} rules, fewer than {MIN_RULES_TRIGGERED}: {:?}",
        triggered.len(),
        triggered
    );

    let known: BTreeSet<String> = KNOWN_FAILURES.iter().map(|s| s.to_string()).collect();
    let new: Vec<_> = details
        .iter()
        .filter(|d| !known.contains(d.split(':').next().unwrap()))
        .collect();
    assert!(
        new.is_empty(),
        "rules report the wrong line behind frontmatter:\n  {}",
        new.iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n  ")
    );

    let fixed: Vec<_> = known.difference(&failures).collect();
    assert!(
        fixed.is_empty(),
        "these rules now pass and must be removed from KNOWN_FAILURES: {fixed:?}"
    );
}
