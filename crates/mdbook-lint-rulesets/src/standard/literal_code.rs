//! Masking of literal code, for rules that search text for link syntax.

/// HTML elements whose content is code or program output rather than prose.
///
/// Markdown inside other inline elements, such as `<span>`, is checked as usual.
const CODE_ELEMENTS: [&str; 6] = ["code", "kbd", "pre", "samp", "tt", "var"];

/// Replace `[` and `]` with spaces inside code spans and [`CODE_ELEMENTS`].
///
/// Every byte keeps its offset, so positions in the result are valid in `content`.
/// Fenced code blocks are returned unchanged.
pub(super) fn mask_brackets(content: &str) -> String {
    let bytes = content.as_bytes();
    let mut masked = bytes.to_vec();
    let mut fence: Option<(u8, usize)> = None;
    let mut block_end = 0;
    let mut pos = 0;

    while pos < bytes.len() {
        if pos == 0 || bytes[pos - 1] == b'\n' {
            let end = line_end(bytes, pos);
            let line = bytes[pos..end].trim_ascii();
            let was_fenced = fence.is_some();
            fence = next_fence(fence, line);
            if was_fenced || fence.is_some() {
                pos = end;
                continue;
            }
        }
        if pos >= block_end {
            block_end = find_block_end(bytes, pos);
        }

        match bytes[pos] {
            b'\\' => pos += 2,
            b'`' => {
                let run = run_length(&bytes[pos..], b'`');
                let start = pos + run;
                pos = match find_backtick_run(&bytes[start..block_end], run) {
                    Some(length) => {
                        blank_brackets(&mut masked[start..start + length]);
                        start + length + run
                    }
                    None => start,
                };
            }
            b'<' if bytes[pos..].starts_with(b"<!--") => {
                let comment = bytes[pos..].windows(3).position(|end| end == b"-->");
                pos += comment.map_or(1, |length| length + 3);
            }
            b'<' => {
                pos = match find_code_element(bytes, pos, block_end) {
                    Some((start, end)) => {
                        blank_brackets(&mut masked[start..end]);
                        end
                    }
                    None => pos + 1,
                };
            }
            _ => pos += 1,
        }
    }

    String::from_utf8(masked).expect("only ASCII brackets are replaced, by ASCII spaces")
}

fn blank_brackets(bytes: &mut [u8]) {
    for byte in bytes {
        if matches!(byte, b'[' | b']') {
            *byte = b' ';
        }
    }
}

/// The offset after the newline that ends the line at `pos`
fn line_end(bytes: &[u8], pos: usize) -> usize {
    bytes[pos..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(bytes.len(), |newline| pos + newline + 1)
}

/// The start of the first blank line after `pos`, which inline content cannot cross
fn find_block_end(bytes: &[u8], pos: usize) -> usize {
    let mut start = line_end(bytes, pos);
    while start < bytes.len() {
        let end = line_end(bytes, start);
        if bytes[start..end].trim_ascii().is_empty() {
            return start;
        }
        start = end;
    }
    bytes.len()
}

fn run_length(bytes: &[u8], marker: u8) -> usize {
    bytes.iter().take_while(|byte| **byte == marker).count()
}

/// The fence that is open after `line`, given the one that was open before it
fn next_fence(open: Option<(u8, usize)>, line: &[u8]) -> Option<(u8, usize)> {
    let Some(&marker) = line.first() else {
        return open;
    };
    let length = run_length(line, marker);
    match open {
        Some((open_marker, open_length)) => {
            let closes = marker == open_marker && length >= open_length && length == line.len();
            if closes { None } else { open }
        }
        None if length < 3 => None,
        None if marker == b'~' => Some((marker, length)),
        // A backtick fence has no backticks after it. A line that does is a code span.
        None if marker == b'`' && !line[length..].contains(&b'`') => Some((marker, length)),
        None => None,
    }
}

/// The offset in `bytes` of a run of exactly `length` backticks
fn find_backtick_run(bytes: &[u8], length: usize) -> Option<usize> {
    let mut pos = 0;
    while pos < bytes.len() {
        let run = run_length(&bytes[pos..], b'`');
        if run == length {
            return Some(pos);
        }
        pos += run.max(1);
    }
    None
}

/// The length of the code span at the start of `text`, or of its backticks if unclosed
pub(super) fn code_span_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let run = run_length(bytes, b'`');
    find_backtick_run(&bytes[run..], run).map_or(run, |length| run + length + run)
}

