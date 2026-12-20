//! MD042: No empty links
//!
//! This rule checks for links that have no text content.

use comrak::nodes::{AstNode, NodeValue};
use mdbook_lint_core::error::Result;
use mdbook_lint_core::rule::{AstRule, RuleCategory, RuleMetadata};
use mdbook_lint_core::{
    Document,
    violation::{Severity, Violation},
};

/// Rule to check for empty links
pub struct MD042;

impl MD042 {
    /// Check if a link node is empty (has no text content)
    fn is_empty_link<'a>(&self, node: &'a AstNode<'a>) -> bool {
        // Get all text content from the link's children
        let text_content = Self::extract_text_content(node);
        text_content.trim().is_empty()
    }

    /// Extract all text content from a node and its children
    fn extract_text_content<'a>(node: &'a AstNode<'a>) -> String {
        let mut content = String::new();

        match &node.data.borrow().value {
            NodeValue::Text(text) => {
                content.push_str(text);
            }
            NodeValue::Code(code) => {
                content.push_str(&code.literal);
            }
            _ => {}
        }

        // Recursively extract text from children
        for child in node.children() {
            content.push_str(&Self::extract_text_content(child));
        }

        content
    }

    /// Get line and column position for a node
    fn get_position<'a>(&self, node: &'a AstNode<'a>) -> (usize, usize) {
        let data = node.data.borrow();
        let pos = data.sourcepos;
        (pos.start.line, pos.start.column)
    }

    /// Walk AST and find all link violations
    fn check_node<'a>(&self, node: &'a AstNode<'a>, violations: &mut Vec<Violation>) {
        match &node.data.borrow().value {
            NodeValue::Link(link) => {
                let message = if self.is_empty_link(node) {
                    Some("Found empty link")
                } else if matches!(link.url.trim(), "" | "#") {
                    Some("Found link with empty URL")
                } else {
                    None
                };
                if let Some(message) = message {
                    let (line, column) = self.get_position(node);
                    violations.push(self.create_violation(
                        message.to_string(),
                        line,
                        column,
                        Severity::Warning,
                    ));
                }
            }
            NodeValue::Image(_)
                // Also check images for empty alt text
                if self.is_empty_link(node) =>
            {
                let (line, column) = self.get_position(node);
                violations.push(self.create_violation(
                    "Found image with empty alt text".to_string(),
                    line,
                    column,
                    Severity::Warning,
                ));
            }
            _ => {}
        }

        // Recursively check children
        for child in node.children() {
            self.check_node(child, violations);
        }
    }
}

