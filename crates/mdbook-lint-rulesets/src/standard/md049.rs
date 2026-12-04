//! MD049: Emphasis style consistency
//!
//! This rule checks that emphasis markers (italics) use a consistent style throughout the document.

use comrak::nodes::{AstNode, NodeValue};
use mdbook_lint_core::error::Result;
use mdbook_lint_core::rule::{AstRule, RuleCategory, RuleMetadata};
use mdbook_lint_core::{
    Document,
    violation::{Fix, Position, Severity, Violation},
};

/// Rule to check emphasis style consistency
pub struct MD049 {
    /// Preferred emphasis style
    style: EmphasisStyle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmphasisStyle {
    /// Use asterisk (*text*)
    Asterisk,
    /// Use underscore (_text_)
    Underscore,
    /// Detect from first usage in document
    Consistent,
}

impl MD049 {
    /// Create a new MD049 rule with consistent style detection
    pub fn new() -> Self {
        Self {
            style: EmphasisStyle::Consistent,
        }
    }

    /// Create a new MD049 rule with specific style preference
    #[allow(dead_code)]
    pub fn with_style(style: EmphasisStyle) -> Self {
        Self { style }
    }

    /// Create MD049 from configuration
    pub fn from_config(config: &toml::Value) -> Self {
        let mut rule = Self::new();

        if let Some(style_str) = config.get("style").and_then(|v| v.as_str()) {
            rule.style = match style_str.to_lowercase().as_str() {
                "asterisk" => EmphasisStyle::Asterisk,
                "underscore" => EmphasisStyle::Underscore,
                "consistent" => EmphasisStyle::Consistent,
                _ => EmphasisStyle::Consistent, // Default fallback
            };
        }

        rule
    }
}

/// The marker of the emphasis at these byte offsets in `line`
///
/// Returns `None` for markers that are part of a longer run, such as `***`, and in lines
/// with an escaped pipe, because the parser reports wrong columns after one.
fn emphasis_marker(line: &str, start: usize, end: usize) -> Option<char> {
    if line.contains(r"\|") {
        return None;
    }

    let bytes = line.as_bytes();
    let marker = *bytes.get(start)?;
    let is_single = |pos: usize| {
        bytes.get(pos) == Some(&marker)
            && bytes.get(pos + 1) != Some(&marker)
            && (pos == 0 || bytes[pos - 1] != marker)
    };
    let is_pair =
        start < end && matches!(marker, b'*' | b'_') && is_single(start) && is_single(end);
    is_pair.then_some(char::from(marker))
}

/// Whether the emphasis at these byte offsets in `line` begins or ends inside a word
fn touches_word(line: &str, start: usize, end: usize) -> bool {
    let before = line[..start].chars().next_back();
    let after = line[end + 1..].chars().next();
    before.is_some_and(char::is_alphanumeric) || after.is_some_and(char::is_alphanumeric)
}

impl Default for MD049 {
    fn default() -> Self {
        Self::new()
    }
}

impl AstRule for MD049 {
    fn id(&self) -> &'static str {
        "MD049"
    }

