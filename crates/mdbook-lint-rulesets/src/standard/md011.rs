//! MD011: Reversed link syntax
//!
//! This rule checks for reversed link syntax: (text)\[url\] instead of \[text\](url).

use super::literal_code::mask_brackets;
use comrak::nodes::AstNode;
use mdbook_lint_core::error::Result;
use mdbook_lint_core::rule::{AstRule, RuleCategory, RuleMetadata};
use mdbook_lint_core::{
    Document,
    violation::{Fix, Position, Severity, Violation},
};

/// Rule to check for reversed link syntax
pub struct MD011;

impl AstRule for MD011 {
    fn id(&self) -> &'static str {
        "MD011"
    }

    fn name(&self) -> &'static str {
        "no-reversed-links"
    }

    fn description(&self) -> &'static str {
        "Reversed link syntax"
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::stable(RuleCategory::Content).introduced_in("mdbook-lint v0.1.0")
    }

    fn can_fix(&self) -> bool {
        true
    }

    fn check_ast<'a>(&self, document: &Document, _ast: &'a AstNode<'a>) -> Result<Vec<Violation>> {
        let mut violations = Vec::new();
        let mut in_code_block = false;
        let masked = mask_brackets(&document.content);

        for (line_number, (line, masked_line)) in
            document.lines.iter().zip(masked.lines()).enumerate()
        {
            // Track code block state
            if line.trim_start().starts_with("```") {
                in_code_block = !in_code_block;
                continue;
            }

            // Skip lines inside code blocks
            if in_code_block {
                continue;
            }

            // Parse the line character by character looking for (text)[url] pattern
            // but skip content inside inline code spans
            let chars: Vec<char> = line.chars().collect();
            let masked_chars: Vec<char> = masked_line.chars().collect();
            let mut i = 0;

            while i < chars.len() {
                // Skip inline code spans
                if chars[i] == '`' {
                    i += 1;
                    // Find the closing backtick
                    while i < chars.len() && chars[i] != '`' {
                        i += 1;
                    }
                    if i < chars.len() {
                        i += 1; // Skip closing backtick
                    }
                    continue;
                }

                if chars[i] == '(' {
                    // Found opening parenthesis, look for the pattern (text)[url]
                    if let Some((text, url, start_pos, end_pos)) =
                        self.parse_reversed_link(&chars, &masked_chars, i)
                    {
                        // Create fix to reverse the link syntax
                        let fix = Fix {
                            description: format!("Fix reversed link: [{text}]({url})"),
                            replacement: Some(format!("[{text}]({url})")),
                            start: Position {
                                line: line_number + 1,
                                column: start_pos + 1,
                            },
                            end: Position {
                                // Fix ranges are end-exclusive, so this must be
                                // one past the closing ']': +1 to make end_pos
                                // 1-based, +1 more to move past it. Using
                                // end_pos + 1 pointed at the ']' itself and left
                                // it stranded after the replacement.
                                line: line_number + 1,
                                column: end_pos + 2,
                            },
                        };

                        violations.push(self.create_violation_with_fix(
                            format!(
                                "Reversed link syntax: ({text})[{url}]. Should be: [{text}]({url})"
                            ),
                            line_number + 1, // 1-based line numbers
                            start_pos + 1,   // 1-based column
                            Severity::Error,
                            fix,
                        ));
                        i = end_pos;
                    } else {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
        }

        Ok(violations)
    }
}

impl MD011 {
    /// Parse a potential reversed link starting at position `start`
    /// Returns (text, url, start_pos, end_pos) if a reversed link is found
    ///
    /// The syntax is matched in `masked`, where literal code has no brackets. The
    /// returned text and URL come from `chars`.
    fn parse_reversed_link(
        &self,
        chars: &[char],
        masked: &[char],
        start: usize,
    ) -> Option<(String, String, usize, usize)> {
        if start >= chars.len() || masked[start] != '(' {
            return None;
        }

        let mut i = start + 1;
        let mut text = String::new();

        // Parse text inside parentheses
        while i < chars.len() && masked[i] != ')' {
            text.push(chars[i]);
            i += 1;
        }

        // Must find closing parenthesis
        if i >= chars.len() || masked[i] != ')' {
            return None;
        }
        i += 1; // Skip ')'

        // Must find opening bracket
        if i >= chars.len() || masked[i] != '[' {
            return None;
        }
        i += 1; // Skip '['

        // Check if this is a footnote reference [^...] - not a reversed link
        if i < chars.len() && masked[i] == '^' {
            return None;
        }

        let mut url = String::new();

        // Parse URL inside brackets
        while i < chars.len() && masked[i] != ']' {
            url.push(chars[i]);
            i += 1;
        }

        // Must find closing bracket
        if i >= chars.len() || masked[i] != ']' {
            return None;
        }

        Some((text, url, start, i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdbook_lint_core::Document;
    use mdbook_lint_core::rule::Rule;
    use mdbook_lint_core::{PluginRegistry, Violation};
    use std::path::PathBuf;

    /// Apply the first violation's fix through the real engine.
    ///
    /// Asserting on `Fix` fields alone is what let the end-exclusive off-by-one
    /// in issue #456 ship, so tests check the applied result.
    fn apply_first_fix(content: &str, violations: &[Violation]) -> String {
        let mut registry = PluginRegistry::new();
        registry
            .register_provider(Box::new(crate::StandardRuleProvider))
            .unwrap();
        let engine = registry.create_engine().unwrap();
        engine
            .apply_fix(content, &violations[0])
            .expect("fix should apply")
    }

    #[test]
    fn test_md011_no_violations() {
        let content = r#"# Valid Links

Here's a [valid link](https://example.com) that works correctly.

Another [good link](./relative/path.md) here.

[Email link](mailto:test@example.com) is also fine.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md011_reversed_link_violation() {
        let content = r#"# Document with Reversed Link

This has (reversed link)[https://example.com] syntax.

Some content here.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("Reversed link syntax"));
        assert!(
            violations[0]
                .message
                .contains("(reversed link)[https://example.com]")
        );
        assert!(
            violations[0]
                .message
                .contains("Should be: [reversed link](https://example.com)")
        );
        assert_eq!(violations[0].line, 3);
    }

    #[test]
    fn test_md011_multiple_reversed_links() {
        let content = r#"# Multiple Issues

First (bad link)[url1] here.

Second (another bad)[url2] there.

And a (third one)[url3] at the end.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 3);

        assert_eq!(violations[0].line, 3);
        assert!(violations[0].message.contains("bad link"));
        assert!(violations[0].message.contains("url1"));

        assert_eq!(violations[1].line, 5);
        assert!(violations[1].message.contains("another bad"));
        assert!(violations[1].message.contains("url2"));

        assert_eq!(violations[2].line, 7);
        assert!(violations[2].message.contains("third one"));
        assert!(violations[2].message.contains("url3"));
    }

    #[test]
    fn test_md011_mixed_valid_and_invalid() {
        let content = r#"# Mixed Links

This [valid link](https://good.com) is fine.

But this (bad link)[https://bad.com] is not.

Another [good one](./path.md) here.

And another (problem)[./bad-path.md] there.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 5);
        assert_eq!(violations[1].line, 9);
    }

    #[test]
    fn test_md011_code_blocks_ignored() {
        let content = r#"# Code Examples

This (bad link)[url] should be detected.

```
This (code example)[url] should be ignored.
```

`This (inline code)[url] should be ignored.`

Another (bad link)[url2] should be detected.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 3);
        assert_eq!(violations[1].line, 11);
    }

    #[test]
    fn test_md011_empty_text_and_url() {
        let content = r#"# Edge Cases

This ()[empty text] has empty parts.

This ()[url] has empty text.

This (text)[] has empty URL.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 3);
        assert!(violations[0].message.contains("Should be: [](empty text)"));
        assert!(violations[1].message.contains("Should be: [](url)"));
        assert!(violations[2].message.contains("Should be: [text]()"));
    }

    #[test]
    fn test_md011_complex_urls() {
        let content = r#"# Complex URLs

This (complex link)[https://example.com/path?param=value&other=test#anchor] is wrong.

This (relative link)[../parent/file.md#section] is also wrong.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 2);
        assert!(violations[0].message.contains("complex link"));
        assert!(
            violations[0]
                .message
                .contains("https://example.com/path?param=value&other=test#anchor")
        );
        assert!(violations[1].message.contains("relative link"));
        assert!(violations[1].message.contains("../parent/file.md#section"));
    }

    #[test]
    fn test_md011_fix_basic_reversed_link() {
        let content = r#"# Test

This is a (reversed link)[https://example.com] here.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].fix.is_some());

        let fix = violations[0].fix.as_ref().unwrap();
        assert_eq!(
            fix.description,
            "Fix reversed link: [reversed link](https://example.com)"
        );
        assert_eq!(
            fix.replacement,
            Some("[reversed link](https://example.com)".to_string())
        );
        assert_eq!(fix.start.line, 3);
        assert_eq!(fix.start.column, 11); // Position of opening paren
    }

    #[test]
    fn test_md011_fix_multiple_reversed_links() {
        let content = r#"# Multiple Links

First (link one)[url1] and then (link two)[url2] here.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 2);

        // First link fix
        assert!(violations[0].fix.is_some());
        let fix1 = violations[0].fix.as_ref().unwrap();
        assert_eq!(fix1.replacement, Some("[link one](url1)".to_string()));

        // Second link fix
        assert!(violations[1].fix.is_some());
        let fix2 = violations[1].fix.as_ref().unwrap();
        assert_eq!(fix2.replacement, Some("[link two](url2)".to_string()));
    }

    #[test]
    fn test_md011_fix_empty_text() {
        let content = r#"# Empty Text

This ()[https://example.com] has empty text.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].fix.is_some());

        let fix = violations[0].fix.as_ref().unwrap();
        assert_eq!(fix.replacement, Some("[](https://example.com)".to_string()));
    }

    #[test]
    fn test_md011_fix_complex_url() {
        let content = r#"# Complex URL

Check this (documentation)[https://example.com/path?param=value&other=test#anchor] out.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].fix.is_some());

        let fix = violations[0].fix.as_ref().unwrap();
        assert_eq!(
            fix.replacement,
            Some(
                "[documentation](https://example.com/path?param=value&other=test#anchor)"
                    .to_string()
            )
        );
    }

    #[test]
    fn test_md011_fix_preserves_position() {
        let content = r#"# Position Test

Some text before (reversed)[url] and text after.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].fix.is_some());

        let fix = violations[0].fix.as_ref().unwrap();
        assert_eq!(fix.start.line, 3);
        assert_eq!(fix.start.column, 18); // Position of opening paren
        assert_eq!(fix.end.line, 3);
        // The text is: "Some text before (reversed)[url] and text after."
        // 1-based: column 18 is '(', column 32 is ']'.
        // Fix ranges are end-exclusive, so the end is one past the ']'.
        // This previously asserted 32, which pinned the off-by-one that left a
        // stray ']' behind (issue #456).
        assert_eq!(fix.end.column, 33);

        // Assert on the applied result, not just the range. Checking the Fix
        // fields alone is what allowed the off-by-one to ship.
        let fixed = apply_first_fix(content, &violations);
        assert!(
            fixed.contains("[reversed](url) and text after."),
            "fix left the line malformed: {fixed}"
        );
        assert!(!fixed.contains(")]"), "stray bracket remained: {fixed}");
    }

    #[test]
    fn test_md011_footnote_after_link_not_flagged() {
        // Issue #322: [link](#title)[^footnote] should not trigger MD011
        let content = r#"## Title

[link](#title)[^footnote]

[^footnote]: my footnote
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(
            violations.len(),
            0,
            "Footnote reference after link should not be flagged as reversed link"
        );
    }

    #[test]
    fn test_md011_multiple_footnotes_after_links() {
        let content = r#"# Document

[link1](#section1)[^note1] and [link2](#section2)[^note2]

[^note1]: First note
[^note2]: Second note
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(
            violations.len(),
            0,
            "Multiple footnotes after links should not be flagged"
        );
    }

    #[test]
    fn test_md011_numeric_footnote_after_link() {
        let content = r#"# Document

See [the docs](#docs)[^1] for more info.

[^1]: Documentation reference
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(
            violations.len(),
            0,
            "Numeric footnote after link should not be flagged"
        );
    }

    #[test]
    fn test_md011_actual_reversed_link_still_detected_with_caret() {
        // Ensure we still detect actual reversed links that happen to contain ^
        let content = r#"# Document

This (text)[url^with^carets] is still a reversed link.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD011;
        let violations = rule.check(&document).unwrap();

        assert_eq!(
            violations.len(),
            1,
            "Reversed link with ^ in URL should still be detected"
        );
        assert!(violations[0].message.contains("url^with^carets"));
    }

    #[test]
    fn test_md011_literal_code_is_not_a_link() {
        for content in [
            "| sort | <code>sort_by(people, &amp;age)[].name</code> |\n",
            "Call it (see <code>f(x)[0]</code> for details).\n",
            "Call it (see `f(x)[0]` for details).\n",
            "Wrapped <code>a +\nf(x)[0]</code> element.\n",
        ] {
            let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
            let violations = MD011.check(&document).unwrap();
            assert!(violations.is_empty(), "{content:?}: {violations:?}");
        }
    }

    #[test]
    fn test_md011_fix_keeps_code_inside_link_text() {
        let content = "A (see <code>a[0]</code>)[https://example.com] link.\n";
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let violations = MD011.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert_eq!(
            apply_first_fix(content, &violations),
            "A [see <code>a[0]</code>](https://example.com) link.\n"
        );
    }
}
