//! MD045: Images should have alternate text
//!
//! This rule checks that all images have non-empty alternate text for accessibility.

use comrak::nodes::{AstNode, NodeValue};
use mdbook_lint_core::error::Result;
use mdbook_lint_core::rule::{AstRule, RuleCategory, RuleMetadata};
use mdbook_lint_core::{
    Document,
    violation::{Fix, Position, Severity, Violation},
};

/// Rule to check that images have alternate text
pub struct MD045;

impl MD045 {
    /// Check if an image node has empty or missing alt text
    fn is_empty_alt_text<'a>(&self, node: &'a AstNode<'a>) -> bool {
        // Get all text content from the image's children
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
    fn get_position<'a>(&self, node: &'a AstNode<'a>, frontmatter_offset: usize) -> (usize, usize) {
        let data = node.data.borrow();
        let pos = data.sourcepos;
        (pos.start.line + frontmatter_offset, pos.start.column)
    }

    /// Walk AST and find all image violations
    fn check_node<'a>(
        &self,
        node: &'a AstNode<'a>,
        document: &Document,
        frontmatter_offset: usize,
        violations: &mut Vec<Violation>,
    ) {
        if let NodeValue::Image(image_data) = &node.data.borrow().value
            && self.is_empty_alt_text(node)
        {
            let (line, column) = self.get_position(node, frontmatter_offset);

            // Create fix by adding placeholder alt text
            let line_content = &document.lines[line - 1];
            let url = &image_data.url;

            // Extract filename from URL for placeholder text
            let placeholder = url
                .rsplit('/')
                .next()
                .and_then(|f| f.rsplit('.').nth(1))
                .unwrap_or("image")
                .replace(['_', '-', '[', ']'], " ")
                .trim()
                .to_string();

            let message = "Images should have alternate text".to_string();
            violations.push(
                match alt_text_fix(line_content, line, column, &placeholder) {
                    Some(fix) => self.create_violation_with_fix(
                        message,
                        line,
                        column,
                        Severity::Warning,
                        fix,
                    ),
                    None => self.create_violation(message, line, column, Severity::Warning),
                },
            );
        }

        // Recursively check children
        for child in node.children() {
            self.check_node(child, document, frontmatter_offset, violations);
        }
    }
}

/// The fix that adds `placeholder` to the image at this byte column of `line`
///
/// Returns `None` if there is no image with blank alt text at that column, or if the
/// line has an escaped pipe, because the parser reports wrong columns after one.
fn alt_text_fix(line: &str, line_number: usize, column: usize, placeholder: &str) -> Option<Fix> {
    let alt_start = column + 1;
    let alt_text = line.get(column - 1..)?.strip_prefix("![")?;
    let alt_end = alt_start + alt_text.find(']')?;
    if line.contains(r"\|") || !line[alt_start..alt_end].trim().is_empty() {
        return None;
    }

    Some(Fix {
        description: format!("Add placeholder alt text: '{placeholder}'"),
        replacement: Some(placeholder.to_string()),
        start: Position::from_byte_offset_in_line(line_number, line, alt_start)?,
        end: Position::from_byte_offset_in_line(line_number, line, alt_end)?,
    })
}

