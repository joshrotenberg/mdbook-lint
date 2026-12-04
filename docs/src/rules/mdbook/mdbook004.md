# MDBOOK004 - No Duplicate Chapter Titles

Chapter titles should be unique across the book.

## Why This Rule Exists

Duplicate chapter titles create confusion in navigation and can cause issues
with mdBook's URL generation. Each chapter should have a distinct, identifiable
title.

## What It Checks

The rule compares the level 1 headings within each file. It does not compare titles
across files or entries in `SUMMARY.md`. Repeated subheadings are covered by
[MD024](../standard/md024.md).

## Examples

### Incorrect

```markdown
# Introduction

The first introduction.

# Introduction

The second introduction.
```

### Correct

```markdown
# Introduction

The first introduction.

# Advanced Introduction

The second introduction.
```

## Configuration

```toml
[MDBOOK004]
case_sensitive = true                  # Case-sensitive comparison (default: true)
ignore_prefixes = ["Chapter", "Part"]  # Prefixes stripped before comparing (default: none)
```

- `case_sensitive`: with the default, "Setup" and "setup" are different titles. Set it
  to `false` to treat them as duplicates.
- `ignore_prefixes`: the first matching prefix is stripped from a title (along with the
  whitespace after it) before comparison, so "Chapter Setup" and "Setup" compare equal.

## When to Disable

- Files that intentionally repeat a level 1 heading

## Rule Details

- **Rule ID**: MDBOOK004
- **Aliases**: no-duplicate-chapter-titles
- **Category**: MdBook
- **Severity**: Error
- **Auto-fix**: No

## Impact

Duplicate titles can cause:

- Confusing navigation sidebar
- Ambiguous URL paths
- Search result confusion
- Poor user experience

## Related Rules

- [MD024](../standard/md024.md) - No duplicate headings
- [MDBOOK003](./mdbook003.md) - SUMMARY.md structure
- [MDBOOK025](./mdbook025.md) - SUMMARY.md heading structure
