//! MD043: Required heading structure
//!
//! This rule checks that headings follow a required structure/hierarchy pattern.

use comrak::nodes::{AstNode, NodeValue};
use mdbook_lint_core::error::Result;
use mdbook_lint_core::rule::{AstRule, RuleCategory, RuleMetadata};
use mdbook_lint_core::{
    Document,
    violation::{Severity, Violation},
};

/// Rule to check required heading structure
pub struct MD043 {
    /// Required heading patterns
    headings: Vec<String>,
    /// Compare heading text case-sensitively
    match_case: bool,
}

impl MD043 {
    /// Create a new MD043 rule with default heading structure
    pub fn new() -> Self {
        Self {
            headings: Vec::new(), // No required structure by default
            match_case: false,
        }
    }

    /// Create a new MD043 rule with required heading structure
    #[allow(dead_code)]
    pub fn with_headings(headings: Vec<String>) -> Self {
        Self {
            headings,
            match_case: false,
        }
    }

    /// Create MD043 from configuration
    pub fn from_config(config: &toml::Value) -> Self {
        let mut rule = Self::new();

        // `required_headings` and `headers` are documented alternative names.
        let headings_value = ["headings", "required_headings", "headers"]
            .iter()
            .find_map(|key| config.get(*key));
        if let Some(headings_value) = headings_value
            && let Some(headings_array) = headings_value.as_array()
        {
            rule.headings = headings_array
                .iter()
                .filter_map(|v| v.as_str())
                .map(|s| s.to_string())
                .collect();
        }

        if let Some(match_case) = config.get("match_case").and_then(|v| v.as_bool()) {
            rule.match_case = match_case;
        }

        rule
    }

    /// Get line and column position for a node
    fn get_position<'a>(&self, node: &'a AstNode<'a>) -> (usize, usize) {
        let data = node.data.borrow();
        let pos = data.sourcepos;
        (pos.start.line, pos.start.column)
    }

    /// Extract text content from a heading node
    fn extract_heading_text<'a>(&self, node: &'a AstNode<'a>) -> String {
        let mut text = String::new();
        Self::collect_text_content(node, &mut text);
        text
    }

    /// Recursively collect text content from a node and its children
    fn collect_text_content<'a>(node: &'a AstNode<'a>, text: &mut String) {
        match &node.data.borrow().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(code) => text.push_str(&code.literal),
            _ => {}
        }

        for child in node.children() {
            Self::collect_text_content(child, text);
        }
    }

    /// Check if a heading matches a required pattern.
    ///
    /// A pattern written as an ATX heading (`## Usage`) must match both the
    /// level and the text. A bare pattern (`Usage`) matches the text at any
    /// level. A text of `*` matches any heading at that position (`*`, `# *`,
    /// `##*`). Text comparison is case-insensitive unless `match_case` is set.
    fn matches_pattern(&self, heading_text: &str, level: usize, pattern: &str) -> bool {
        let (pattern_level, pattern_text) = split_atx_pattern(pattern);
        if !pattern_level.is_none_or(|required| required == level) {
            return false;
        }
        let pattern_text = pattern_text.trim();
        let heading_text = heading_text.trim();
        pattern_text == "*"
            || if self.match_case {
                heading_text == pattern_text
            } else {
                heading_text.to_lowercase() == pattern_text.to_lowercase()
            }
    }

    /// Walk AST and collect headings, then validate structure
    fn check_node<'a>(&self, node: &'a AstNode<'a>, headings: &mut Vec<(usize, String, usize)>) {
        if let NodeValue::Heading(heading_data) = &node.data.borrow().value {
            let (line, _) = self.get_position(node);
            let text = self.extract_heading_text(node);
            headings.push((line, text, heading_data.level as usize));
        }

        // Recursively check children
        for child in node.children() {
            self.check_node(child, headings);
        }
    }
}

/// Split `## Usage` into `(Some(2), "Usage")`, dropping an optional closing
/// hash sequence (`## Usage ##`). `##*` is accepted as the level 2 wildcard.
/// Patterns that are not ATX headings come back as `(None, pattern)`.
fn split_atx_pattern(pattern: &str) -> (Option<usize>, &str) {
    // ATX syntax only treats spaces and tabs as separators.
    let trimmed = pattern.trim_matches([' ', '\t']);
    let hashes = trimmed.len() - trimmed.trim_start_matches('#').len();
    let rest = &trimmed[hashes..];
    if !(1..=6).contains(&hashes) {
        return (None, trimmed);
    }
    if rest == "*" {
        return (Some(hashes), rest);
    }
    if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return (None, trimmed);
    }
    let text = rest.trim_matches([' ', '\t']);
    // A closing sequence is hashes preceded by a space, or the whole text.
    let without_closing = text.trim_end_matches('#');
    let text = if without_closing.is_empty() {
        ""
    } else if without_closing.ends_with([' ', '\t']) {
        without_closing.trim_end()
    } else {
        text
    };
    (Some(hashes), text)
}