    fn name(&self) -> &'static str {
        "emphasis-style"
    }

    fn description(&self) -> &'static str {
        "Emphasis style should be consistent"
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::stable(RuleCategory::Formatting).introduced_in("mdbook-lint v0.1.0")
    }

    fn can_fix(&self) -> bool {
        true
    }

    fn check_ast<'a>(&self, document: &Document, ast: &'a AstNode<'a>) -> Result<Vec<Violation>> {
        let mut violations = Vec::new();
        let frontmatter_offset = document.frontmatter_ast_offset(ast);
        let mut style = match self.style {
            EmphasisStyle::Asterisk => Some('*'),
            EmphasisStyle::Underscore => Some('_'),
            EmphasisStyle::Consistent => None, // Detect from first usage
        };

        for node in ast.descendants() {
            let data = node.data.borrow();
            let span = data.sourcepos;
            // Emphasis that wraps onto another line is not checked
            if !matches!(data.value, NodeValue::Emph) || span.start.line != span.end.line {
                continue;
            }

            let line_number = span.start.line + frontmatter_offset;
            let Some(line) = document.lines.get(line_number - 1) else {
                continue;
            };
            let (start, end) = (span.start.column - 1, span.end.column - 1);
            let Some(marker) = emphasis_marker(line, start, end) else {
                continue;
            };
            // Underscores cannot replace asterisks inside a word, so these asterisks
            // are not a choice of style
            if marker == '*' && touches_word(line, start, end) {
                continue;
            }

            let expected = *style.get_or_insert(marker);
            if marker == expected {
                continue;
            }

            let (Some(fix_start), Some(fix_end)) = (
                Position::from_byte_offset_in_line(line_number, line, start),
                Position::from_byte_offset_in_line(line_number, line, end + 1),
            ) else {
                continue;
            };
            let fix = Fix {
                description: format!("Change emphasis marker from '{marker}' to '{expected}'"),
                replacement: Some(format!("{expected}{}{expected}", &line[start + 1..end])),
                start: fix_start,
                end: fix_end,
            };
            violations.push(self.create_violation_with_fix(
                format!("Emphasis style inconsistent - expected '{expected}' but found '{marker}'"),
                line_number,
                fix_start.column,
                Severity::Warning,
                fix,
            ));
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
    fn test_md049_consistent_asterisk_style() {
        let content = r#"This has *emphasis* and more *italic text* here.

Another paragraph with *more emphasis* text.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md049_consistent_underscore_style() {
        let content = r#"This has _emphasis_ and more _italic text_ here.

Another paragraph with _more emphasis_ text.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md049_mixed_styles_violation() {
        let content = r#"This has *emphasis* and more _italic text_ here.

Another paragraph with *more emphasis* text.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].rule_id, "MD049");
        assert_eq!(violations[0].line, 1);
        assert!(violations[0].message.contains("expected '*' but found '_'"));
    }

    #[test]
    fn test_md049_preferred_asterisk_style() {
        let content = r#"This has _emphasis_ text.
"#;

        let document = create_test_document(content);
        let rule = MD049::with_style(EmphasisStyle::Asterisk);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("expected '*' but found '_'"));
    }

    #[test]
    fn test_md049_preferred_underscore_style() {
        let content = r#"This has *emphasis* text.
"#;

        let document = create_test_document(content);
        let rule = MD049::with_style(EmphasisStyle::Underscore);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("expected '_' but found '*'"));
    }

    #[test]
    fn test_md049_strong_emphasis_ignored() {
        let content = r#"This has **strong text** and _italic text_.

More **strong** and _italic_ here.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0); // All underscores, should be consistent
    }

    #[test]
    fn test_md049_mixed_strong_and_emphasis() {
        let content = r#"This has **strong** and *italic* and _also italic_.

More text here.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("expected '*' but found '_'"));
    }

    #[test]
    fn test_md049_code_blocks_ignored() {
        let content = r#"This has *italic* text.

```
Code with *asterisks* and _underscores_ should be ignored.
```

This has _different style_ which should trigger violation.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 7);
    }

    #[test]
    fn test_md049_inline_code_spans() {
        let content = r#"This has *italic* and `code with *asterisks*` text.

More *italic* text here.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        // Code spans should be excluded - emphasis inside backticks should be ignored
        // Only the real emphasis outside code spans should be checked
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md049_no_emphasis() {
        let content = r#"This document has no emphasis at all.

Just regular text with **strong** formatting.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md049_multiple_violations() {
        let content = r#"Start with *italic* text.

Then switch to _different style_.

Back to *original style*.

And _different again_.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2); // Line 3 and line 7 violations
        assert_eq!(violations[0].line, 3);
        assert_eq!(violations[1].line, 7);
    }

    #[test]
    fn test_md049_unclosed_emphasis() {
        let content = r#"This has *unclosed emphasis and _closed emphasis_.

More text here.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        // Only the properly closed emphasis should be checked
        assert_eq!(violations.len(), 0); // _closed emphasis_ is the only valid emphasis, so no violation
    }

    #[test]
    fn test_md049_code_spans_with_mixed_markers() {
        let content = r#"Use the `wrapping_*` methods, such as `wrapping_add`.

Return the `None` value if there is overflow with the `checked_*` methods.

Saturate at the value's minimum or maximum values with the `saturating_*` methods.

This has *real emphasis* outside code spans.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        // Should not find any violations - all underscores are in code spans
        // Only the real emphasis should be detected and it's consistent
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md049_mixed_emphasis_and_code_spans() {
        let content = r#"Use the `wrapping_*` methods for *italic text*.

And `checked_*` with _different emphasis style_.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();
        // Should find one violation - mixed emphasis styles outside code spans
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("expected '*' but found '_'"));
    }

    #[test]
    fn test_md049_fix_underscore_to_asterisk() {
        let content = r#"This has *emphasis* and more _italic text_ here.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].fix.is_some());

        let fix = violations[0].fix.as_ref().unwrap();
        assert_eq!(fix.description, "Change emphasis marker from '_' to '*'");
        assert_eq!(fix.replacement, Some("*italic text*".to_string()));
    }

    #[test]
    fn test_md049_fix_asterisk_to_underscore() {
        let content = r#"This has _emphasis_ and more *italic text* here.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].fix.is_some());

        let fix = violations[0].fix.as_ref().unwrap();
        assert_eq!(fix.description, "Change emphasis marker from '*' to '_'");
        assert_eq!(fix.replacement, Some("_italic text_".to_string()));
    }

    #[test]
    fn test_md049_fix_multiple_violations() {
        let content = r#"Start with *italic* text.

Then switch to _different style_.

And _another one_.
"#;

        let document = create_test_document(content);
        let rule = MD049::new();
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 2);

        // Both violations should have fixes
        for violation in &violations {
            assert!(violation.fix.is_some());
            let fix = violation.fix.as_ref().unwrap();
            assert!(
                fix.description
                    .contains("Change emphasis marker from '_' to '*'")
            );
        }
    }

    #[test]
    fn test_md049_can_fix() {
        let rule = MD049::new();
        assert!(Rule::can_fix(&rule));
    }

    #[test]
    fn test_md049_ignores_markers_that_do_not_set_a_style() {
        for text in [
            "Outliers fall outside Q1-1.5*IQR to Q3+1.5*IQR.",
            "The result of 2 * 3 * 4 is 24.",
            r"Escaped \*asterisks\* are literal.",
            "Part of a word: un*frigging*believable.",
        ] {
            let content = format!("{text}\n\nText with _emphasis_ here.\n");
            let document = Document::new(content, PathBuf::from("test.md")).unwrap();
            let violations = MD049::new().check(&document).unwrap();
            assert!(violations.is_empty(), "{text}: {violations:?}");
        }
    }

    #[test]
    fn test_md049_ignores_underscores_inside_words() {
        let content = "Some *real* emphasis.\n\nCall snake_case_name, then _private_name_ok.\n";
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let violations = MD049::new().check(&document).unwrap();

        assert!(violations.is_empty(), "{violations:?}");
    }

    #[test]
    fn test_md049_detects_emphasis_next_to_punctuation() {
        let content = "Some *real* emphasis.\n\nIn parentheses (_one_), and quoted \"_two_\".\n";
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let violations = MD049::new().check(&document).unwrap();

        let columns: Vec<usize> = violations.iter().map(|v| v.column).collect();
        assert_eq!(columns, [17, 37]);
    }

    #[test]
    fn test_md049_ignores_markers_outside_emphasis() {
        for text in [
            "A [link](https://example.com/a/*b*/c) here.",
            "<b title=\"*b*\">HTML</b>",
            "Emphasis _over two\nlines_ and * a list-like * asterisk.",
        ] {
            let content = format!("Text with _emphasis_ here.\n\n{text}\n");
            let document = create_test_document(&content);
            let violations = MD049::new().check(&document).unwrap();
            assert!(violations.is_empty(), "{text}: {violations:?}");
        }
    }

    #[test]
    fn test_md049_fixes_every_emphasis_in_a_line() {
        let mut registry = mdbook_lint_core::PluginRegistry::new();
        registry
            .register_provider(Box::new(crate::StandardRuleProvider))
            .unwrap();
        let engine = registry.create_engine().unwrap();

        for frontmatter in ["", "---\ntitle: Test\n---\n\n"] {
            let content = format!("{frontmatter}É *one*, _two_ and _three_.\n");
            let violations = MD049::new().check(&create_test_document(&content)).unwrap();
            let (fixed, skipped) = engine.apply_fixes(&content, &violations);

            assert_eq!(fixed, format!("{frontmatter}É *one*, *two* and *three*.\n"));
            assert!(skipped.is_empty());
        }
    }

    #[test]
    fn test_md049_ignores_lines_with_escaped_pipes() {
        let row = r"| \|\|\|\|\| `*x*` *y* | z |";
        let content = format!("Some _style_ here.\n\n| A | B |\n|---|---|\n{row}\n");
        let violations = MD049::new().check(&create_test_document(&content)).unwrap();

        assert!(violations.is_empty(), "{violations:?}");
    }
}
