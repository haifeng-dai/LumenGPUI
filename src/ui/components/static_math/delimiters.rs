use std::ops::Range;

/// Short ASCII placeholder used only when two consecutive inline math formulas would otherwise
/// merge into a single `$$` token in `markdown-rs`. Identity is tracked strictly by exact
/// normalized byte range inside `NormalizedMarkdown`, never by string content.
const INLINE_MARKER_TEXT: &str = "`LMM`";

/// Records a rewritten byte interval between the normalized text and the original input.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RewriteSpan {
    norm: Range<usize>,
    orig: Range<usize>,
}

/// Records a temporary `InlineCode` marker emitted to separate adjacent inline math formulas.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InlineMarker {
    norm: Range<usize>,
    orig: Range<usize>,
    body: Range<usize>,
}

/// Result of static delimiter normalization together with a UTF-8 byte-range mapping back to the
/// original Markdown source and exact records for any temporary inline-math separation markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedMarkdown {
    pub text: String,
    pub version: u64,
    rewrites: Vec<RewriteSpan>,
    inline_markers: Vec<InlineMarker>,
}

impl NormalizedMarkdown {
    /// Normalize static Markdown math delimiters in a single pass over original byte ranges.
    pub fn normalize(input: &str, version: u64) -> Self {
        Self::normalize_inner(input, version, false)
    }

    pub fn streaming(input: &str, version: u64) -> Self {
        Self::normalize_inner(input, version, true)
    }

    fn normalize_inner(input: &str, version: u64, streaming: bool) -> Self {
        let mut emitter = Emitter::new(input, streaming);
        let lines = split_lines(input);
        let mut fence: Option<(u8, usize)> = None;
        let mut pending_block: Option<PendingBlock> = None;
        let mut prose_start: Option<usize> = None;
        let mut line_idx = 0usize;

        while line_idx < lines.len() {
            let line = lines[line_idx];
            let line_bytes = &input.as_bytes()[line.start..line.content_end];
            let trim_start = leading_ws_len(line_bytes);
            let trim_end = trailing_ws_len(line_bytes);
            let content_start = line.start + trim_start;
            let content_end = (line.content_end - trim_end).max(content_start);
            let trimmed = &input[content_start..content_end];
            let is_blank = content_start >= content_end;

            // Inside a fenced code block: emit verbatim until matching closing fence.
            if let Some((fc, fn_len)) = fence {
                if !is_blank
                    && trimmed.len() >= fn_len
                    && trimmed.as_bytes().iter().all(|&b| b == fc)
                {
                    fence = None;
                }
                emitter.emit_literal(line.start..line.end);
                line_idx += 1;
                continue;
            }

            let is_fence_open = !is_blank && detect_fence_open(trimmed).is_some();

            // Active multi-line display block candidate.
            if let Some(cand) = pending_block.take() {
                if is_blank {
                    // Blank line abandons an unclosed block candidate: escape only the opener,
                    // then re-scan the remaining candidate text as normal prose.
                    abandon_block(&mut emitter, input, &cand);
                    emitter.emit_literal(line.start..line.end);
                    line_idx += 1;
                    continue;
                }
                if is_fence_open {
                    abandon_block(&mut emitter, input, &cand);
                    fence = detect_fence_open(trimmed);
                    emitter.emit_literal(line.start..line.end);
                    line_idx += 1;
                    continue;
                }
                // Check if this line is a self-contained single-line block (prefer the new block).
                if let Some(single) =
                    parse_single_line_block(input, line, content_start, content_end)
                {
                    abandon_block(&mut emitter, input, &cand);
                    emit_block_formula(
                        &mut emitter,
                        line.start..line.content_end,
                        cand_indent_range(line.start, content_start),
                        single.body_range,
                        line.content_end..line.end,
                    );
                    line_idx += 1;
                    continue;
                }
                // Check if this line closes the active candidate block.
                if let Some(close_pos) = find_block_close(trimmed, cand.close_delim) {
                    let close_abs = content_start + close_pos;
                    if close_abs + cand.close_delim.len() == content_end {
                        let body_start = trim_leading_ws(input, cand.body_start..close_abs);
                        let body_end = trim_trailing_ws(input, body_start..close_abs);
                        emit_block_formula(
                            &mut emitter,
                            cand.line_start..line.content_end,
                            cand.indent_range,
                            body_start..body_end,
                            line.content_end..line.end,
                        );
                        line_idx += 1;
                        continue;
                    }
                }
                // Check if this line starts a different explicit block opener.
                if let Some(new_open) = parse_block_opener(input, line, content_start, content_end)
                {
                    abandon_block(&mut emitter, input, &cand);
                    pending_block = Some(new_open);
                    line_idx += 1;
                    continue;
                }
                let mut cand = cand;
                cand.next_scan_end = line.end;
                pending_block = Some(cand);
                line_idx += 1;
                continue;
            }

            // Fence opening outside any candidate block.
            if is_fence_open {
                flush_prose(&mut emitter, input, &mut prose_start, line.start);
                fence = detect_fence_open(trimmed);
                emitter.emit_literal(line.start..line.end);
                line_idx += 1;
                continue;
            }

            // Indented code line (4 spaces or leading tab).
            let is_indented_code =
                !is_blank && (line_bytes.starts_with(b"    ") || line_bytes.starts_with(b"\t"));
            if is_indented_code {
                flush_prose(&mut emitter, input, &mut prose_start, line.start);
                emitter.emit_literal(line.start..line.end);
                line_idx += 1;
                continue;
            }

            // Single-line complete display block: `$$...$$` or `\[...\]`.
            if !is_blank
                && let Some(single) =
                    parse_single_line_block(input, line, content_start, content_end)
            {
                flush_prose(&mut emitter, input, &mut prose_start, line.start);
                emit_block_formula(
                    &mut emitter,
                    line.start..line.content_end,
                    cand_indent_range(line.start, content_start),
                    single.body_range,
                    line.content_end..line.end,
                );
                line_idx += 1;
                continue;
            }

            // Multi-line display block opener.
            if !is_blank
                && let Some(cand) = parse_block_opener(input, line, content_start, content_end)
            {
                flush_prose(&mut emitter, input, &mut prose_start, line.start);
                let mut cand = cand;
                cand.next_scan_end = line.end;
                pending_block = Some(cand);
                line_idx += 1;
                continue;
            }

            // Normal prose line (keep blank lines as prose segment flush boundaries so multi-line
            // inline code spans within a paragraph stay intact without crossing paragraphs).
            if is_blank {
                flush_prose(&mut emitter, input, &mut prose_start, line.start);
                emitter.emit_literal(line.start..line.end);
            } else if prose_start.is_none() {
                prose_start = Some(line.start);
            }
            line_idx += 1;
        }

        if let Some(cand) = pending_block.take() {
            abandon_block(&mut emitter, input, &cand);
        }
        flush_prose(&mut emitter, input, &mut prose_start, input.len());

        NormalizedMarkdown {
            text: emitter.out,
            version,
            rewrites: emitter.rewrites,
            inline_markers: emitter.inline_markers,
        }
    }

