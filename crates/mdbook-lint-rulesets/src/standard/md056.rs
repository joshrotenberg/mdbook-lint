//! MD056 - Table column count
//!
//! This rule is triggered when a GitHub Flavored Markdown table does not have
//! the same number of cells in every row.
//!
//! ## Correct
//!
//! ```markdown
//! | Header | Header |
//! | ------ | ------ |
//! | Cell   | Cell   |
//! | Cell   | Cell   |
//! ```
//!
//! ## Incorrect
//!
//! ```markdown
//! | Header | Header |
//! | ------ | ------ |
//! | Cell   | Cell   |
//! | Cell   |
//! | Cell   | Cell   | Cell   |
//! ```

use comrak::nodes::{AstNode, NodeValue};
use mdbook_lint_core::error::Result;
use mdbook_lint_core::{
    Document, Violation,
    rule::{Rule, RuleCategory, RuleMetadata},
    violation::{Fix, Severity},
};

/// MD056 - Table column count
pub struct MD056;

/// Characters comrak treats as padding around a table row. A trailing NBSP
/// is cell content.
const ROW_PADDING: [char; 4] = [' ', '\t', '\u{b}', '\u{c}'];

/// Whether `content` has a CR that is not part of a CRLF pair.
fn has_lone_cr(content: &str) -> bool {
    let bytes = content.as_bytes();
    bytes
        .iter()
        .enumerate()
        .any(|(i, &b)| b == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
}

/// Byte offset where a table row's own text starts on its source line.
///
/// comrak's row column skips list indentation and `>` markers, but inside a
/// blockquote it can report the header's column for a later row that starts
/// further left (`>   | A |` then `>|x|`). In a blockquote the row starts no
/// later than just after the last `>` of the line's prefix.
fn row_start(source: &str, column: usize) -> usize {
    let mut start = column.saturating_sub(1).min(source.len());
    let lead = source.len() - source.trim_start_matches([' ', '\t', '>']).len();
    if let Some(last_marker) = source[..lead].rfind('>') {
        start = start.min(last_marker + 1);
    }
    while !source.is_char_boundary(start) {
        start -= 1;
    }
    start
}

impl Default for MD056 {
    fn default() -> Self {
        Self::new()
    }
}

impl MD056 {
    /// Create a new MD056 rule instance
    pub fn new() -> Self {
        Self
    }

    /// Count the cells written on a table row's source line.
    ///
    /// comrak pads short rows and drops extra cells to the header width, so
    /// the AST always reports the same count for every row. The count has to
    /// come from the source. Leading and trailing pipes are optional, and a
    /// pipe preceded by a backslash is cell content, as in GFM.
    fn count_source_cells(line: &str) -> usize {
        // Only ASCII space and tab are row padding; a trailing NBSP is content.
        let trimmed = line.trim_matches(ROW_PADDING);
        let mut content = trimmed.strip_prefix('|').unwrap_or(trimmed);
        if let Some(inner) = content.strip_suffix('|')
            && !inner.ends_with('\\')
        {
            content = inner;
        }
        1 + content
            .match_indices('|')
            .filter(|(pipe, _)| !content[..*pipe].ends_with('\\'))
            .count()
    }

    /// Check table column consistency
    fn check_table_columns<'a>(&self, document: &Document, ast: &'a AstNode<'a>) -> Vec<Violation> {
        let mut violations = Vec::new();
        // comrak treats a lone CR as a line break, but `Document::lines` does
        // not, so AST lines cannot be mapped to source lines. Rather than read
        // and edit the wrong lines, skip such documents.
        if has_lone_cr(&document.content) {
            return violations;
        }
        // comrak numbers lines after leading frontmatter as if the body began at line 1
        let offset = document.frontmatter_ast_offset(ast);
        self.traverse_for_tables(document, ast, offset, &mut violations);
        violations
    }

    /// Traverse AST to find tables
    fn traverse_for_tables<'a>(
        &self,
        document: &Document,
        node: &'a AstNode<'a>,
        offset: usize,
        violations: &mut Vec<Violation>,
    ) {
        if let NodeValue::Table(_) = &node.data.borrow().value {
            self.check_table(document, node, offset, violations);
        }

        for child in node.children() {
            self.traverse_for_tables(document, child, offset, violations);
        }
    }

    /// Check a single table for column count consistency
    fn check_table<'a>(
        &self,
        document: &Document,
        table_node: &'a AstNode<'a>,
        offset: usize,
        violations: &mut Vec<Violation>,
    ) {
        // The header row comes first; the delimiter row is not a TableRow.
        // The row starts at its sourcepos column, after any list indentation
        // or `>` prefix, which are not cells.
        let mut rows = Vec::new();
        for child in table_node.children() {
            if matches!(child.data.borrow().value, NodeValue::TableRow(..)) {
                let pos = child.data.borrow().sourcepos;
                let line = pos.start.line + offset;
                let Some(source) = document.lines.get(line - 1) else {
                    continue;
                };
                let start = row_start(source, pos.start.column);
                rows.push((
                    Self::count_source_cells(&source[start..]),
                    line,
                    pos.start.column,
                    start,
                ));
            }
        }

        let Some(&(expected, _, _, _)) = rows.first() else {
            return;
        };

        for &(cell_count, line, column, start) in rows.iter().skip(1) {
            if cell_count == expected {
                continue;
            }
            let source = &document.lines[line - 1];
            let message = if cell_count < expected {
                format!(
                    "Table data row has {cell_count} cells, expected {expected} (missing {} cells)",
                    expected - cell_count
                )
            } else {
                format!(
                    "Table data row has {cell_count} cells, expected {expected} (extra {} cells)",
                    cell_count - expected
                )
            };
            // Missing cells can be added empty. Extra cells hold content, so
            // removing them is left to the author.
            let fix = if cell_count < expected {
                Self::pad_row_fix(document, source, line, start, expected - cell_count)
            } else {
                None
            };
            match fix {
                Some(fix) => violations.push(self.create_violation_with_fix(
                    message,
                    line,
                    column,
                    Severity::Error,
                    fix,
                )),
                None => {
                    violations.push(self.create_violation(message, line, column, Severity::Error))
                }
            }
        }
    }

    /// Build a fix that appends `missing` empty cells to a row, before its
    /// trailing pipe if it has one.
    fn pad_row_fix(
        document: &Document,
        source: &str,
        line: usize,
        start: usize,
        missing: usize,
    ) -> Option<Fix> {
        if missing == 0 {
            return None;
        }
        let source = source.strip_suffix('\r').unwrap_or(source);
        let row = source.get(start..)?;
        let content = row.trim_end_matches([' ', '\t']);
        let has_trailing_pipe = content.len() > 1
            && content.ends_with('|')
            && !content[..content.len() - 1].ends_with('\\');
        let mut fixed = source[..source.len() - row.len() + content.len()].to_string();
        // An empty last cell needs a closing pipe after it, so a row without
        // one gains a trailing pipe.
        let cells = if has_trailing_pipe {
            missing
        } else {
            missing + 1
        };
        fixed.push_str(&" |".repeat(cells));
        Some(Fix::line_replacement(
            "Add empty cell(s) to match the header row",
            fixed,
            line,
            source,
            document.line_ending(line),
        ))
    }
}

