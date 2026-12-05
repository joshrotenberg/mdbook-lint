//! MD044: Proper names should have correct capitalization
//!
//! This rule checks that proper names (like company names, product names, etc.)
//! are capitalized correctly throughout the document.

use super::literal_code::code_span_length;
use mdbook_lint_core::error::Result;
use mdbook_lint_core::rule::{Rule, RuleCategory, RuleMetadata};
use mdbook_lint_core::{
    Document,
    violation::{Severity, Violation},
};
use regex::Regex;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

/// An HTML opening or closing tag at the start of the text, as CommonMark defines them
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^</?[A-Za-z][A-Za-z0-9-]*(?:\s+[A-Za-z_:][A-Za-z0-9_.:-]*(?:\s*=\s*(?:[^\s"'=<>`]+|'[^']*'|"[^"]*"))?)*\s*/?>"#,
    )
    .expect("Invalid regex")
});

/// Rule to check proper name capitalization
pub struct MD044 {
    /// Map of lowercase names to their correct capitalization
    proper_names: HashMap<String, String>,
    /// Whether to check names inside fenced code blocks
    code_blocks: bool,
    /// Whether to check names inside HTML tags
    html_elements: bool,
}

impl MD044 {
    /// Create a new MD044 rule with default proper names
    pub fn new() -> Self {
        let mut proper_names = HashMap::new();

        // Add common technology names that are often miscapitalized
        proper_names.insert("javascript".to_string(), "JavaScript".to_string());
        proper_names.insert("typescript".to_string(), "TypeScript".to_string());
        proper_names.insert("github".to_string(), "GitHub".to_string());
        proper_names.insert("gitlab".to_string(), "GitLab".to_string());
        proper_names.insert("bitbucket".to_string(), "Bitbucket".to_string());
        proper_names.insert("nodejs".to_string(), "Node.js".to_string());
        proper_names.insert("mysql".to_string(), "MySQL".to_string());
        proper_names.insert("postgresql".to_string(), "PostgreSQL".to_string());
        proper_names.insert("mongodb".to_string(), "MongoDB".to_string());
        proper_names.insert("redis".to_string(), "Redis".to_string());
        proper_names.insert("docker".to_string(), "Docker".to_string());
        proper_names.insert("kubernetes".to_string(), "Kubernetes".to_string());
        proper_names.insert("aws".to_string(), "AWS".to_string());
        proper_names.insert("azure".to_string(), "Azure".to_string());
        proper_names.insert("google cloud".to_string(), "Google Cloud".to_string());
        proper_names.insert("gcp".to_string(), "GCP".to_string());
        proper_names.insert("react".to_string(), "React".to_string());
        proper_names.insert("vue".to_string(), "Vue".to_string());
        proper_names.insert("angular".to_string(), "Angular".to_string());
        proper_names.insert("webpack".to_string(), "webpack".to_string());
        proper_names.insert("eslint".to_string(), "ESLint".to_string());
        proper_names.insert("prettier".to_string(), "Prettier".to_string());
        proper_names.insert("babel".to_string(), "Babel".to_string());
        proper_names.insert("json".to_string(), "JSON".to_string());
        proper_names.insert("xml".to_string(), "XML".to_string());
        proper_names.insert("html".to_string(), "HTML".to_string());
        proper_names.insert("css".to_string(), "CSS".to_string());
        proper_names.insert("sass".to_string(), "Sass".to_string());
        proper_names.insert("scss".to_string(), "SCSS".to_string());
        // Note: "less" and "rest" are intentionally excluded from defaults
        // because they are commonly used as regular English words:
        // - "less" as in "less often", "less code"
        // - "rest" as in "the rest of", "rest of the file"
        // Users can add these via configuration if they specifically want to
        // enforce "Less" (CSS preprocessor) or "REST" (API style).
        proper_names.insert("api".to_string(), "API".to_string());
        proper_names.insert("graphql".to_string(), "GraphQL".to_string());
        proper_names.insert("oauth".to_string(), "OAuth".to_string());
        proper_names.insert("jwt".to_string(), "JWT".to_string());
        proper_names.insert("http".to_string(), "HTTP".to_string());
        proper_names.insert("https".to_string(), "HTTPS".to_string());
        proper_names.insert("tcp".to_string(), "TCP".to_string());
        proper_names.insert("udp".to_string(), "UDP".to_string());
        proper_names.insert("ip".to_string(), "IP".to_string());
        proper_names.insert("dns".to_string(), "DNS".to_string());
        proper_names.insert("url".to_string(), "URL".to_string());
        proper_names.insert("uri".to_string(), "URI".to_string());
        proper_names.insert("uuid".to_string(), "UUID".to_string());

        Self::with_names(proper_names)
    }

    /// Create a new MD044 rule with custom proper names
    pub fn with_names(proper_names: HashMap<String, String>) -> Self {
        Self {
            proper_names,
            code_blocks: false,
            html_elements: false,
        }
    }