    /// Map a UTF-8 byte range in `self.text` back to the corresponding byte range in the original
    /// input. Returns `None` if the range is out of bounds.
    pub fn original_range(&self, norm_range: Range<usize>) -> Option<Range<usize>> {
        if norm_range.start > norm_range.end || norm_range.end > self.text.len() {
            return None;
        }
        if let Some(marker) = self.inline_markers.iter().find(|m| m.norm == norm_range) {
            return Some(marker.orig.clone());
        }
        let orig_start = self.map_boundary_start(norm_range.start);
        let orig_end = self.map_boundary_end(norm_range.end);
        (orig_start <= orig_end).then_some(orig_start..orig_end)
    }

    /// Recover the exact original slice corresponding to `norm_range`.
    pub fn original_slice<'a>(
        &self,
        original_input: &'a str,
        norm_range: Range<usize>,
    ) -> Option<&'a str> {
        let range = self.original_range(norm_range)?;
        original_input.get(range)
    }

    /// Look up whether `norm_range` matches a temporary `InlineCode` marker emitted for adjacent
    /// inline formulas. Returns `(orig_delimited_range, orig_body_range)` only on exact range hit.
    pub fn marker_at(&self, norm_range: Range<usize>) -> Option<(Range<usize>, Range<usize>)> {
        let marker = self.inline_markers.iter().find(|m| m.norm == norm_range)?;
        Some((marker.orig.clone(), marker.body.clone()))
    }

    /// Return `true` only when `next` is a strictly prefix-compatible append relative to `self`:
    /// both original and normalized texts extend by appending, and every rewrite / inline-marker
    /// record covering the old normalized range is unchanged with no new record crossing into it.
    pub fn is_compatible_append(&self, prev_orig: &str, next_orig: &str, next: &Self) -> bool {
        if !next_orig.starts_with(prev_orig) || !next.text.starts_with(&self.text) {
            return false;
        }
        let old_len = self.text.len();

        let old_rw_len = self.rewrites.len();
        if next.rewrites.len() < old_rw_len || next.rewrites[..old_rw_len] != self.rewrites[..] {
            return false;
        }
        if let Some(first_new) = next.rewrites.get(old_rw_len)
            && first_new.norm.start < old_len
        {
            return false;
        }

        let old_mk_len = self.inline_markers.len();
        if next.inline_markers.len() < old_mk_len
            || next.inline_markers[..old_mk_len] != self.inline_markers[..]
        {
            return false;
        }
        if let Some(first_new) = next.inline_markers.get(old_mk_len)
            && first_new.norm.start < old_len
        {
            return false;
        }

        true
    }

    fn map_boundary_start(&self, pos: usize) -> usize {
        let mut delta: isize = 0;
        for rw in &self.rewrites {
            if pos < rw.norm.start {
                break;
            }
            if pos < rw.norm.end {
                return rw.orig.start;
            }
            delta += (rw.orig.len() as isize) - (rw.norm.len() as isize);
        }
        (pos as isize + delta).max(0) as usize
    }

    fn map_boundary_end(&self, pos: usize) -> usize {
        let mut delta: isize = 0;
        for rw in &self.rewrites {
            if pos <= rw.norm.start {
                break;
            }
            if pos <= rw.norm.end {
                return rw.orig.end;
            }
            delta += (rw.orig.len() as isize) - (rw.norm.len() as isize);
        }
        (pos as isize + delta).max(0) as usize
    }
}