impl AstRule for MD045 {
    fn id(&self) -> &'static str {
        "MD045"
    }

    fn name(&self) -> &'static str {
        "no-alt-text"
    }

    fn description(&self) -> &'static str {
        "Images should have alternate text"
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::stable(RuleCategory::Content).introduced_in("mdbook-lint v0.1.0")
    }

    fn can_fix(&self) -> bool {
        true
    }

    fn check_ast<'a>(&self, document: &Document, ast: &'a AstNode<'a>) -> Result<Vec<Violation>> {
        let mut violations = Vec::new();
        let frontmatter_offset = document.frontmatter_ast_offset(ast);
        self.check_node(ast, document, frontmatter_offset, &mut violations);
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
    fn test_md045_images_with_alt_text_valid() {
        let content = r#"Here is an image with alt text: ![Good alt text](image.png).

Another ![descriptive text](image2.jpg) here.

And a reference image: ![alt text][ref]

[ref]: image3.gif
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md045_images_without_alt_text_violation() {
        let content = r#"Here is an image without alt text: ![](image.png).

Another ![](image2.jpg) here.
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].rule_id, "MD045");
        assert!(
            violations[0]
                .message
                .contains("Images should have alternate text")
        );
        assert_eq!(violations[0].line, 1);
        assert_eq!(violations[1].line, 3);
    }

    #[test]
    fn test_md045_images_with_whitespace_only_alt_text() {
        let content = r#"Image with spaces: ![   ](image.png).

Image with tabs: ![		](image2.jpg).

Image with mixed whitespace: ![  	  ](image3.gif).
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 3);
        assert_eq!(violations[0].line, 1);
        assert_eq!(violations[1].line, 3);
        assert_eq!(violations[2].line, 5);
    }

    #[test]
    fn test_md045_images_with_code_alt_text_valid() {
        let content = r#"Image with code alt text: ![`filename.png`](image.png).

Another with inline code: ![The `main.rs` file](code.png).
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md045_images_with_emphasis_alt_text_valid() {
        let content = r#"Image with emphasis: ![*Important* diagram](diagram.png).

Image with strong: ![**Critical** figure](figure.png).

Image with mixed: ![*Very* **important** chart](chart.png).
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md045_reference_images() {
        let content = r#"Good reference image: ![Good alt text][good].

Bad reference image: ![][bad].

Another bad one: ![  ][also-bad].

[good]: image1.png
[bad]: image2.png
[also-bad]: image3.png
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 3);
        assert_eq!(violations[1].line, 5);
    }

    #[test]
    fn test_md045_links_ignored() {
        let content = r#"This is a [link without text]() which should not be flagged.

This is a [](http://example.com) empty link, also not flagged by this rule.

But this ![](image.png) empty image should be flagged.
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 5);
    }

    #[test]
    fn test_md045_mixed_images_and_links() {
        let content = r#"Good image: ![Alt text](image.png) and good [link](http://example.com).

Bad image: ![](bad-image.png) and empty [](http://example.com) link.

Another good image: ![Description](good.png) here.
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 3);
    }

    #[test]
    fn test_md045_nested_formatting_in_alt_text() {
        let content = r#"Complex alt text: ![Figure showing **bold** and *italic* with `code`](complex.png).

Simple alt text: ![Just text](simple.png).

Empty alt text: ![](empty.png).
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 5);
    }

    #[test]
    fn test_md045_inline_images() {
        let content = r#"Text with inline ![good alt](inline.png) image.

Text with inline ![](bad-inline.png) empty image.

More text with ![another good](good-inline.png) alt text.
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 3);
    }

    #[test]
    fn test_md045_multiple_images_per_line() {
        let content = r#"Multiple images: ![Good](img1.png) and ![](img2.png) and ![Also good](img3.png).

All good: ![Alt 1](img4.png) and ![Alt 2](img5.png).

All bad: ![](img6.png) and ![  ](img7.png).
"#;

        let document = create_test_document(content);
        let rule = MD045;
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 3);
        assert_eq!(violations[0].line, 1); // ![](img2.png)
        assert_eq!(violations[1].line, 5); // ![](img6.png)
        assert_eq!(violations[2].line, 5); // ![  ](img7.png)
    }

    #[test]
    fn test_md045_fix_targets_the_reported_image() {
        let mut registry = mdbook_lint_core::PluginRegistry::new();
        registry
            .register_provider(Box::new(crate::StandardRuleProvider))
            .unwrap();
        let engine = registry.create_engine().unwrap();

        for (content, expected) in [
            (
                "![Diagram](diagram.png) and ![](photo.png)\n",
                "![Diagram](diagram.png) and ![photo](photo.png)\n",
            ),
            (
                "É ![](one.png), ![  ](two.png) and [![](three.png)](https://example.com)\n",
                "É ![one](one.png), ![two](two.png) and [![three](three.png)](https://example.com)\n",
            ),
        ] {
            let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
            let violations = MD045.check(&document).unwrap();
            let (fixed, skipped) = engine.apply_fixes(content, &violations);

            assert_eq!(fixed, expected);
            assert!(skipped.is_empty());
        }
    }

    #[test]
    fn test_md045_no_fix_after_an_escaped_pipe() {
        for row in [
            r"| ![x](x.png) \| ![](y.png) | z |",
            r"| \|\|\|\|\| `![]` ![](photo.png) | z |",
        ] {
            let content = format!("| A | B |\n|---|---|\n{row}\n");
            let document = Document::new(content, PathBuf::from("test.md")).unwrap();
            let violations = MD045.check(&document).unwrap();

            assert_eq!(violations.len(), 1, "{row}");
            assert!(violations[0].fix.is_none(), "{row}");
        }
    }

    #[test]
    fn test_md045_placeholder_has_no_brackets() {
        let content = "![](a]b.png) and ![](shot[1].png)\n";
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let replacements: Vec<String> = MD045
            .check(&document)
            .unwrap()
            .into_iter()
            .filter_map(|v| v.fix?.replacement)
            .collect();

        assert_eq!(replacements, ["a b", "shot 1"]);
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
    fn test_md045_frontmatter_offset() {
        assert_frontmatter_offset(&MD045, "# T\n\nSee ![](image.png) here.\n");
    }
}