impl Rule for MD056 {
    fn id(&self) -> &'static str {
        "MD056"
    }

    fn name(&self) -> &'static str {
        "table-column-count"
    }

    fn description(&self) -> &'static str {
        "Table column count"
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::stable(RuleCategory::Structure)
    }

    fn can_fix(&self) -> bool {
        true
    }

    fn check_with_ast<'a>(
        &self,
        document: &Document,
        ast: Option<&'a AstNode<'a>>,
    ) -> Result<Vec<Violation>> {
        // Without an AST, parse one, so direct checks and the CLI agree.
        match ast {
            Some(ast) => Ok(self.check_table_columns(document, ast)),
            None => {
                let arena = comrak::Arena::new();
                let ast = document.parse_ast(&arena);
                Ok(self.check_table_columns(document, ast))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdbook_lint_core::rule::Rule;
    use mdbook_lint_core::test_helpers::*;

    fn lint_with_ast(content: &str) -> Vec<Violation> {
        let document =
            Document::new(content.to_string(), std::path::PathBuf::from("test.md")).unwrap();
        let arena = comrak::Arena::new();
        let ast = document.parse_ast(&arena);
        MD056::new().check_with_ast(&document, Some(ast)).unwrap()
    }

    #[test]
    fn test_ast_path_reports_short_and_long_rows() {
        let content = "| Header 1 | Header 2 | Header 3 |\n|----------|----------|----------|\n| Cell 1   | Cell 2   |\n| Cell 1   | Cell 2   | Cell 3   | Cell 4 |\n";
        let violations = lint_with_ast(content);
        assert_eq!(violations.len(), 2, "{violations:?}");
        assert_eq!(violations[0].line, 3);
        assert!(violations[0].message.contains("missing 1 cells"));
        assert_eq!(violations[1].line, 4);
        assert!(violations[1].message.contains("extra 1 cells"));
    }

    #[test]
    fn test_ast_path_accepts_consistent_tables() {
        let content = "| a | b |\n|---|---|\n| 1 | 2 |\n\na | b\n--|--\n1 | 2\n\n| a \\| b | c |\n|---|---|\n| `x` | y |\n";
        assert!(lint_with_ast(content).is_empty());
    }

    #[test]
    fn test_ast_path_frontmatter_offset() {
        let content = "---\ntitle: T\n---\n\n| a | b |\n|---|---|\n| 1 |\n";
        let violations = lint_with_ast(content);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 7);
    }

    #[test]
    fn test_mismatched_delimiter_is_not_a_table() {
        // GFM requires the delimiter row to match the header, otherwise the
        // lines are a paragraph, not a table.
        let content = "| A | B | C |\n| - | - |\n| 1 | 2 | 3 |\n";
        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_tables_in_lists_and_blockquotes() {
        let ok = "- Item\n\n  | a | b |\n  |---|---|\n  | 1 | 2 |\n\n> | a | b |\n> |---|---|\n> | 1 | 2 |\n";
        assert!(lint_with_ast(ok).is_empty(), "{:?}", lint_with_ast(ok));

        let short = "> | a | b |\n> |---|---|\n> | 1 |\n";
        let violations = lint_with_ast(short);
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("missing 1 cells"));
    }

    #[test]
    fn test_pad_fix_without_outer_pipes() {
        let content = "a | b | c\n--|--|--\n1 | 2\n";
        let violations = lint_with_ast(content);
        let (fixed, unfixed) =
            mdbook_lint_core::LintEngine::new().apply_fixes(content, &violations);
        assert!(unfixed.is_empty());
        assert_eq!(fixed, "a | b | c\n--|--|--\n1 | 2 | |\n");
        assert!(lint_with_ast(&fixed).is_empty());
    }

    #[test]
    fn test_pad_fix_in_blockquote() {
        let content = "> | a | b | c |\n> |---|---|---|\n> | 1 |\n";
        let violations = lint_with_ast(content);
        let (fixed, _) = mdbook_lint_core::LintEngine::new().apply_fixes(content, &violations);
        assert_eq!(fixed, "> | a | b | c |\n> |---|---|---|\n> | 1 | | |\n");
        assert!(lint_with_ast(&fixed).is_empty());
    }

    #[test]
    fn test_trailing_nbsp_is_a_cell() {
        assert_eq!(MD056::count_source_cells("| a | b |\u{a0}"), 3);
    }

    #[test]
    fn test_blockquote_row_left_of_header() {
        let content = ">   | A | B |\n>   |---|---|\n>|x|y|\n";
        assert!(
            lint_with_ast(content).is_empty(),
            "{:?}",
            lint_with_ast(content)
        );
        let short = ">   | A | B |\n>   |---|---|\n>|x|\n";
        assert_eq!(lint_with_ast(short).len(), 1);
    }

    #[test]
    fn test_lone_cr_documents_are_skipped() {
        let content = "| a | b |\n|---|---|\n| 1 | 2 |\r| 3 |\n```\nx\n```\n";
        assert!(lint_with_ast(content).is_empty());
        assert!(!has_lone_cr("a\r\nb\n"));
        assert!(has_lone_cr("a\rb"));
    }

    #[test]
    fn test_form_feed_and_vertical_tab_are_padding() {
        assert_eq!(MD056::count_source_cells("| a | b |\u{c}"), 2);
        assert_eq!(MD056::count_source_cells("| a | b |\u{b}"), 2);
    }

    #[test]
    fn test_count_source_cells() {
        assert_eq!(MD056::count_source_cells("| a | b |"), 2);
        assert_eq!(MD056::count_source_cells("a | b"), 2);
        assert_eq!(MD056::count_source_cells("| a |"), 1);
        assert_eq!(MD056::count_source_cells("| a \\| b |"), 1);
        assert_eq!(MD056::count_source_cells("| a | b \\|"), 2);
    }

    #[test]
    fn test_consistent_table() {
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   | Cell   |
| Cell   | Cell   |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_missing_cells() {
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   | Cell   |
| Cell   |
"#;

        let violation = assert_single_violation(MD056::new(), content);
        assert_eq!(violation.line, 4);
        assert!(violation.message.contains("missing 1 cells"));
    }

    #[test]
    fn test_extra_cells() {
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   | Cell   |
| Cell   | Cell   | Cell   |
"#;

        let violation = assert_single_violation(MD056::new(), content);
        assert_eq!(violation.line, 4);
        assert!(violation.message.contains("extra 1 cells"));
    }

    #[test]
    fn test_multiple_violations() {
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   |
| Cell   | Cell   | Cell   |
"#;

        let violations = assert_violation_count(MD056::new(), content, 2);

        assert_eq!(violations[0].line, 3);
        assert!(violations[0].message.contains("missing 1 cells"));

        assert_eq!(violations[1].line, 4);
        assert!(violations[1].message.contains("extra 1 cells"));
    }

    #[test]
    fn test_single_column_table() {
        let content = r#"| Header |
| ------ |
| Cell   |
| Cell   |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_empty_table() {
        let content = r#"| |
|---|
| |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_multiple_tables() {
        let content = r#"| Table 1 | Header |
| ------- | ------ |
| Cell    | Cell   |

| Table 2 | Header |
| ------- | ------ |
| Cell    |
"#;

        let violation = assert_single_violation(MD056::new(), content);
        assert_eq!(violation.line, 7);
        assert!(violation.message.contains("missing 1 cells"));
    }

    #[test]
    fn test_fallback_multiple_tables() {
        let content = r#"| Table 1 | Header |
| ------- | ------ |
| Cell    | Cell   |

| Table 2 | Header |
| ------- | ------ |
| Cell    |
"#;

        // Test fallback implementation specifically
        use std::path::PathBuf;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD056::new();
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        let violations = assert_violation_count(rule, content, 1);
        assert_eq!(violations[0].line, 7);
        assert!(violations[0].message.contains("missing 1 cells"));
    }

    #[test]
    fn test_fallback_method() {
        // Test when no AST is available
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   | Cell   |
| Cell   |
"#;

        let rule = MD056::new();
        let violations = rule.check(&create_document(content)).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 4);
        assert!(violations[0].message.contains("missing 1 cells"));
    }

    #[test]
    fn test_edge_case_empty_rows() {
        let content = r#"| Header | Header |
| ------ | ------ |
|        |        |
|        |
"#;

        let violation = assert_single_violation(MD056::new(), content);
        assert_eq!(violation.line, 4);
        assert!(violation.message.contains("missing 1 cells"));
    }

    #[test]
    fn test_table_with_varying_column_counts() {
        let content = r#"| A | B | C |
| - | - | - |
| 1 | 2 |
| 4 | 5 | 6 | 7 |
| 8 | 9 | 10 |
"#;

        let violations = assert_violation_count(MD056::new(), content, 2);
        assert_eq!(violations[0].line, 3);
        assert!(violations[0].message.contains("missing 1 cells"));
        assert_eq!(violations[1].line, 4);
        assert!(violations[1].message.contains("extra 1 cells"));
    }

    #[test]
    fn test_complex_table_structure() {
        let content = r#"| Column 1 | Column 2 | Column 3 | Column 4 |
| -------- | -------- | -------- | -------- |
| Data     | Data     | Data     | Data     |
| Data     | Data     |          |          |
| Data     |          |          |          |
| Data     | Data     | Data     |          |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_table_with_pipes_in_content() {
        let content = r#"| Code | Description |
| ---- | ----------- |
| `a`  | Pipe char   |
| `b`  | With pipe   |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_malformed_table_structure() {
        let content = r#"| Header | Header |
| Cell   | Cell   |
| ------ | ------ |
| Cell   | Cell   |
"#;

        // This tests the fallback parsing with malformed structure
        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_table_cell_count_edge_cases() {
        let content = r#"| A |
| - |
|   |
| B |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_no_tables_in_document() {
        let content = r#"# Heading

This is just text with no tables.

Some more text here.
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_table_within_other_content() {
        let content = r#"# Document Title

Some introductory text.

| Name | Age | City |
| ---- | --- | ---- |
| John | 30  |      |

More text after the table.
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_large_table_consistency() {
        let content = r#"| C1 | C2 | C3 | C4 | C5 |
| -- | -- | -- | -- | -- |
| D1 | D2 | D3 | D4 | D5 |
| D1 | D2 | D3 | D4 | D5 |
| D1 | D2 | D3 | D4 |    |
| D1 | D2 | D3 | D4 | D5 |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_table_row_parsing_edge_cases() {
        let content = r#"| Header |
|--------|
| Cell   |
|        |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_ast_not_available_error_path() {
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   |
"#;

        let rule = MD056::new();
        // Test with AST explicitly set to None to trigger fallback
        let violations = rule
            .check_with_ast(&create_document(content), None)
            .unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("missing 1 cells"));
    }

    #[test]
    fn test_complex_table_scenarios() {
        // Test basic table functionality - use consistent column count
        let content = r#"| Code | Description |
| ---- | ----------- |
| abc  | Pipe char |
| def  | Another value |
"#;

        assert_no_violations(MD056::new(), content);
    }

    #[test]
    fn test_count_cells_functionality() {
        // Test internal cell counting logic with various scenarios
        let rule = MD056::new();

        // Test different pipe configurations
        let scenarios = vec![
            ("| A |", 1),
            ("| A | B |", 2),
            ("| A | B | C |", 3),
            ("|A|B|", 2),
            ("| | |", 2),
        ];

        // Since count_cells is private, we test through behavior
        for (line, expected_count) in scenarios {
            let content = format!(
                "{}\n|---|\n{}",
                "| Header |"
                    .repeat(expected_count)
                    .replace(" |", " | ")
                    .trim_end(),
                line
            );

            if line.matches('|').count() - 1 != expected_count {
                // Should produce violation
                let violations = rule.check(&create_document(&content)).unwrap();
                assert!(
                    !violations.is_empty(),
                    "Expected violation for line: {line}"
                );
            }
        }
    }

    #[test]
    fn test_table_row_detection_edge_cases() {
        // Test is_table_row logic with various edge cases
        let content = r#"| Valid | Table | Row |
| ----- | ----- | --- |
Not a table row
| Valid | Row |
|Invalid|
||
|   |   |   |
"#;

        let rule = MD056::new();
        let violations = rule.check(&create_document(content)).unwrap();
        // Should find violations for rows with wrong column counts
        assert!(!violations.is_empty());
    }

    #[test]
    fn test_fallback_table_detection() {
        // Test the fallback parsing when AST is not available
        let rule = MD056::new();

        // Test table end detection on blank line
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   | Cell   |

Not a table anymore
| Header |
| ------ |
| Cell   |
"#;

        let violations = rule.check(&create_document(content)).unwrap();
        // Test passes if parsing completes without panic
        let _ = violations;
    }

    #[test]
    fn test_table_state_transitions() {
        // Test in_table state transitions in fallback method
        let rule = MD056::new();

        let content = r#"Regular text
| Start | Table |
| ----- | ----- |
| Row   |

Back to regular text
| Another | Table |
| ------- | ----- |
| Cell    | Cell  |
"#;

        let violations = rule.check(&create_document(content)).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("missing 1 cells"));
    }

    #[test]
    fn test_row_type_messages() {
        // Test different row type error messages - simplified to avoid multiple violations
        let content = r#"| Header | Header |
| ------ | ------ |
| Cell   |"#;

        let violation = assert_single_violation(MD056::new(), content);
        assert!(violation.message.contains("data row"));
        assert!(violation.message.contains("missing"));
    }

    #[test]
    fn test_pipe_counting_edge_cases() {
        // Test pipe counting with different scenarios
        let rule = MD056::new();

        // Test edge case where line has pipes but isn't a table
        let content = r#"This line has | pipes but isn't a table
| Header | Header |
| ------ | ------ |
| Cell   | Cell   |
"#;

        assert_no_violations(rule, content);
    }

    #[test]
    fn test_expected_column_calculation() {
        // Test how expected column count is determined
        let scenarios = vec![
            // Different header configurations
            (
                r#"| A |
| - |
| 1 | 2 |"#,
                1,
            ),
            (
                r#"| A | B | C |
| - | - | - |
| 1 | 2 |"#,
                1,
            ),
        ];

        for (content, expected_violations) in scenarios {
            let violations = assert_violation_count(MD056::new(), content, expected_violations);
            assert!(!violations.is_empty());
        }
    }

    #[test]
    fn test_md056_fix_missing_cells() {
        let content = r#"| Header 1 | Header 2 | Header 3 |
| --------- | --------- | --------- |
| Cell 1    | Cell 2    |
"#;

        let document =
            Document::new(content.to_string(), std::path::PathBuf::from("test.md")).unwrap();
        let rule = MD056::new();
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("missing 1 cells"));
        assert!(violations[0].fix.is_some());

        let (fixed, unfixed) =
            mdbook_lint_core::LintEngine::new().apply_fixes(content, &violations);
        assert!(unfixed.is_empty());
        assert_eq!(
            fixed,
            "| Header 1 | Header 2 | Header 3 |\n| --------- | --------- | --------- |\n| Cell 1    | Cell 2    | |\n"
        );
    }

    #[test]
    fn test_md056_fix_extra_cells() {
        let content = r#"| Header 1 | Header 2 |
| --------- | --------- |
| Cell 1    | Cell 2    | Cell 3    | Cell 4 |
"#;

        let document =
            Document::new(content.to_string(), std::path::PathBuf::from("test.md")).unwrap();
        let rule = MD056::new();
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("extra 2 cells"));
        // Extra cells hold content, so they are not removed automatically.
        assert!(violations[0].fix.is_none());
    }

    #[test]
    fn test_md056_can_fix() {
        let rule = MD056::new();
        assert!(Rule::can_fix(&rule));
    }
}