struct Emitter<'a> {
    input: &'a str,
    streaming: bool,
    out: String,
    rewrites: Vec<RewriteSpan>,
    inline_markers: Vec<InlineMarker>,
}

impl<'a> Emitter<'a> {
    fn new(input: &'a str, streaming: bool) -> Self {
        Self {
            input,
            streaming,
            out: String::with_capacity(input.len()),
            rewrites: Vec::new(),
            inline_markers: Vec::new(),
        }
    }

    fn emit_literal(&mut self, range: Range<usize>) {
        if range.start < range.end {
            self.out.push_str(&self.input[range]);
        }
    }

    fn emit_rewrite(&mut self, orig_range: Range<usize>, replacement: &str) {
        let norm_start = self.out.len();
        self.out.push_str(replacement);
        let norm_end = self.out.len();
        if self.input[orig_range.clone()] != *replacement {
            self.rewrites.push(RewriteSpan {
                norm: norm_start..norm_end,
                orig: orig_range,
            });
        }
    }

    fn emit_inline_math(&mut self, orig_range: Range<usize>, body_range: Range<usize>) {
        let body = &self.input[body_range];
        let norm_start = self.out.len();
        self.out.push('$');
        self.out.push_str(body);
        self.out.push('$');
        let norm_end = self.out.len();
        if self.input[orig_range.clone()] != self.out[norm_start..norm_end] {
            self.rewrites.push(RewriteSpan {
                norm: norm_start..norm_end,
                orig: orig_range,
            });
        }
    }

    fn emit_inline_marker(&mut self, orig_range: Range<usize>, body_range: Range<usize>) {
        let norm_start = self.out.len();
        self.out.push_str(INLINE_MARKER_TEXT);
        let norm_end = self.out.len();
        self.rewrites.push(RewriteSpan {
            norm: norm_start..norm_end,
            orig: orig_range.clone(),
        });
        self.inline_markers.push(InlineMarker {
            norm: norm_start..norm_end,
            orig: orig_range,
            body: body_range,
        });
    }
}

#[derive(Clone, Copy)]
struct LineSpan {
    start: usize,
    content_end: usize,
    end: usize,
}

fn split_lines(input: &str) -> Vec<LineSpan> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let content_end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            lines.push(LineSpan {
                start,
                content_end,
                end: i + 1,
            });
            start = i + 1;
        }
        i += 1;
    }
    if start < bytes.len() {
        lines.push(LineSpan {
            start,
            content_end: bytes.len(),
            end: bytes.len(),
        });
    }
    lines
}

struct SingleLineBlock {
    body_range: Range<usize>,
}

struct PendingBlock {
    line_start: usize,
    indent_range: Range<usize>,
    open_delim: &'static str,
    close_delim: &'static str,
    opener_range: Range<usize>,
    body_start: usize,
    // Byte end of the line where this opener was seen (so abandonment preserves the remainder).
    first_line_end: usize,
    // Byte start of the next line after the opener (used to track abandoned body lines).
    next_scan_end: usize,
}

fn cand_indent_range(line_start: usize, content_start: usize) -> Range<usize> {
    line_start..content_start
}