    /// Create MD044 from configuration
    pub fn from_config(config: &toml::Value) -> Self {
        let mut rule = Self::new();

        if let Some(names_value) = config.get("names")
            && let Some(names_table) = names_value.as_table()
        {
            // Clear default names and use only configured ones
            rule.proper_names.clear();
            for (key, value) in names_table {
                if let Some(correct_name) = value.as_str() {
                    rule.proper_names
                        .insert(key.to_lowercase(), correct_name.to_string());
                }
            }
        }

        // An empty array is the documented default, so it keeps the built-in names
        if let Some(names) = config.get("names").and_then(|value| value.as_array())
            && !names.is_empty()
        {
            rule.proper_names = names
                .iter()
                .filter_map(|name| name.as_str())
                .map(|name| (name.to_lowercase(), name.to_string()))
                .collect();
        }

        if let Some(code_blocks) = config
            .get("code_blocks")
            .or_else(|| config.get("code-blocks"))
            .and_then(|value| value.as_bool())
        {
            rule.code_blocks = code_blocks;
        }

        if let Some(html_elements) = config
            .get("html_elements")
            .or_else(|| config.get("html-elements"))
            .and_then(|value| value.as_bool())
        {
            rule.html_elements = html_elements;
        }

        rule
    }

    /// Add a proper name to the list
    #[allow(dead_code)]
    pub fn add_name(&mut self, incorrect: String, correct: String) {
        self.proper_names.insert(incorrect.to_lowercase(), correct);
    }

    /// Check a line for proper name violations
    fn check_line_names(
        &self,
        line: &str,
        line_number: usize,
        in_code_block: bool,
    ) -> Vec<Violation> {
        let mut violations = Vec::new();

        // Skip empty lines
        if line.trim().is_empty() {
            return violations;
        }

        // Find all matches and their positions first
        let mut matches = Vec::new();
        let line_lower = line.to_lowercase();
        let lower_offsets = lowercase_offsets(line);

        for (incorrect_lower, correct) in &self.proper_names {
            for (lower_start, name) in line_lower.match_indices(incorrect_lower.as_str()) {
                // Convert the match to character indices in the original line, skipping
                // one that covers only part of a character's lowercase form
                let lower_end = lower_start + name.len();
                let (Ok(char_pos), Ok(end_char_pos)) = (
                    lower_offsets.binary_search(&lower_start),
                    lower_offsets.binary_search(&lower_end),
                ) else {
                    continue;
                };

                // Check word boundaries using character positions
                let line_chars: Vec<char> = line.chars().collect();
                let is_word_start = !joins_word(line_chars.iter().take(char_pos).rev());
                let is_word_end = !joins_word(line_chars.iter().skip(end_char_pos));

                if is_word_start && is_word_end {
                    // Extract the actual text using character indices
                    let actual_text: String = line_chars[char_pos..end_char_pos].iter().collect();

                    // Only flag if it's not already correctly capitalized
                    if actual_text != *correct {
                        // Use the original byte position for compatibility with existing methods
                        // but make sure it's safe by using char_indices
                        let safe_byte_pos = line
                            .char_indices()
                            .nth(char_pos)
                            .map(|(pos, _)| pos)
                            .unwrap_or(0);

                        // Skip if this appears to be a file extension (preceded by '.')
                        // e.g., ".html", ".json", ".xml"
                        let is_file_extension =
                            char_pos > 0 && line_chars.get(char_pos - 1) == Some(&'.');

                        // Skip if this appears to be in a code span or URL context
                        if !is_file_extension
                            && !starts_dotted_name(line_chars.iter().skip(end_char_pos))
                            && (in_code_block || !self.is_in_code_span(line, safe_byte_pos))
                            && !self.is_in_url_context(line, safe_byte_pos)
                        {
                            matches.push((char_pos, actual_text, correct.clone()));
                        }
                    }
                }
            }
        }

        // Sort matches by position to maintain text order
        matches.sort_by_key(|(pos, _, _)| *pos);

        // Create violations in order
        for (pos, actual_text, correct) in matches {
            violations.push(self.create_violation(
                format!("Proper name '{actual_text}' should be capitalized as '{correct}'"),
                line_number,
                pos + 1, // Convert to 1-based column
                Severity::Warning,
            ));
        }

        violations
    }

    /// Check if a position is inside a code span
    fn is_in_code_span(&self, line: &str, pos: usize) -> bool {
        let chars: Vec<char> = line.chars().collect();
        let mut in_code_span = false;
        let mut i = 0;

        // Convert byte position to character position
        let char_pos = line[..pos.min(line.len())].chars().count();

        while i < chars.len() && i <= char_pos {
            if chars[i] == '`' {
                // Count consecutive backticks
                let mut _backtick_count = 0;
                let _start = i;
                while i < chars.len() && chars[i] == '`' {
                    _backtick_count += 1;
                    i += 1;
                }

                if in_code_span {
                    // Check if this closes the code span (same number of backticks)
                    in_code_span = false; // Simplified - just toggle
                } else {
                    in_code_span = true;
                }
            } else {
                i += 1;
            }
        }

        in_code_span
    }