impl AstRule for MD042 {
    fn id(&self) -> &'static str {
        "MD042"
    }

    fn name(&self) -> &'static str {
        "no-empty-links"
    }

    fn description(&self) -> &'static str {
        "No empty links"
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::stable(RuleCategory::Content).introduced_in("mdbook-lint v0.1.0")
    }

    fn check_ast<'a>(&self, document: &Document, ast: &'a AstNode<'a>) -> Result<Vec<Violation>> {
        let mut violations = Vec::new();
        self.check_node(ast, &mut violations);
        // comrak numbers lines after leading frontmatter as if the body began at line 1
        let frontmatter_offset = document.frontmatter_ast_offset(ast);
        for violation in &mut violations {
            violation.line += frontmatter_offset;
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
    fn test_md042_empty_url_documented_examples() {
        let content = "Click [here]() for more information.\n\nSee the [documentation]().\n\n[Empty link]()\n\nJump [nowhere](#).\n";
        let violations = MD042.check(&create_test_document(content)).unwrap();
        let lines: Vec<usize> = violations.iter().map(|v| v.line).collect();
        assert_eq!(lines, vec![1, 3, 5, 7]);
        assert!(
            violations
                .iter()
                .all(|v| v.message == "Found link with empty URL")
        );
    }

    #[test]
    fn test_md042_empty_text_and_url_reported_once() {
        let violations = MD042.check(&create_test_document("See []().\n")).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].message, "Found empty link");
    }

    #[test]
    fn test_md042_fragment_and_relative_urls_valid() {
        let content =
            "[Top](#top) and [chapter](chapter.md) and [ref][r].\n\n[r]: https://example.com\n";
        assert!(
            MD042
                .check(&create_test_document(content))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn test_md042_normal_links_valid() {
        let content = r#"Here is a [normal link](http://example.com).

Another [link with text](http://example.com) works fine.

Reference link [with text][ref] is also okay.

[ref]: http://example.com
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md042_empty_inline_link() {
        let content = r#"Here is an [](http://example.com) empty link.

This is normal text with a problem [](http://bad.com) link.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].rule_id, "MD042");
        assert!(violations[0].message.contains("Found empty link"));
        assert_eq!(violations[0].line, 1);
        assert_eq!(violations[1].line, 3);
    }

    #[test]
    fn test_md042_empty_reference_link() {
        let content = r#"Here is an [][ref] empty reference link.

[ref]: http://example.com
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 1);
    }

    #[test]
    fn test_md042_whitespace_only_link() {
        let content = r#"Here is a [   ](http://example.com) whitespace-only link.

Another [	](http://example.com) tab-only link.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 1);
        assert_eq!(violations[1].line, 3);
    }

    #[test]
    fn test_md042_link_with_code_valid() {
        let content = r#"Here is a [`code`](http://example.com) link with code.

Another [normal text](http://example.com) link.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md042_link_with_emphasis_valid() {
        let content = r#"Here is a [*emphasized*](http://example.com) link.

Another [**strong**](http://example.com) link.

And [_underlined_](http://example.com) text.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md042_empty_image_alt_text() {
        let content = r#"Here is an ![](image.png) image with no alt text.

This ![good alt text](image.png) is fine.

But this ![](bad.png) is not.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2);
        assert!(violations[0].message.contains("empty alt text"));
        assert_eq!(violations[0].line, 1);
        assert_eq!(violations[1].line, 5);
    }

    #[test]
    fn test_md042_mixed_valid_and_invalid() {
        let content = r#"Good [link](http://example.com) here.

Bad [](http://example.com) link here.

Another good [link text](http://example.com).

Another bad [](http://bad.com) link.

![good alt](image.png) image.

![](bad-image.png) bad image.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 3); // 2 empty links + 1 empty alt text

        // Check that we get both link violations and image violation
        let link_violations: Vec<_> = violations
            .iter()
            .filter(|v| v.message.contains("Found empty link"))
            .collect();
        let image_violations: Vec<_> = violations
            .iter()
            .filter(|v| v.message.contains("empty alt text"))
            .collect();

        assert_eq!(link_violations.len(), 2);
        assert_eq!(image_violations.len(), 1);
    }

    #[test]
    fn test_md042_autolinks_valid() {
        let content = r#"Autolinks like <http://example.com> are fine.

Email autolinks <user@example.com> are also okay.

Regular [text links](http://example.com) work too.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md042_nested_formatting_valid() {
        let content = r#"Complex [**bold _and italic_**](http://example.com) link.

With [`code` and *emphasis*](http://example.com) mixed.
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md042_reference_style_links() {
        let content = r#"Good [reference link][good] here.

Bad [][bad] reference link.

[good]: http://example.com
[bad]: http://example.com
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 3);
    }

    #[test]
    fn test_md042_empty_document() {
        let content = "";

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md042_whitespace_only_document() {
        let content = "   \n\t\n  ";

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md042_unicode_link_text() {
        let content = r#"ここに[リンクテキスト](http://example.com)があります。

これは[](http://example.com)空のリンクです。
"#;

        let document = create_test_document(content);
        let rule = MD042;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 3);
    }
}

#[cfg(test)]
mod frontmatter_offset_tests {
    use super::*;
    use mdbook_lint_core::rule::Rule;
    use std::path::PathBuf;

    /// Lint `body` plain and behind frontmatter; every violation must move down by
    /// exactly the frontmatter height, and any fix must stay on the violation's line.
    fn assert_frontmatter_offset(rule: &dyn Rule, body: &str) -> (Vec<Violation>, usize) {
        let frontmatter = "---\ntitle: Test\n---\n\n";
        let offset = frontmatter.matches('\n').count();
        let lint = |content: String| {
            let document = Document::new(content, PathBuf::from("test.md")).unwrap();
            rule.check(&document).unwrap()
        };
        let plain = lint(body.to_string());
        let with_frontmatter = lint(format!("{frontmatter}{body}"));

        assert!(!plain.is_empty(), "body should produce violations");
        assert_eq!(plain.len(), with_frontmatter.len());
        for (p, f) in plain.iter().zip(&with_frontmatter) {
            assert_eq!(f.line, p.line + offset, "violation line not offset");
            assert_eq!(p.fix.is_some(), f.fix.is_some());
            if let (Some(p_fix), Some(f_fix)) = (&p.fix, &f.fix) {
                assert_eq!(f_fix.start.line, f.line, "fix anchored to the wrong line");
                assert_eq!(f_fix.replacement, p_fix.replacement);
            }
        }
        (with_frontmatter, offset)
    }

    #[test]
    fn test_md042_frontmatter_offset() {
        assert_frontmatter_offset(
            &MD042,
            "# T\n\n[](https://example.com) and ![](image.png)\n",
        );
    }
}