fn detect_fence_open(trimmed: &str) -> Option<(u8, usize)> {
    let b = trimmed.as_bytes();
    let ch = *b.first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let count = b.iter().take_while(|&&v| v == ch).count();
    (count >= 3).then_some((ch, count))
}

fn parse_single_line_block(
    input: &str,
    _line: LineSpan,
    content_start: usize,
    content_end: usize,
) -> Option<SingleLineBlock> {
    let trimmed = &input[content_start..content_end];
    for (open, close) in [("$$", "$$"), (r"\[", r"\]")] {
        if let Some(after_open) = trimmed.strip_prefix(open) {
            // Check for an unescaped closing delimiter at the very end of the trimmed line.
            if after_open.len() >= close.len() && after_open.ends_with(close) {
                let close_rel = after_open.len() - close.len();
                let close_abs = content_start + open.len() + close_rel;
                if is_escaped_backslash(input.as_bytes(), close_abs) {
                    return None;
                }
                // Reject lines containing another unescaped closing delimiter in the middle
                // (e.g. `$$a$$ and $$b$$`), letting inline scanning handle them.
                let inner = &after_open[..close_rel];
                if find_unescaped(inner, close).is_some() {
                    return None;
                }
                let body_start = trim_leading_ws(input, (content_start + open.len())..close_abs);
                let body_end = trim_trailing_ws(input, body_start..close_abs);
                return Some(SingleLineBlock {
                    body_range: body_start..body_end,
                });
            }
        }
    }
    None
}

fn parse_block_opener(
    input: &str,
    line: LineSpan,
    content_start: usize,
    content_end: usize,
) -> Option<PendingBlock> {
    let trimmed = &input[content_start..content_end];
    for (open, close) in [("$$", "$$"), (r"\[", r"\]")] {
        if let Some(after_open) = trimmed.strip_prefix(open) {
            // If the line already contains a closing delimiter in the middle, don't treat as block open.
            if find_unescaped(after_open, close).is_some() {
                return None;
            }
            return Some(PendingBlock {
                line_start: line.start,
                indent_range: cand_indent_range(line.start, content_start),
                open_delim: open,
                close_delim: close,
                opener_range: content_start..(content_start + open.len()),
                body_start: content_start + open.len(),
                first_line_end: line.end,
                next_scan_end: line.end,
            });
        }
    }
    None
}

fn find_block_close(trimmed: &str, close_delim: &str) -> Option<usize> {
    let bytes = trimmed.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = trimmed[from..].find(close_delim) {
        let pos = from + rel;
        if !is_escaped_backslash(bytes, pos) {
            return Some(pos);
        }
        from = pos + close_delim.len();
    }
    None
}

fn find_unescaped(text: &str, needle: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = text[from..].find(needle) {
        let pos = from + rel;
        if !is_escaped_backslash(bytes, pos) {
            return Some(pos);
        }
        from = pos + needle.len();
    }
    None
}

fn emit_block_formula(
    emitter: &mut Emitter<'_>,
    orig_range: Range<usize>,
    indent_range: Range<usize>,
    body_range: Range<usize>,
    trailing_nl_range: Range<usize>,
) {
    let indent = &emitter.input[indent_range];
    let body = &emitter.input[body_range];
    let replacement = format!("{indent}$$\n{indent}{body}\n{indent}$$");
    emitter.emit_rewrite(orig_range, &replacement);
    emitter.emit_literal(trailing_nl_range);
}

fn abandon_block(emitter: &mut Emitter<'_>, input: &str, cand: &PendingBlock) {
    emitter.emit_literal(cand.line_start..cand.opener_range.start);
    let escaped = if cand.open_delim == "$$" {
        r"\$\$"
    } else {
        r"\\["
    };
    emitter.emit_rewrite(cand.opener_range.clone(), escaped);
    let tail_start = cand.opener_range.end;
    let tail_end = cand.first_line_end.max(cand.next_scan_end);
    if tail_start < tail_end {
        scan_inline_segment(emitter, input, tail_start..tail_end);
    }
}

fn flush_prose(
    emitter: &mut Emitter<'_>,
    input: &str,
    prose_start: &mut Option<usize>,
    end: usize,
) {
    if let Some(start) = prose_start.take()
        && start < end
    {
        scan_inline_segment(emitter, input, start..end);
    }
}