    /// Check if a position is inside a URL context
    fn is_in_url_context(&self, line: &str, pos: usize) -> bool {
        // Check for various URL patterns that should be excluded from proper name checking

        // 1. Check for bare URLs (http://, https://, ftp://, etc.)
        if let Some(url_start) = self.find_url_start(line, pos)
            && let Some(url_end) = self.find_url_end(line, url_start)
        {
            return pos >= url_start && pos < url_end;
        }

        // 2. Check for markdown link URLs [text](url)
        // find_markdown_link_url already checks if the position is within the URL
        // and returns Some only if it is, so we just need to check if it found a match
        self.find_markdown_link_url(line, pos).is_some()
    }

    /// Find the start of a URL that contains the given position
    fn find_url_start(&self, line: &str, pos: usize) -> Option<usize> {
        let schemes = [
            "https://", "http://", "ftp://", "ftps://", "mailto:", "file://",
        ];

        // Look backwards from pos to find a URL scheme
        // We need to check all possible positions from the beginning of the line up to pos
        for scheme in &schemes {
            // Use char_indices to get character boundary positions
            for (char_pos, _) in line.char_indices() {
                if char_pos > pos {
                    break; // Past our search position
                }

                // Check if we have enough bytes remaining for the scheme
                if char_pos + scheme.len() <= line.len() {
                    // Check if the end position is also a character boundary
                    let end_pos = char_pos + scheme.len();
                    if line.is_char_boundary(end_pos) {
                        // Safe to slice since both positions are character boundaries
                        let slice = &line[char_pos..end_pos];
                        if slice.eq_ignore_ascii_case(scheme) {
                            // Found a scheme - now check if our position would be within this URL
                            if let Some(url_end) = self.find_url_end(line, char_pos)
                                && pos >= char_pos
                                && pos < url_end
                            {
                                return Some(char_pos);
                            }
                        }
                    }
                }
            }
        }

        None
    }

    /// Find the end of a URL starting at url_start
    fn find_url_end(&self, line: &str, url_start: usize) -> Option<usize> {
        let chars: Vec<char> = line.chars().collect();

        // Convert byte position to character position
        let char_start = line[..url_start.min(line.len())].chars().count();
        let mut i = char_start;

        // Skip the scheme part
        while i < chars.len() && chars[i] != ':' {
            i += 1;
        }
        if i < chars.len() && chars[i] == ':' {
            i += 1;
            // Skip // if present
            if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '/' {
                i += 2;
            }
        }

        // Continue until we hit a character that typically ends URLs
        while i < chars.len() {
            match chars[i] {
                // Characters that end URLs
                ' ' | '\t' | '\n' | ')' | ']' | ',' | ';' | '"' | '\'' => break,
                // Continue for valid URL characters
                _ => i += 1,
            }
        }

        Some(i)
    }

    /// Find markdown link URL range [text](url) if pos is within the URL part
    fn find_markdown_link_url(&self, line: &str, pos: usize) -> Option<(usize, usize)> {
        let chars: Vec<char> = line.chars().collect();

        // Convert byte position to character position
        let char_pos = line[..pos.min(line.len())].chars().count();

        // Look for markdown link pattern around the position
        // We need to find [text](url) where pos is within the url part

        // Look backwards for ]( pattern
        let mut i = if char_pos > 0 { char_pos - 1 } else { 0 };
        let mut found_paren = false;
        let mut found_bracket = false;

        while i > 0 {
            if i < chars.len() && chars[i] == '(' && !found_paren {
                found_paren = true;
            } else if i < chars.len() && chars[i] == ']' && found_paren && !found_bracket {
                found_bracket = true;
                break;
            } else if i < chars.len() && (chars[i] == ' ' || chars[i] == '\n') {
                // Break if we hit whitespace without finding the pattern
                break;
            }
            if i == 0 {
                break;
            }
            i -= 1;
        }

        if !found_bracket || !found_paren {
            return None;
        }

        // Find the opening paren after the ]
        let mut paren_pos = i + 1;
        while paren_pos < chars.len() && chars[paren_pos] != '(' {
            paren_pos += 1;
        }

        if paren_pos >= chars.len() {
            return None;
        }

        // Find the closing paren
        let url_start = paren_pos + 1;
        let mut url_end = url_start;
        while url_end < chars.len() && chars[url_end] != ')' {
            url_end += 1;
        }

        if url_end >= chars.len() {
            return None;
        }

        // Check if char_pos is within the URL part
        if char_pos >= url_start && char_pos < url_end {
            Some((url_start, url_end))
        } else {
            None
        }
    }