/// The content range of the code element whose opening tag is at `pos`
fn find_code_element(bytes: &[u8], pos: usize, block_end: usize) -> Option<(usize, usize)> {
    let tag = &bytes[pos + 1..];
    let name = CODE_ELEMENTS.into_iter().find(|name| is_tag(tag, name))?;
    // `<pre>` starts an HTML block, which can contain blank lines.
    let limit = if name == "pre" {
        bytes.len()
    } else {
        block_end
    };
    let start = pos + bytes[pos..limit].iter().position(|byte| *byte == b'>')? + 1;
    let end = (start..limit)
        .find(|end| bytes[*end..].starts_with(b"</") && is_tag(&bytes[end + 2..], name))?;
    Some((start, end))
}

/// Whether `tag`, the text after `<` or `</`, has this element name
fn is_tag(tag: &[u8], name: &str) -> bool {
    tag.get(..name.len())
        .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()))
        && tag
            .get(name.len())
            .is_some_and(|next| matches!(next, b'>' | b'/') || next.is_ascii_whitespace())
}

#[cfg(test)]
mod tests {
    use super::mask_brackets;

    #[test]
    fn masks_code_elements_and_code_spans() {
        assert_eq!(
            mask_brackets("<code>a[0]</code> `b[1]` ``c`[2]`` [d][e]"),
            "<code>a 0 </code> `b 1 ` ``c` 2 `` [d][e]"
        );
        assert_eq!(
            mask_brackets("<CODE class=\"x\">a[0]</CODE>"),
            "<CODE class=\"x\">a 0 </CODE>"
        );
    }

    #[test]
    fn masks_elements_that_wrap_over_lines() {
        assert_eq!(mask_brackets("<code>a\n[0]</code>"), "<code>a\n 0 </code>");
        assert_eq!(
            mask_brackets("<pre>\na[0]\n\nb[1]\n</pre>\n"),
            "<pre>\na 0 \n\nb 1 \n</pre>\n"
        );
    }

    #[test]
    fn keeps_text_outside_literal_code() {
        for content in [
            "<span>[a][b]</span>",
            "<codec>[a][b]</codec>",
            "<code>unclosed [a][b]\n\nnext [c][d]</code>",
            "The `<code>` tag, [a][b], and `</code>`",
            r"\<code>[a][b]</code>",
            "unmatched ` [a][b]",
            "```text\n<code>\n```\n\n[a][b] </code>",
            "```text\na\n\n<code>\n```\n[a][b] </code>",
            "<!-- <code> --> [a][b] <!-- </code> -->",
            "````markdown\n```text\n<code>\n```\n````\n\n[a][b] </code>",
        ] {
            assert_eq!(mask_brackets(content), content);
        }
    }

    #[test]
    fn masks_code_after_a_fence_with_a_blank_line() {
        assert_eq!(
            mask_brackets("```text\na\n\nb\n```\n<code>f(x)[0]</code>\n"),
            "```text\na\n\nb\n```\n<code>f(x) 0 </code>\n"
        );
    }

    #[test]
    fn keeps_offsets_in_multibyte_text() {
        let content = "é <code>ü[0]</code> \\é [a][b]";
        let masked = mask_brackets(content);
        assert_eq!(masked, "é <code>ü 0 </code> \\é [a][b]");
        assert_eq!(masked.len(), content.len());
    }
}