/// Scan a contiguous prose segment (outside fenced/indented code and display blocks).
/// Protects multi-backtick inline code spans (including cross-line spans), escapes currency `$`,
/// restores unclosed `\(` literally, and separates adjacent inline formulas with temporary
/// `InlineCode` markers.
fn scan_inline_segment(emitter: &mut Emitter<'_>, input: &str, range: Range<usize>) {
    let bytes = input.as_bytes();
    let mut i = range.start;
    let end = range.end;
    let mut lit_start = i;
    // Track whether the immediately preceding emitted token was an un-markered `$...$` inline math.
    let mut prev_was_dollar_math = false;
    let mut prev_was_code_end = false;

    while i < end {
        let b = bytes[i];

        // Line break resets adjacency tracking (inline math never crosses line boundaries here).
        if b == b'\n' || b == b'\r' {
            prev_was_dollar_math = false;
            prev_was_code_end = false;
            i += 1;
            continue;
        }

        // Real inline code span: match exact backtick run length (may cross lines within `range`).
        if b == b'`' && !is_escaped_backslash(bytes, i) {
            let tick_start = i;
            while i < end && bytes[i] == b'`' {
                i += 1;
            }
            let tick_len = i - tick_start;
            if let Some(close_end) = find_matching_backticks(bytes, i, end, tick_len) {
                emitter.emit_literal(lit_start..close_end);
                i = close_end;
                lit_start = i;
                prev_was_dollar_math = false;
                prev_was_code_end = true;
            } else if emitter.streaming && end == input.len() {
                // Keep an unfinished code span literal until its matching delimiter
                // arrives. Escape only the display snapshot, never the raw reply.
                emitter.emit_literal(lit_start..i);
                lit_start = i;
                for (offset, ch) in input[i..end].char_indices() {
                    if matches!(ch, '$' | '\\') {
                        let pos = i + offset;
                        emitter.emit_literal(lit_start..pos);
                        emitter.emit_rewrite(pos..pos + 1, if ch == '$' { r"\$" } else { r"\\" });
                        lit_start = pos + 1;
                    }
                }
                emitter.emit_literal(lit_start..end);
                return;
            } else {
                prev_was_dollar_math = false;
                prev_was_code_end = false;
            }
            continue;
        }

        // Backslash-prefixed constructs.
        if b == b'\\' && i + 1 < end && !is_escaped_backslash(bytes, i) {
            let next = bytes[i + 1];
            // Already-escaped dollar `\$` or backslash `\\`: emit verbatim.
            if next == b'$' || next == b'\\' {
                prev_was_dollar_math = false;
                prev_was_code_end = false;
                i += 2;
                continue;
            }
            // Inline TeX `\(...\)`.
            if next == b'(' {
                let line_end = find_line_end(bytes, i + 2, end);
                let close_rel_opt = find_unescaped(&input[i + 2..line_end], r"\)");
                let has_nested_open = close_rel_opt
                    .is_some_and(|rel| find_unescaped(&input[i + 2..i + 2 + rel], r"\(").is_some());
                if let Some(close_rel) = close_rel_opt
                    && !has_nested_open
                {
                    let body_start = i + 2;
                    let body_end = body_start + close_rel;
                    let orig_end = body_end + 2;
                    emitter.emit_literal(lit_start..i);
                    let use_marker = !prev_was_code_end
                        && should_mark_inline(input, orig_end, line_end, prev_was_dollar_math);
                    if use_marker {
                        emitter.emit_inline_marker(i..orig_end, body_start..body_end);
                        prev_was_dollar_math = false;
                        prev_was_code_end = true;
                    } else if prev_was_dollar_math {
                        // Code on both sides leaves no safe marker. Preserve the second
                        // formula literally instead of merging it with the first one.
                        let escaped = input[i..orig_end].replace('\\', r"\\").replace('$', r"\$");
                        emitter.emit_rewrite(i..orig_end, &escaped);
                        prev_was_dollar_math = false;
                        prev_was_code_end = false;
                    } else {
                        emitter.emit_inline_math(i..orig_end, body_start..body_end);
                        prev_was_dollar_math = true;
                        prev_was_code_end = false;
                    }
                    i = orig_end;
                    lit_start = i;
                    continue;
                } else {
                    // Unclosed `\(`: escape the backslash so Markdown renders `\(` visibly.
                    emitter.emit_literal(lit_start..i);
                    emitter.emit_rewrite(i..i + 2, r"\\(");
                    i += 2;
                    lit_start = i;
                    prev_was_dollar_math = false;
                    prev_was_code_end = false;
                    continue;
                }
            }
        }

        // Single-dollar inline math or currency literal.
        if b == b'$' && !is_escaped_backslash(bytes, i) {
            let line_end = find_line_end(bytes, i + 1, end);

            // Check if this dollar opens a currency literal (e.g. `$5`, `$1,299.00`, `$5到$10`)
            // rather than a math formula (`$5$`, `$5+10$`, `$5 + 10$`, `$x$`).
            if is_currency_dollar(input, i, line_end) {
                emitter.emit_literal(lit_start..i);
                emitter.emit_rewrite(i..i + 1, r"\$");
                i += 1;
                lit_start = i;
                prev_was_dollar_math = false;
                prev_was_code_end = false;
                continue;
            }

            // A valid inline `$...$` requires a non-whitespace byte right after the opening `$`
            // and a non-whitespace byte right before the closing `$` on the same line.
            if i + 1 < line_end && !bytes[i + 1].is_ascii_whitespace() {
                if let Some(close_pos) = find_inline_dollar_close(bytes, i + 1, line_end) {
                    let body_start = i + 1;
                    let body_end = close_pos;
                    let orig_end = close_pos + 1;
                    let use_marker = !prev_was_code_end
                        && should_mark_inline(input, orig_end, line_end, prev_was_dollar_math);

                    emitter.emit_literal(lit_start..i);
                    if use_marker {
                        emitter.emit_inline_marker(i..orig_end, body_start..body_end);
                        prev_was_dollar_math = false;
                        prev_was_code_end = true;
                    } else if prev_was_dollar_math {
                        // Code on both sides leaves no safe marker. Preserve the second
                        // formula literally instead of merging it with the first one.
                        let escaped = input[i..orig_end].replace('\\', r"\\").replace('$', r"\$");
                        emitter.emit_rewrite(i..orig_end, &escaped);
                        prev_was_dollar_math = false;
                        prev_was_code_end = false;
                    } else {
                        emitter.emit_inline_math(i..orig_end, body_start..body_end);
                        prev_was_dollar_math = true;
                        prev_was_code_end = false;
                    }
                    i = orig_end;
                    lit_start = i;
                    continue;
                }
            }

            // Lone or invalid `$`: emit escaped so markdown-rs cannot steal a subsequent opener.
            emitter.emit_literal(lit_start..i);
            emitter.emit_rewrite(i..i + 1, r"\$");
            i += 1;
            lit_start = i;
            prev_was_dollar_math = false;
            prev_was_code_end = false;
            continue;
        }

        // Advance one UTF-8 scalar value.
        let ch = input[i..end].chars().next().unwrap();
        i += ch.len_utf8();
        prev_was_dollar_math = false;
        prev_was_code_end = false;
    }

    emitter.emit_literal(lit_start..end);
}