    /// Get code block ranges to exclude from checking
    fn get_code_block_ranges(&self, lines: &[&str]) -> Vec<bool> {
        let mut in_code_block = vec![false; lines.len()];
        let mut in_fenced_block = false;

        for (i, line) in lines.iter().enumerate() {
            // Check for fenced code blocks
            if is_code_fence(line) {
                in_fenced_block = !in_fenced_block;
                in_code_block[i] = true;
                continue;
            }

            if in_fenced_block {
                in_code_block[i] = true;
                continue;
            }
        }

        in_code_block
    }
}

/// The byte offset in `line.to_lowercase()` where each character of `line` starts,
/// followed by the length of the lowercased text
///
/// Lowercasing can change a character's byte length, so these differ from the offsets
/// in `line` itself.
fn lowercase_offsets(line: &str) -> Vec<usize> {
    let mut offsets = vec![0];
    let mut end = 0;
    for c in line.chars() {
        end += c.to_lowercase().map(char::len_utf8).sum::<usize>();
        offsets.push(end);
    }
    offsets
}

/// Whether the characters next to a name make it part of a longer word
///
/// Underscores join an identifier such as `json_encode`, but not the emphasis in
/// `_json_`, where no letter or digit follows them.
fn joins_word<'a>(mut adjacent: impl Iterator<Item = &'a char>) -> bool {
    adjacent
        .find(|c| **c != '_')
        .is_some_and(|c| c.is_alphanumeric())
}

/// Whether the characters after a name continue it as a domain or file name
///
/// A library name such as `vue.js` is still a proper name.
fn starts_dotted_name<'a>(mut after: impl Iterator<Item = &'a char>) -> bool {
    if after.next() != Some(&'.') {
        return false;
    }
    let rest: String = after
        .take_while(|c| c.is_alphanumeric() || **c == '.')
        .collect();
    let labels = rest.trim_end_matches('.');
    labels.starts_with(char::is_alphanumeric) && !labels.eq_ignore_ascii_case("js")
}

/// Replace HTML tags with spaces, keeping line breaks and character positions
///
/// A tag cannot cross a blank line or a code fence, so each block is masked on its own.
fn mask_html_tags(content: &str) -> Cow<'_, str> {
    let mut masked = String::with_capacity(content.len());
    let mut block_start = 0;
    let mut line_start = 0;

    for line in content.split_inclusive('\n') {
        let line_end = line_start + line.len();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            masked.push_str(&mask_tags_in_block(&content[block_start..line_start]));
            masked.push_str(line);
            block_start = line_end;
        }
        line_start = line_end;
    }
    masked.push_str(&mask_tags_in_block(&content[block_start..]));

    Cow::Owned(masked)
}

/// Replace the HTML tags in one block, leaving code spans and escaped characters
fn mask_tags_in_block(block: &str) -> String {
    let mut masked = String::with_capacity(block.len());
    let mut rest = block;

    while let Some(next) = rest.find(['`', '<', '\\']) {
        masked.push_str(&rest[..next]);
        rest = &rest[next..];

        let tag = HTML_TAG.find(rest);
        let length = match rest.as_bytes()[0] {
            b'`' => code_span_length(rest),
            b'<' => tag.map_or(1, |tag| tag.end()),
            _ => rest.chars().take(2).map(char::len_utf8).sum(),
        };
        let (token, after) = rest.split_at(length);
        if tag.is_some() {
            masked.extend(token.chars().map(|c| if c == '\n' { c } else { ' ' }));
        } else {
            masked.push_str(token);
        }
        rest = after;
    }

    masked.push_str(rest);
    masked
}

impl Default for MD044 {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a line opens or closes a fenced code block
fn is_code_fence(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

impl Rule for MD044 {
    fn id(&self) -> &'static str {
        "MD044"
    }

    fn name(&self) -> &'static str {
        "proper-names"
    }

