//! MD014: Dollar signs used before commands without showing output
//!
//! This rule checks that shell commands in code blocks don't include dollar signs
//! as part of the command, which makes them harder to copy and paste.

use comrak::nodes::{AstNode, NodeValue};
use mdbook_lint_core::error::Result;
use mdbook_lint_core::rule::{AstRule, RuleCategory, RuleMetadata};
use mdbook_lint_core::{
    Document,
    violation::{Fix, Position, Severity, Violation},
};

/// Rule to check that shell commands don't include dollar signs
pub struct MD014;

impl AstRule for MD014 {
    fn id(&self) -> &'static str {
        "MD014"
    }

    fn name(&self) -> &'static str {
        "no-dollar-signs"
    }

    fn description(&self) -> &'static str {
        "Dollar signs used before commands without showing output"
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

        // Find all code block nodes
        for node in ast.descendants() {
            if let NodeValue::CodeBlock(code_block) = &node.data.borrow().value {
                let info = code_block.info.trim().to_lowercase();

                // Check if this is a shell-related code block
                if is_shell_language(&info) {
                    let content = &code_block.literal;
                    let lines: Vec<&str> = content.lines().collect();

                    for (line_idx, line) in lines.iter().enumerate() {
                        let trimmed = line.trim();

                        // Skip empty lines and comments
                        if trimmed.is_empty() || trimmed.starts_with('#') {
                            continue;
                        }

                        // Check if line starts with $ (potentially with whitespace)
                        if trimmed.starts_with('$') {
                            // Make sure it's not just a variable or other valid use
                            if is_command_prompt_dollar(trimmed)
                                && let Some((base_line, _)) = document
                                    .node_position(node)
                                    .map(|(line, column)| (line + frontmatter_offset, column))
                            {
                                // Check if this command has output following it
                                // If the next non-empty line doesn't start with $, it's likely output
                                let has_output = has_command_output(&lines, line_idx);

                                // Only flag if the command has NO output following it
                                // When output is shown, the $ helps distinguish input from output
                                if has_output {
                                    continue;
                                }

                                let actual_line = base_line + line_idx + 1; // +1 because code block content starts on next line

                                let message = format!(
                                    "Shell command should not include dollar sign prompt: '{trimmed}'"
                                );

                                match prompt_fix(document, actual_line, line) {
                                    Some(fix) => violations.push(self.create_violation_with_fix(
                                        message,
                                        actual_line,
                                        1,
                                        Severity::Warning,
                                        fix,
                                    )),
                                    None => violations.push(self.create_violation(
                                        message,
                                        actual_line,
                                        1,
                                        Severity::Warning,
                                    )),
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(violations)
    }
}

/// Build a fix that deletes the `$` prompt, and the spaces or tabs after it,
/// from source line `source_line`.
///
/// `literal_line` is the code block's own text for that line. Container
/// prefixes such as list indentation or `> ` appear only in the source line, so
/// the prompt is located by matching the literal line against the end of the
/// source line. Returns `None` when they do not match.
fn prompt_fix(document: &Document, source_line: usize, literal_line: &str) -> Option<Fix> {
    let source = document.lines.get(source_line.checked_sub(1)?)?;
    let source = source.strip_suffix('\r').unwrap_or(source);
    let prefix_len = source.len().checked_sub(literal_line.len())?;
    if !source.ends_with(literal_line) || !source.is_char_boundary(prefix_len) {
        return None;
    }

    let indent = literal_line.len() - literal_line.trim_start().len();
    let after_indent = &literal_line[indent..];
    let after_dollar = after_indent.strip_prefix('$')?;
    let spaces = after_dollar.len() - after_dollar.trim_start_matches([' ', '\t']).len();

    let dollar_byte = prefix_len + indent;
    let start_column = source[..dollar_byte].chars().count() + 1;
    let end_column = start_column + 1 + spaces;

    Some(Fix {
        description: "Remove dollar sign prompt from command".to_string(),
        replacement: Some(String::new()),
        start: Position {
            line: source_line,
            column: start_column,
        },
        end: Position {
            line: source_line,
            column: end_column,
        },
    })
}

/// Check if a command at the given index has output following it
/// Output is any non-empty line that doesn't start with $ (another command)
fn has_command_output(lines: &[&str], command_idx: usize) -> bool {
    // Look at the next line(s) until we hit another command or end of block
    for line in lines.iter().skip(command_idx + 1) {
        let trimmed = line.trim();

        // Skip empty lines
        if trimmed.is_empty() {
            continue;
        }

        // If the next non-empty line starts with $, it's another command, not output
        if is_command_prompt_dollar(trimmed) {
            return false;
        }

        // If the next non-empty line is a comment, skip it
        if trimmed.starts_with('#') {
            continue;
        }

        // Any other non-empty line is considered output
        return true;
    }

    // No output found
    false
}

/// Check if the language info indicates a shell-related code block
fn is_shell_language(info: &str) -> bool {
    let shell_languages = [
        "sh",
        "bash",
        "shell",
        "zsh",
        "fish",
        "csh",
        "tcsh",
        "ksh",
        "console",
        "terminal",
        "cmd",
        "powershell",
        "ps1",
    ];

    // Check if the info string starts with any shell language
    // (handles cases like "bash,no_run" or "sh copy")
    for lang in &shell_languages {
        if info == *lang
            || info.starts_with(&format!("{lang},"))
            || info.starts_with(&format!("{lang} "))
        {
            return true;
        }
    }

    false
}

/// Check if a dollar sign is being used as a command prompt
fn is_command_prompt_dollar(line: &str) -> bool {
    let trimmed = line.trim();

    // Must start with $
    if !trimmed.starts_with('$') {
        return false;
    }

    // Get the part after the $
    let after_dollar = &trimmed[1..];

    // If there's a space after $, it's likely a command prompt
    if after_dollar.starts_with(' ') {
        return true;
    }

    // If it's just $ followed by nothing, it's likely a prompt
    if after_dollar.is_empty() {
        return true;
    }

    // Don't flag common shell variable patterns
    // Like $VAR, $(command), ${var}, $((math))
    if after_dollar.starts_with('(')
        || after_dollar.starts_with('{')
        || after_dollar
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase() || c == '_')
    {
        return false;
    }

    // Don't flag multiple dollar signs ($$, $$$, etc.) - these are less likely to be prompts
    if after_dollar.starts_with('$') {
        return false;
    }

    // For anything else that looks like a command (lowercase letter after $), flag it
    // This catches cases like "$echo" or "$cd"
    if let Some(first_char) = after_dollar.chars().next() {
        first_char.is_ascii_lowercase()
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdbook_lint_core::Document;
    use mdbook_lint_core::rule::Rule;
    use std::path::PathBuf;

    #[test]
    fn test_md014_no_violations() {
        let content = r#"# Valid Shell Commands

These shell commands should not trigger violations:

```bash
echo "Hello, world!"
ls -la
cd /home/user
```

```sh
grep "pattern" file.txt
find . -name "*.rs"
```

Variables and substitutions are fine:

```bash
echo $HOME
echo $(date)
echo ${USER}
result=$((2 + 3))
```

Non-shell code blocks are ignored:

```rust
let x = "$not_a_shell_command";
```

```python
print("$this is fine")
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md014_dollar_sign_violations() {
        let content = r#"# Shell Commands with Dollar Signs

These should trigger violations:

```bash
$ echo "Hello, world!"
$ ls -la
```

```sh
$ cd /home/user
$ grep "pattern" file.txt
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 4);
        assert!(
            violations[0]
                .message
                .contains("Shell command should not include dollar sign prompt")
        );
        assert!(violations[0].message.contains("$ echo \"Hello, world!\""));
    }

    #[test]
    fn test_md014_mixed_valid_invalid() {
        // When commands have output following, they should NOT be flagged
        // Here: "$ echo" is followed by "ls -la" (output), "$ cd" is followed by "export" (output)
        // Only "$ grep" at the end has no output following
        let content = r#"# Mixed Valid and Invalid

```bash
# This is a comment
echo "This is fine"
$ echo "This is not fine"
ls -la
$ cd /home
export VAR="value"
$ grep "pattern" file.txt
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        // Only the last command "$ grep" is flagged - the others have output following
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("grep"));
    }

    #[test]
    fn test_md014_different_shell_languages() {
        let content = r#"# Different Shell Languages

```console
$ echo "console command"
```

```terminal
$ ls -la
```

```zsh
$ cd /home
```

```fish
$ grep "pattern" file.txt
```

```powershell
$ Get-Process
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 5);
    }

    #[test]
    fn test_md014_variables_not_flagged() {
        let content = r#"# Variable Usage

```bash
echo $HOME
echo $USER
echo ${HOME}/bin
echo $(date)
result=$((2 + 3))
$VAR="something"
$_PRIVATE_VAR="value"
```

These should not be flagged as they are valid shell syntax.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md014_empty_lines_and_comments() {
        // "$ echo" is followed by empty lines/comments then "$ ls -la" (another command, not output) - flagged
        // "$ ls -la" is followed by "echo" (output) - NOT flagged
        let content = r#"# Empty Lines and Comments

```bash
# This is a comment
$ echo "This should be flagged"

# Another comment

$ ls -la
echo "This is fine"
# Final comment
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        // Only "$ echo" is flagged - "$ ls -la" has output following it
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("echo"));
    }

    #[test]
    fn test_md014_non_shell_languages_ignored() {
        let content = r#"# Non-Shell Languages

```javascript
console.log("$ this is fine");
```

```python
print("$ also fine")
```

```rust
println!("$ still fine");
```

```markdown
$ This is in markdown, should be ignored
```

```
$ This has no language specified, should be ignored
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 0);
    }

    #[test]
    fn test_md014_indented_dollar_signs() {
        let content = r#"# Indented Dollar Signs

```bash
    $ echo "indented command"
  $ echo "also indented"
$ echo "not indented"
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 3);
    }

    #[test]
    fn test_md014_edge_cases() {
        // Each $ line is followed by another $ line, which counts as another command, not output
        // So all prompts should be flagged except the very last one before $$ and $$$multiple
        let content = r#"# Edge Cases

```bash
$
$
$echo_no_space
$ echo "with space"
$$
$$$multiple
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        // Should flag: first $, second $, $echo_no_space
        // "$ echo with space" is followed by $$ which is not a command prompt, so it has "output"
        // Should not flag: $$, $$$multiple (these are less likely to be prompts)
        assert_eq!(violations.len(), 3);
    }

    #[test]
    fn test_md014_commands_with_output_not_flagged() {
        // Issue #272: Commands that have output following should NOT be flagged
        // The dollar sign helps distinguish input from output in these cases
        let content = r#"# Commands With Output

```bash
$ ls
file1.txt
file2.txt
$ cat file1.txt
Hello world
$ echo "done"
```

This is correct - the output after each command makes the $ useful.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        // Only the last command "$ echo" should be flagged - the others have output
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("echo"));
    }

    #[test]
    fn test_md014_commands_without_output_flagged() {
        // Commands without output should still be flagged
        let content = r#"# Commands Without Output

```bash
$ ls
$ cat file.txt
$ echo "done"
```

All these commands have no output, so $ is pointless.
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        // All 3 commands should be flagged - none have output
        assert_eq!(violations.len(), 3);
    }

    #[test]
    fn test_shell_language_detection() {
        assert!(is_shell_language("bash"));
        assert!(is_shell_language("sh"));
        assert!(is_shell_language("shell"));
        assert!(is_shell_language("console"));
        assert!(is_shell_language("bash,no_run"));
        assert!(is_shell_language("sh copy"));

        assert!(!is_shell_language("rust"));
        assert!(!is_shell_language("python"));
        assert!(!is_shell_language("javascript"));
        assert!(!is_shell_language(""));
    }

    #[test]
    fn test_command_prompt_dollar_detection() {
        assert!(is_command_prompt_dollar("$ echo hello"));
        assert!(is_command_prompt_dollar("$"));
        assert!(is_command_prompt_dollar("$ "));
        assert!(is_command_prompt_dollar("$command"));

        assert!(!is_command_prompt_dollar("$VAR"));
        assert!(!is_command_prompt_dollar("$HOME"));
        assert!(!is_command_prompt_dollar("$(command)"));
        assert!(!is_command_prompt_dollar("${var}"));
        assert!(!is_command_prompt_dollar("$((math))"));
        assert!(!is_command_prompt_dollar("$_PRIVATE"));
    }

    #[test]
    fn test_md014_fix_dollar_prompt() {
        let content = r#"# Commands with dollar prompts

```bash
$ echo "hello"
$ ls -la
$ cd /home
```
"#;
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let rule = MD014;
        let violations = rule.check(&document).unwrap();

        assert_eq!(violations.len(), 3);

        // Check fixes
        for violation in &violations {
            assert!(violation.fix.is_some());
            let fix = violation.fix.as_ref().unwrap();
            assert_eq!(fix.description, "Remove dollar sign prompt from command");
        }
    }

    fn fix_all(content: &str) -> String {
        let document = Document::new(content.to_string(), PathBuf::from("test.md")).unwrap();
        let violations = MD014.check(&document).unwrap();
        let (fixed, unfixed) =
            mdbook_lint_core::LintEngine::new().apply_fixes(content, &violations);
        assert!(unfixed.is_empty(), "unfixed: {unfixed:?}");
        fixed
    }

    #[test]
    fn test_md014_fixes_every_prompt_in_one_block() {
        let content = "# T\n\n```bash\n$ ls\n$  pwd\n$cd /tmp\n```\n";
        assert_eq!(fix_all(content), "# T\n\n```bash\nls\npwd\ncd /tmp\n```\n");
    }

    #[test]
    fn test_md014_fix_keeps_list_indentation() {
        let content = "# T\n\n- Step:\n\n  ```bash\n  $ ls\n  $ pwd\n  ```\n";
        assert_eq!(
            fix_all(content),
            "# T\n\n- Step:\n\n  ```bash\n  ls\n  pwd\n  ```\n"
        );
    }

    #[test]
    fn test_md014_fix_keeps_blockquote_prefix() {
        let content = "# T\n\n> ```sh\n> $ ls\n> ```\n";
        assert_eq!(fix_all(content), "# T\n\n> ```sh\n> ls\n> ```\n");
    }

    #[test]
    fn test_md014_fix_keeps_indentation_inside_block() {
        let content = "# T\n\n```bash\n  $ ls\n```\n";
        assert_eq!(fix_all(content), "# T\n\n```bash\n  ls\n```\n");
    }

    #[test]
    fn test_md014_fix_with_crlf() {
        let content = "# T\r\n\r\n```bash\r\n$ ls\r\n$ pwd\r\n```\r\n";
        assert_eq!(
            fix_all(content),
            "# T\r\n\r\n```bash\r\nls\r\npwd\r\n```\r\n"
        );
    }

    #[test]
    fn test_md014_can_fix() {
        let rule = MD014;
        assert!(mdbook_lint_core::AstRule::can_fix(&rule));
    }

    /// Lints `body` plain and behind four lines of YAML frontmatter, asserting
    /// every violation, and every Fix range, moves down by exactly the
    /// frontmatter height (#500).
    #[test]
    fn test_md014_frontmatter_offset() {
        use mdbook_lint_core::Document;
        use mdbook_lint_core::rule::Rule;
        use std::path::PathBuf;

        let frontmatter = "---\ntitle: Test\n---\n\n";
        let offset = frontmatter.matches('\n').count();
        let lint = |content: String| {
            let document = Document::new(content, PathBuf::from("test.md")).unwrap();
            MD014.check(&document).unwrap()
        };

        let body = "# T\n\n```bash\n$ ls\n```\n";
        let plain = lint(body.to_string());
        let with_frontmatter = lint(format!("{frontmatter}{body}"));

        assert_eq!(plain.len(), 1, "plain body: {plain:?}");
        assert_eq!(plain.len(), with_frontmatter.len());
        for (p, f) in plain.iter().zip(&with_frontmatter) {
            assert_eq!(f.line, p.line + offset, "violation line not offset");
            match (&p.fix, &f.fix) {
                (Some(p_fix), Some(f_fix)) => {
                    assert_eq!(
                        f_fix.start.line,
                        p_fix.start.line + offset,
                        "fix start not offset"
                    );
                    assert_eq!(
                        f_fix.end.line,
                        p_fix.end.line + offset,
                        "fix end not offset"
                    );
                    assert_eq!(f_fix.replacement, p_fix.replacement);
                }
                (None, None) => {}
                _ => panic!("fix presence differs with frontmatter"),
            }
        }
    }
}