/// Detect whether a `$` at `dollar_pos` introduces a currency literal rather than a math formula.
///
/// Examples treated as currency:
/// - `$5` (no closing `$`)
/// - `$5 和 $10`
/// - `$5到$10`
/// - `$1,299.00`
/// - `$5，公式 $x$`
///
/// Examples kept as math:
/// - `$5$`
/// - `$5+10$`
/// - `$5 + 10$`
/// - `$x$`
fn is_currency_dollar(input: &str, dollar_pos: usize, line_end: usize) -> bool {
    let bytes = input.as_bytes();
    let start = dollar_pos + 1;
    if start >= line_end || !bytes[start].is_ascii_digit() {
        return false;
    }

    // Consume number literal: digits with optional `,` / `.` separators inside digits.
    let mut j = start;
    while j < line_end {
        let c = bytes[j];
        if c.is_ascii_digit() {
            j += 1;
        } else if (c == b',' || c == b'.') && j + 1 < line_end && bytes[j + 1].is_ascii_digit() {
            j += 1;
        } else {
            break;
        }
    }

    // Immediate closing `$` means a numeric formula like `$5$` or `$12.5$`.
    if j < line_end && bytes[j] == b'$' {
        return false;
    }

    // A closed numeric expression can begin with implicit multiplication, a TeX
    // command or a comparison. Keep prose between amounts literal.
    let Some(close) = find_inline_dollar_close(bytes, j, line_end) else {
        return true;
    };
    let suffix = input[j..close].trim_start();
    let Some(first) = suffix.chars().next() else {
        return true;
    };
    if first.is_ascii_alphabetic()
        && (!bytes[j].is_ascii_whitespace()
            || suffix.len() == 1
            || suffix[1..]
                .trim_start()
                .starts_with(['+', '-', '*', '/', '=', '^', '_', '<', '>']))
    {
        return false;
    }
    !r"+-*/=^_()[]{}<>!|\×÷≤≥≠±·".contains(first) && !matches!(first, 'α'..='ω' | 'Α'..='Ω')
}