    fn description(&self) -> &'static str {
        "Proper names should have the correct capitalization"
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::stable(RuleCategory::Content).introduced_in("mdbook-lint v0.1.0")
    }

    fn check_with_ast<'a>(
        &self,
        document: &Document,
        _ast: Option<&'a comrak::nodes::AstNode<'a>>,
    ) -> Result<Vec<Violation>> {
        let mut violations = Vec::new();
        let content = if self.html_elements {
            Cow::Borrowed(document.content.as_str())
        } else {
            mask_html_tags(&document.content)
        };
        let lines: Vec<&str> = content.lines().collect();
        let in_code_block = self.get_code_block_ranges(&lines);

        for (line_number, line) in lines.iter().enumerate() {
            let line_number = line_number + 1;

            // Skip code fences, and lines inside code blocks unless configured
            let in_code_block = in_code_block[line_number - 1];
            if in_code_block && (!self.code_blocks || is_code_fence(line)) {
                continue;
            }

            violations.extend(self.check_line_names(line, line_number, in_code_block));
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

    /// The line and name of each violation in `content`, with MD044 set up by `config`
    fn check_with_config(config: &str, content: &str) -> Vec<(usize, String)> {
        let rule = MD044::from_config(&toml::from_str(config).unwrap());
        rule.check(&create_test_document(content))
            .unwrap()
            .iter()
            .map(|v| (v.line, v.message.split('\'').nth(1).unwrap().to_string()))
            .collect()
    }

    #[test]
    fn test_md044_correct_capitalization_valid() {
        let content = r#"This document uses JavaScript and GitHub correctly.

We also use Node.js and MongoDB in our stack.

The API is built with GraphQL and runs on AWS.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md044_incorrect_capitalization_violation() {
        let content = r#"This document uses javascript and github incorrectly.

We also use nodejs and mongodb in our stack.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 4);
        assert!(violations[0].message.contains("javascript"));
        assert!(violations[0].message.contains("JavaScript"));
        assert!(violations[1].message.contains("github"));
        assert!(violations[1].message.contains("GitHub"));
        assert!(violations[2].message.contains("nodejs"));
        assert!(violations[2].message.contains("Node.js"));
        assert!(violations[3].message.contains("mongodb"));
        assert!(violations[3].message.contains("MongoDB"));
    }

    #[test]
    fn test_md044_mixed_correct_incorrect() {
        let content = r#"We use JavaScript (correct) but also javascript (incorrect).

GitHub is right, but github is wrong.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2);
        assert!(violations[0].message.contains("javascript"));
        assert!(violations[1].message.contains("github"));
    }

    #[test]
    fn test_md044_code_blocks_ignored() {
        let content = r#"We use JavaScript in our application.

```javascript
// This javascript in code should be ignored
console.log("github");
```

But javascript outside code blocks should be flagged.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 8);
    }

    #[test]
    fn test_md044_code_spans_ignored() {
        let content = r#"We use JavaScript, and in code we write `javascript` or `github.com`.

But javascript outside of `code spans` should be flagged.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 3);
    }

    #[test]
    fn test_md044_custom_names() {
        let content = r#"We use mycompany products and someapi.

This should flag mycompany and someapi.
"#;

        let mut custom_names = HashMap::new();
        custom_names.insert("mycompany".to_string(), "MyCompany".to_string());
        custom_names.insert("someapi".to_string(), "SomeAPI".to_string());

        let document = create_test_document(content);
        let rule = MD044::with_names(custom_names);
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 4); // 2 on each line
        assert!(violations[0].message.contains("MyCompany"));
        assert!(violations[1].message.contains("SomeAPI"));
    }

    #[test]
    fn test_md044_names_array() {
        let content = "Use zorble and github here.";
        let zorble = [(1, "zorble".to_string())];
        let github = [(1, "github".to_string())];

        assert_eq!(check_with_config(r#"names = ["Zorble"]"#, content), zorble);
        assert_eq!(
            check_with_config(r#"names = { zorble = "Zorble" }"#, content),
            zorble
        );

        // The documented default keeps the built-in names
        assert_eq!(check_with_config("names = []", content), github);
    }

    #[test]
    fn test_md044_names_array_non_ascii() {
        assert_eq!(
            check_with_config(r#"names = ["Élan"]"#, "Use élan and Élan here."),
            [(1, "élan".to_string())]
        );
    }

    #[test]
    fn test_md044_code_blocks_option() {
        let content = "Use github.\n\n```json\nmysql `redis`\n```\n\nUse `docker`.\n";
        let outside = [(1, "github".to_string())];

        assert_eq!(check_with_config("", content), outside);
        assert_eq!(check_with_config("code_blocks = false", content), outside);

        // Backticks are plain text in a code block, and the fence is not its content
        assert_eq!(
            check_with_config("code_blocks = true", content),
            [
                (1, "github".to_string()),
                (4, "mysql".to_string()),
                (4, "redis".to_string())
            ]
        );
    }

    #[test]
    fn test_md044_word_boundaries() {
        let content = r#"The word javascript should be flagged.

But javascriptlike should not be flagged (it's a different word).

And notjavascript should also not be flagged.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 1);
    }

    #[test]
    fn test_md044_case_insensitive_matching() {
        let content = r#"We use Javascript, JAVASCRIPT, and JaVaScRiPt.

All variations should be flagged.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 3);
        assert!(violations[0].message.contains("Javascript"));
        assert!(violations[1].message.contains("JAVASCRIPT"));
        assert!(violations[2].message.contains("JaVaScRiPt"));
    }

    #[test]
    fn test_md044_multiple_occurrences_per_line() {
        let content = r#"Using javascript and github and nodejs in the same line.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 3);
        assert!(violations[0].message.contains("javascript"));
        assert!(violations[1].message.contains("github"));
        assert!(violations[2].message.contains("nodejs"));
    }

    #[test]
    fn test_md044_no_proper_names() {
        let content = r#"This document doesn't contain any configured proper names.

Just regular words and sentences here.

Nothing to flag in this content.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md044_acronyms() {
        // Note: "rest" is excluded from defaults because it's commonly used as
        // a regular English word ("the rest of"). Users can add it via config.
        let content = r#"We use api and json in our application.

These should be API and JSON.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2); // Only line 1 has incorrect capitalization
        assert!(violations[0].message.contains("API"));
        assert!(violations[1].message.contains("JSON"));
    }

    #[test]
    fn test_md044_multi_word_names() {
        let content = r#"We deploy to google cloud platform.

Should be Google Cloud not google cloud.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();
        assert_eq!(violations.len(), 2);
        assert!(violations[0].message.contains("google cloud"));
        assert!(violations[1].message.contains("google cloud"));
    }

    #[test]
    fn test_md044_url_false_positives() {
        let content = r#"Check out our repository at https://github.com/user/repo.

You can also visit http://example.com for more info.

Visit https://crates.io/crates/mdbook-lint for the package.

But github should still be flagged when not in URLs.
And https should be flagged when used as HTTPS protocol name.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // After fix: should only flag non-URL occurrences
        // In URLs, we shouldn't flag: https, github, http, crates
        // But we should still flag: github (line 7), https (line 8)

        println!("Violations found after fix: {}", violations.len());
        for (i, v) in violations.iter().enumerate() {
            println!("Violation {}: line {}, {}", i, v.line, v.message);
        }

        // Should only have 2 violations for the non-URL occurrences
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 7); // "github should still be flagged"
        assert_eq!(violations[1].line, 8); // "https should be flagged"
        assert!(violations[0].message.contains("github"));
        assert!(violations[1].message.contains("https"));
    }

    #[test]
    fn test_md044_markdown_links_with_urls() {
        let content = r#"Check out [GitHub](https://github.com) for repositories.

Visit [the documentation](http://docs.example.com) for more info.

Also see [Crates.io](https://crates.io) for Rust packages.

But github and http should be flagged in regular text.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // After fix: should only flag non-URL occurrences
        println!("Markdown link violations found: {}", violations.len());
        for (i, v) in violations.iter().enumerate() {
            println!("Violation {}: line {}, {}", i, v.line, v.message);
        }

        // Should only flag the instances in regular text, not in the URLs
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 7); // "github and http should be flagged"
        assert_eq!(violations[1].line, 7);
        assert!(violations[0].message.contains("github") || violations[0].message.contains("http"));
        assert!(violations[1].message.contains("github") || violations[1].message.contains("http"));
    }

    #[test]
    fn test_md044_bare_urls() {
        let content = r#"Visit https://github.com/user/repo directly.

Or go to http://example.com for info.

Plain URLs: https://crates.io and http://docs.rs should not be flagged.

But mentioning github or https in text should be flagged.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        println!("Bare URL violations found: {}", violations.len());
        for (i, v) in violations.iter().enumerate() {
            println!("Violation {}: line {}, {}", i, v.line, v.message);
        }

        // Should only flag the instances in regular text, not in the bare URLs
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 7); // "github or https in text should be flagged"
        assert_eq!(violations[1].line, 7);
        assert!(
            violations[0].message.contains("github") || violations[0].message.contains("https")
        );
        assert!(
            violations[1].message.contains("github") || violations[1].message.contains("https")
        );
    }

    #[test]
    fn test_md044_url_context_detection_comprehensive() {
        let content = r#"# URL Context Detection Tests

## Bare URLs should not be flagged
Visit https://github.com/user/repo for code.
Check out http://example.com/path?query=value.
Email me at mailto:user@github.com for questions.
Use ftp://files.example.com/downloads for files.

## Markdown links should not flag URLs
See [GitHub](https://github.com) for repositories.
Check [HTTP docs](http://example.com/docs) for info.
Visit [the site](https://crates.io/search?q=rust) for packages.

## Regular text should still be flagged
I use github for version control.
The https protocol is secure.
We need better http handling.

## Mixed scenarios
Check https://github.com but remember that github is popular.
Visit [GitHub](https://github.com) - github is widely used.
The url https://example.com shows that http redirects work.

## Edge cases
URL at end: https://github.com
URL in parentheses: (https://github.com/user/repo)
URL with punctuation: Visit https://github.com.
Multiple URLs: https://github.com and http://example.com are different.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        println!("Comprehensive test violations: {}", violations.len());
        for (i, v) in violations.iter().enumerate() {
            println!(
                "Violation {}: line {}, col {}, {}",
                i, v.line, v.column, v.message
            );
        }

        // Should only flag the non-URL occurrences
        // Expected violations:
        // Line 15: "github" in regular text
        // Line 16: "https" in regular text
        // Line 17: "http" in regular text
        // Line 20: "github" in regular text
        // Line 21: "github" in regular text
        // Line 22: "url" in regular text (added to proper names)
        // Line 22: "http" in regular text

        assert_eq!(violations.len(), 7);

        // Verify they're all from lines with regular text, not URLs
        for violation in &violations {
            assert!(violation.line >= 15); // All should be in the regular text section
        }
    }

    #[test]
    fn test_md044_url_detection_methods() {
        let rule = MD044::new();

        // Test bare URL detection

        assert!(rule.is_in_url_context("Visit https://github.com for code", 10)); // "https"
        assert!(rule.is_in_url_context("Visit https://github.com for code", 17)); // "github"
        assert!(!rule.is_in_url_context("Visit https://github.com for code", 30)); // "code"

        // Test markdown link URL detection
        assert!(rule.is_in_url_context("See [GitHub](https://github.com) here", 14)); // "https"
        assert!(rule.is_in_url_context("See [GitHub](https://github.com) here", 21)); // "github"
        assert!(!rule.is_in_url_context("See [GitHub](https://github.com) here", 4)); // "GitHub" in link text
        assert!(!rule.is_in_url_context("See [GitHub](https://github.com) here", 34)); // "here"

        // Test non-URL contexts
        assert!(!rule.is_in_url_context("I use github for development", 6)); // "github"
        assert!(!rule.is_in_url_context("The https protocol is secure", 4)); // "https"
    }

    #[test]
    fn test_md044_unicode_emoji_handling() {
        let content = r#"📖 javascript documentation and github 🚀 repositories are great.

Using nodejs with 🔥 performance and mongodb 💾 storage.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // Should find all 4 proper name violations without panicking
        assert_eq!(violations.len(), 4);
        assert!(violations[0].message.contains("javascript"));
        assert!(violations[1].message.contains("github"));
        assert!(violations[2].message.contains("nodejs"));
        assert!(violations[3].message.contains("mongodb"));
    }

    #[test]
    fn test_md044_unicode_mixed_scripts() {
        let content = r#"在中文文档中使用 javascript 和 github。

Русский текст с javascript и github тоже должен работать.

العربية مع javascript و github أيضاً.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // Should find violations without panicking on Unicode text
        // The exact count may vary due to Unicode word boundary detection
        assert!(violations.len() >= 4); // At least some violations should be found
        for violation in &violations {
            assert!(
                violation.message.contains("javascript") || violation.message.contains("github")
            );
        }
    }

    #[test]
    fn test_md044_unicode_case_folding() {
        let content = r#"Using javascript in our project.

İstanbul'da javascript kullanıyoruz.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // Should find the violations without panicking on Unicode case folding
        assert!(!violations.is_empty()); // At least the regular javascript should be found

        // Find the javascript violation
        let js_violation = violations.iter().find(|v| v.message.contains("javascript"));
        assert!(js_violation.is_some());
    }

    #[test]
    fn test_md044_unicode_combining_characters() {
        let content = r#"Using normal javascript here and also github.

Testing regular javascript and github again.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // Should handle text correctly and find all instances
        assert_eq!(violations.len(), 4);
        let js_violations: Vec<_> = violations
            .iter()
            .filter(|v| v.message.contains("javascript"))
            .collect();
        let gh_violations: Vec<_> = violations
            .iter()
            .filter(|v| v.message.contains("github"))
            .collect();

        assert_eq!(js_violations.len(), 2);
        assert_eq!(gh_violations.len(), 2);
    }

    #[test]
    fn test_md044_unicode_word_boundaries() {
        let content = r#"Testing javascript🔥fast and github⭐popular.

Also javascript‿linked and github🌟awesome.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // Unicode characters should properly separate words for boundary detection
        assert_eq!(violations.len(), 4);
        assert!(violations.iter().any(|v| v.message.contains("javascript")));
        assert!(violations.iter().any(|v| v.message.contains("github")));
    }

    #[test]
    fn test_md044_unicode_urls_with_emoji() {
        let content = r#"Visit 📖 https://github.com/user/repo 🚀 for documentation.

Check https://javascript.info 💡 for learning resources.

But standalone github and javascript should be flagged.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // Should only flag the non-URL instances
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].line, 5); // Line with standalone instances
        assert_eq!(violations[1].line, 5);
        assert!(
            violations[0].message.contains("github")
                || violations[0].message.contains("javascript")
        );
        assert!(
            violations[1].message.contains("github")
                || violations[1].message.contains("javascript")
        );
    }

    #[test]
    fn test_md044_still_works_for_non_urls() {
        let content = r#"We use javascript and github in our development.

The api uses json for data exchange.

These should all be flagged since they're not in URLs.
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        // Should flag javascript->JavaScript, github->GitHub, api->API, json->JSON
        assert_eq!(violations.len(), 4);
        assert!(violations[0].message.contains("javascript"));
        assert!(violations[1].message.contains("github"));
        assert!(violations[2].message.contains("api"));
        assert!(violations[3].message.contains("json"));
    }

    #[test]
    fn test_md044_bold_markdown_links_with_html_extension() {
        // This reproduces the bug from issue #246 where html in URLs wrapped in bold was flagged
        let content = r#"📖 **[Documentation](https://example.com/)** | 🚀 **[Getting Started](https://example.com/getting-started.html)**
"#;

        let document = create_test_document(content);
        let rule = MD044::new();
        let violations = rule.check(&document).unwrap();

        println!("Bold markdown link violations: {}", violations.len());
        for (i, v) in violations.iter().enumerate() {
            println!(
                "Violation {}: line {}, col {}, {}",
                i, v.line, v.column, v.message
            );
        }

        // Should have no violations - html is inside a URL
        assert_eq!(violations.len(), 0, "html in URL should not be flagged");
    }

    /// The names reported in `content`, in order
    fn reported(rule: &MD044, content: &str) -> Vec<String> {
        rule.check(&create_test_document(content))
            .unwrap()
            .iter()
            .map(|v| v.message.split('\'').nth(1).unwrap().to_string())
            .collect()
    }

    #[test]
    fn test_md044_names_inside_identifiers() {
        let rule = MD044::new();
        for content in ["## json_encode", "to_json", "parse_json_value", "json__v2"] {
            assert!(reported(&rule, content).is_empty(), "{content}");
        }
    }

    #[test]
    fn test_md044_names_in_underscore_emphasis() {
        let rule = MD044::new();
        for content in ["Use _github_.", "Use __github__ now", "_github is here_"] {
            assert_eq!(reported(&rule, content), ["github"], "{content}");
        }
    }

    #[test]
    fn test_md044_names_inside_domains() {
        let rule = MD044::new();
        assert!(reported(&rule, "[api.nasa.gov](https://api.nasa.gov/)").is_empty());
        assert!(reported(&rule, "Sign in at github.com first.").is_empty());

        assert!(reported(&rule, "See vue.js.org for more.").is_empty());

        assert_eq!(reported(&rule, "It returns json."), ["json"]);
        assert_eq!(reported(&rule, "It returns json...then stops"), ["json"]);
        assert_eq!(reported(&rule, "Built with vue.js."), ["vue"]);
        assert_eq!(reported(&rule, "It returns json. Then"), ["json"]);
        assert_eq!(reported(&rule, "Built with vue.js today"), ["vue"]);
    }

    #[test]
    fn test_md044_html_elements() {
        let content = "<a id=\"json\"></a>\n\n<img\n  alt=\"github logo\">\n\n<b>mysql</b>\n";

        assert_eq!(reported(&MD044::new(), content), ["mysql"]);

        let config = toml::from_str("html_elements = false").unwrap();
        assert_eq!(reported(&MD044::from_config(&config), content), ["mysql"]);

        let config = toml::from_str("html_elements = true").unwrap();
        assert_eq!(
            reported(&MD044::from_config(&config), content),
            ["json", "github", "mysql"]
        );
    }

    #[test]
    fn test_md044_position_after_html_tag() {
        let document = create_test_document("<b\ntitle=\"é\">x</b> github\n");
        let violations = MD044::new().check(&document).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!((violations[0].line, violations[0].column), (2, 17));
    }

    #[test]
    fn test_md044_unclosed_tag_does_not_hide_later_text() {
        let rule = MD044::new();
        let fenced = "```html\n<a title=\"\n```\nUse github.\n\nThe end\">\n\nUse mysql.\n";
        assert_eq!(reported(&rule, fenced), ["github", "mysql"]);

        let paragraph = "An open <a title=\"\n\nUse github.\n\nThe end\">\n";
        assert_eq!(reported(&rule, paragraph), ["github"]);

        for content in [
            "Type `<a title=\"`, use github, then `\">`.",
            "Type ``<a title=\"``, use github, then `\">`.",
            "Type ````a ``` <a title=\"````.\nUse github, then `\">`.",
            "Type \\<a title=\", use github, then \">.",
        ] {
            assert_eq!(reported(&rule, content), ["github"], "{content}");
        }
    }

    /// The column and name of each violation in `content`, in order
    fn reported_columns(content: &str) -> Vec<(usize, String)> {
        MD044::new()
            .check(&create_test_document(content))
            .unwrap()
            .into_iter()
            .map(|v| (v.column, v.message.split('\'').nth(1).unwrap().to_string()))
            .collect()
    }

    #[test]
    fn test_md044_lowercase_longer_than_original_before_multibyte() {
        assert_eq!(
            reported_columns("Use İİİİ ip→ here and github."),
            [(10, "ip".to_string()), (23, "github".to_string())]
        );
    }

    #[test]
    fn test_md044_lowercase_longer_than_original() {
        assert_eq!(
            reported_columns("İstanbul github here."),
            [(10, "github".to_string())]
        );
    }

    #[test]
    fn test_md044_lowercase_shorter_than_original() {
        // The Kelvin sign is 3 bytes and lowercases to a 1-byte `k`
        assert_eq!(
            reported_columns("At 5 \u{212A} github runs."),
            [(8, "github".to_string())]
        );
    }

    #[test]
    fn test_md044_match_ending_inside_a_lowercased_character() {
        // `İ` lowercases to `i` and a combining dot, so this is not `api`
        assert!(reported_columns("The APİ here.").is_empty());
    }
}