impl Default for MD043 {
    fn default() -> Self {
        Self::new()
    }
}

impl AstRule for MD043 {
    fn id(&self) -> &'static str {
        "MD043"
    }

    fn name(&self) -> &'static str {
        "required-headings"
    }

    fn description(&self) -> &'static str {
        "Required heading structure"
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::stable(RuleCategory::Structure).introduced_in("mdbook-lint v0.1.0")
    }

    fn check_ast<'a>(&self, document: &Document, ast: &'a AstNode<'a>) -> Result<Vec<Violation>> {
        let mut violations = Vec::new();

        // If no required structure is configured, skip checking
        if self.headings.is_empty() {
            return Ok(violations);
        }

        // comrak numbers lines after leading frontmatter as if the body began at line 1
        let frontmatter_offset = document.frontmatter_ast_offset(ast);

        let mut document_headings = Vec::new();
        self.check_node(ast, &mut document_headings);

        // Check if document has the required number of headings
        if document_headings.len() < self.headings.len() {
            violations.push(self.create_violation(
                format!(
                    "Document should have at least {} headings but found {}",
                    self.headings.len(),
                    document_headings.len()
                ),
                1,
                1,
                Severity::Warning,
            ));
            return Ok(violations);
        }

        // Check each required heading
        for (i, required_heading) in self.headings.iter().enumerate() {
            if i < document_headings.len() {
                let (line, actual_text, level) = &document_headings[i];
                if !self.matches_pattern(actual_text, *level, required_heading) {
                    violations.push(self.create_violation(
                        format!("Expected heading '{required_heading}' but found '{actual_text}'"),
                        *line + frontmatter_offset,
                        1,
                        Severity::Warning,
                    ));
                }
            }
        }

        Ok(violations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdbook_lint_core::rule::Rule;
    use std::path::PathBuf;

    fn create_test_document(content: &str) -> Document {
        Document::new(content.to_string(), PathBuf::from("test.md")).unwrap()
    }

    #[test]
    fn test_md043_atx_patterns_match_level_and_text() {
        let rule = MD043::with_headings(vec![
            "# Title".to_string(),
            "## Introduction".to_string(),
            "## Usage".to_string(),
        ]);
        let ok = create_test_document("# Title\n\n## Introduction\n\n## Usage\n");
        assert!(rule.check(&ok).unwrap().is_empty());

        let wrong_level = create_test_document("# Title\n\n### Introduction\n\n## Usage\n");
        let violations = rule.check(&wrong_level).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 3);
    }

    #[test]
    fn test_md043_bare_patterns_match_any_level() {
        let rule = MD043::with_headings(vec!["Title".to_string(), "Usage".to_string()]);
        let doc = create_test_document("# Title\n\n### Usage\n");
        assert!(rule.check(&doc).unwrap().is_empty());
    }

    #[test]
    fn test_md043_frontmatter_offset() {
        let rule = MD043::with_headings(vec!["# Title".to_string(), "## Usage".to_string()]);
        let doc = create_test_document("---\ntitle: T\n---\n\n# Title\n\n## Other\n");
        let violations = rule.check(&doc).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 7);
    }

    #[test]
    fn test_md043_wildcards() {
        let rule = MD043::with_headings(vec![
            "# *".to_string(),
            "## Introduction".to_string(),
            "##*".to_string(),
            "*".to_string(),
        ]);
        let ok = create_test_document("# Anything\n\n## Introduction\n\n## Else\n\n### Deep\n");
        assert!(rule.check(&ok).unwrap().is_empty());

        let wrong_level =
            create_test_document("## Anything\n\n## Introduction\n\n## Else\n\n# Top\n");
        let violations = rule.check(&wrong_level).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 1);
    }

    #[test]
    fn test_md043_match_case() {
        let doc = create_test_document("# title\n");
        let config: toml::Value = toml::from_str("headings = [\"# Title\"]").unwrap();
        assert!(MD043::from_config(&config).check(&doc).unwrap().is_empty());

        let config: toml::Value =
            toml::from_str("headings = [\"# Title\"]\nmatch_case = true").unwrap();
        assert_eq!(MD043::from_config(&config).check(&doc).unwrap().len(), 1);
    }

    #[test]
    fn test_md043_alternative_config_names() {
        let doc = create_test_document("# Other\n");
        for key in ["headings", "required_headings", "headers"] {
            let config: toml::Value = toml::from_str(&format!("{key} = [\"# Title\"]")).unwrap();
            assert_eq!(
                MD043::from_config(&config).check(&doc).unwrap().len(),
                1,
                "{key} should configure the rule"
            );
        }
    }

    #[test]
    fn test_md043_closing_hashes_in_pattern() {
        let rule = MD043::with_headings(vec!["## Usage ##".to_string()]);
        assert!(
            rule.check(&create_test_document("## Usage ##\n"))
                .unwrap()
                .is_empty()
        );
        assert_eq!(split_atx_pattern("## C#"), (Some(2), "C#"));
        assert_eq!(split_atx_pattern("## ##"), (Some(2), ""));
    }

    #[test]
    fn test_split_atx_pattern() {
        assert_eq!(split_atx_pattern("## Usage"), (Some(2), "Usage"));
        assert_eq!(split_atx_pattern("Usage"), (None, "Usage"));
        assert_eq!(split_atx_pattern("#hashtag"), (None, "#hashtag"));
        assert_eq!(split_atx_pattern("####### Seven"), (None, "####### Seven"));
        // NBSP is content, not an ATX separator
        assert_eq!(
            split_atx_pattern("## Usage\u{a0}#"),
            (Some(2), "Usage\u{a0}#")
        );
    }

    #[test]
    fn test_md043_no_required_structure() {
        let content = r#"# Any Heading

## Any Subheading

### Any Sub-subheading
"#;

        let document = create_test_document(content);
        let rule = MD043::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0); // No requirements, so no violations
    }

    #[test]
    fn test_md043_correct_structure() {
        let content = r#"# Introduction

## Getting Started

## Configuration
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md043_incorrect_heading_text() {
        let content = r#"# Introduction

## Getting Started

## Setup
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].rule_id, "MD043");
        assert!(
            violations[0]
                .message
                .contains("Expected heading 'Configuration' but found 'Setup'")
        );
        assert_eq!(violations[0].line, 5);
    }

    #[test]
    fn test_md043_missing_headings() {
        let content = r#"# Introduction

## Getting Started
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(
            violations[0]
                .message
                .contains("should have at least 3 headings but found 2")
        );
    }

    #[test]
    fn test_md043_case_insensitive_matching() {
        let content = r#"# INTRODUCTION

## getting started

## Configuration
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0); // Case-insensitive matching should work
    }

    #[test]
    fn test_md043_extra_headings_allowed() {
        let content = r#"# Introduction

## Getting Started

## Configuration

## Advanced Topics

### Customization
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0); // Extra headings are allowed
    }

    #[test]
    fn test_md043_first_heading_wrong() {
        let content = r#"# Overview

## Getting Started

## Configuration
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(
            violations[0]
                .message
                .contains("Expected heading 'Introduction' but found 'Overview'")
        );
        assert_eq!(violations[0].line, 1);
    }

    #[test]
    fn test_md043_multiple_violations() {
        let content = r#"# Overview

## Setup

## Deployment
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 3); // All three headings are wrong
        assert!(
            violations[0]
                .message
                .contains("Expected heading 'Introduction' but found 'Overview'")
        );
        assert!(
            violations[1]
                .message
                .contains("Expected heading 'Getting Started' but found 'Setup'")
        );
        assert!(
            violations[2]
                .message
                .contains("Expected heading 'Configuration' but found 'Deployment'")
        );
    }

    #[test]
    fn test_md043_headings_with_formatting() {
        let content = r#"# **Introduction**

## *Getting Started*

## Configuration
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0); // Should extract text content ignoring formatting
    }

    #[test]
    fn test_md043_headings_with_code() {
        let content = r#"# Introduction

## Getting Started with `npm`

## Configuration
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started with npm".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md043_whitespace_handling() {
        let content = r#"#   Introduction

##    Getting Started

##  Configuration
"#;

        let required_headings = vec![
            "Introduction".to_string(),
            "Getting Started".to_string(),
            "Configuration".to_string(),
        ];

        let document = create_test_document(content);
        let rule = MD043::with_headings(required_headings);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0); // Should handle whitespace properly
    }
}