fn find_inline_dollar_close(bytes: &[u8], mut i: usize, line_end: usize) -> Option<usize> {
    while i < line_end {
        if bytes[i] == b'`' && !is_escaped_backslash(bytes, i) {
            return None;
        }
        if bytes[i] == b'$' && !is_escaped_backslash(bytes, i) {
            if i > 0 && !bytes[i - 1].is_ascii_whitespace() {
                return Some(i);
            }
            // Whitespace before `$`: not a valid close; stop so caller treats opener as literal.
            return None;
        }
        i += 1;
    }
    None
}

fn find_line_end(bytes: &[u8], mut i: usize, end: usize) -> usize {
    while i < end && bytes[i] != b'\n' && bytes[i] != b'\r' {
        i += 1;
    }
    i
}

// For a pair followed by real code, mark the first formula instead of the
// second so the marker's closing backtick cannot merge with the code opener.
fn should_mark_inline(input: &str, pos: usize, end: usize, after_math: bool) -> bool {
    let tail = &input[pos..end];
    if after_math {
        return !tail.starts_with('`');
    }
    let next_end = if let Some(body) = tail.strip_prefix(r"\(") {
        find_unescaped(body, r"\)").map(|i| pos + i + 4)
    } else if tail.starts_with('$') {
        find_inline_dollar_close(input.as_bytes(), pos + 1, end).map(|i| i + 1)
    } else {
        None
    };
    next_end.is_some_and(|i| input.as_bytes().get(i) == Some(&b'`'))
}

fn find_matching_backticks(
    bytes: &[u8],
    mut i: usize,
    end: usize,
    target_len: usize,
) -> Option<usize> {
    while i < end {
        if bytes[i] == b'`' {
            let run_start = i;
            while i < end && bytes[i] == b'`' {
                i += 1;
            }
            if i - run_start == target_len {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

fn is_escaped_backslash(bytes: &[u8], pos: usize) -> bool {
    let mut backslashes = 0usize;
    let mut j = pos;
    while j > 0 && bytes[j - 1] == b'\\' {
        backslashes += 1;
        j -= 1;
    }
    backslashes % 2 == 1
}

fn leading_ws_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count()
}

fn trailing_ws_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .rev()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count()
}

fn trim_leading_ws(input: &str, range: Range<usize>) -> usize {
    let bytes = input.as_bytes();
    let mut i = range.start;
    while i < range.end && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn trim_trailing_ws(input: &str, range: Range<usize>) -> usize {
    let bytes = input.as_bytes();
    let mut i = range.end;
    while i > range.start && bytes[i - 1].is_ascii_whitespace() {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_currency_amounts_and_keeps_real_math() {
        let n1 = NormalizedMarkdown::normalize("价格 $5 和 $10", 1);
        assert_eq!(n1.text, r"价格 \$5 和 \$10");

        let n2 = NormalizedMarkdown::normalize("$5到$10", 1);
        assert_eq!(n2.text, r"\$5到\$10");

        let n3 = NormalizedMarkdown::normalize("$1,299.00", 1);
        assert_eq!(n3.text, r"\$1,299.00");

        let input = "价格 $5，公式 $x$";
        let n4 = NormalizedMarkdown::normalize(input, 1);
        assert_eq!(n4.text, r"价格 \$5，公式 $x$");
        let x_pos = n4.text.find("$x$").unwrap();
        assert_eq!(n4.original_slice(input, x_pos..x_pos + 3), Some("$x$"));
    }

    #[test]
    fn keeps_numeric_formulas_unblocked() {
        for sample in ["$5$", "$5+10$", "$5 + 10$"] {
            let norm = NormalizedMarkdown::normalize(sample, 1);
            assert_eq!(norm.text, sample, "numeric formula escaped: {sample}");
        }
    }

    #[test]
    fn escaped_dollar_and_paren_inline() {
        let input = r"\$5 和 \(x\)";
        let norm = NormalizedMarkdown::normalize(input, 1);
        assert_eq!(norm.text, r"\$5 和 $x$");
        let x_pos = norm.text.find("$x$").unwrap();
        assert_eq!(norm.original_slice(input, x_pos..x_pos + 3), Some(r"\(x\)"));
    }

    #[test]
    fn separates_adjacent_inline_formulas_with_markers() {
        let input = r"\(a\)\(b\)\(c\)";
        let norm = NormalizedMarkdown::normalize(input, 1);
        assert_eq!(norm.text, "$a$`LMM`$c$");
        assert_eq!(norm.inline_markers.len(), 1);
        let m = &norm.inline_markers[0];
        assert_eq!(&input[m.orig.clone()], r"\(b\)");
        assert_eq!(&input[m.body.clone()], "b");
        assert_eq!(
            norm.marker_at(m.norm.clone()),
            Some((m.orig.clone(), m.body.clone()))
        );

        let pairs = [
            (r"$a$\(b\)", "$a$`LMM`", r"\(b\)", "b"),
            (r"\(a\)$b$", "$a$`LMM`", "$b$", "b"),
            ("$a$$b$", "$a$`LMM`", "$b$", "b"),
        ];
        for (src, expected, orig_b, body_b) in pairs {
            let n = NormalizedMarkdown::normalize(src, 1);
            assert_eq!(n.text, expected, "input: {src}");
            assert_eq!(n.inline_markers.len(), 1);
            let m = &n.inline_markers[0];
            assert_eq!(&src[m.orig.clone()], orig_b);
            assert_eq!(&src[m.body.clone()], body_b);
        }
    }

    #[test]
    fn recovers_abandoned_block_before_blank_line_and_new_block() {
        let input = "$$x\n\n$$y$$";
        let norm = NormalizedMarkdown::normalize(input, 1);
        assert_eq!(norm.text, "\\$\\$x\n\n$$\ny\n$$");
    }

    #[test]
    fn separates_consecutive_bracket_and_dollar_blocks() {
        let input = "\\[x\\]\n$$y$$";
        let norm = NormalizedMarkdown::normalize(input, 1);
        assert_eq!(norm.text, "$$\nx\n$$\n$$\ny\n$$");
    }

    #[test]
    fn preserves_fenced_multiline_backtick_indented_and_user_marker() {
        let input =
            "```tex\n\\(a\\)\n\\[\nb\n\\]\n```\n\n``line1\n\\(c\\) line2``\n\n    \\(d\\)\n\n`LMM`";
        let norm = NormalizedMarkdown::normalize(input, 1);
        assert_eq!(norm.text, input);
        assert!(norm.inline_markers.is_empty());
    }

    #[test]
    fn preserves_crlf_and_maps_duplicate_formulas() {
        let input = "First $x_i$\r\nSecond \\(x_i\\)\r\nTail \\(unclosed";
        let norm = NormalizedMarkdown::normalize(input, 1);
        assert!(norm.text.contains("\r\n"));
        assert!(norm.text.contains(r"Tail \\(unclosed"));
        let first = norm.text.find("$x_i$").unwrap();
        let second = norm.text.rfind("$x_i$").unwrap();
        assert_eq!(norm.original_slice(input, first..first + 5), Some("$x_i$"));
        assert_eq!(
            norm.original_slice(input, second..second + 5),
            Some(r"\(x_i\)")
        );
    }

    #[test]
    fn unclosed_inline_paren_is_escaped_and_subsequent_math_recovers() {
        let input = r"Bad \(foo and good \(bar\)";
        let norm = NormalizedMarkdown::normalize(input, 1);
        assert_eq!(norm.text, r"Bad \\(foo and good $bar$");
    }

    #[test]
    fn prefix_compatibility_detects_append_vs_rewrite() {
        let s1 = "Hello $x_i$ world";
        let n1 = NormalizedMarkdown::normalize(s1, 1);
        let s2 = "Hello $x_i$ world more text";
        let n2 = NormalizedMarkdown::normalize(s2, 2);
        assert!(n1.is_compatible_append(s1, s2, &n2));

        // Closing an unclosed inline paren rewrites the prior escaped `\\(`.
        let u1 = r"Wait \(x";
        let nu1 = NormalizedMarkdown::normalize(u1, 1);
        let u2 = r"Wait \(x\)";
        let nu2 = NormalizedMarkdown::normalize(u2, 2);
        assert!(!nu1.is_compatible_append(u1, u2, &nu2));

        // Appending a second adjacent formula introduces a marker rewrite touching old range.
        let a1 = "$a$";
        let na1 = NormalizedMarkdown::normalize(a1, 1);
        let a2 = "$a$$b$";
        let na2 = NormalizedMarkdown::normalize(a2, 2);
        assert!(na1.is_compatible_append(a1, a2, &na2));
        // A third formula after the marker stays compatible too because `b` was already markered.
        let a3 = "$a$$b$ tail";
        let na3 = NormalizedMarkdown::normalize(a3, 3);
        assert!(na2.is_compatible_append(a2, a3, &na3));

        // Closing a block formula rewrites the prior escaped `\$\$`.
        let b1 = "$$x";
        let nb1 = NormalizedMarkdown::normalize(b1, 1);
        let b2 = "$$x$$";
        let nb2 = NormalizedMarkdown::normalize(b2, 2);
        assert!(!nb1.is_compatible_append(b1, b2, &nb2));
    }
}
