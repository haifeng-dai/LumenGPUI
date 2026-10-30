use anyhow::{Result, anyhow, bail};
use biblatex::{Bibliography, RawBibliography, RawChunk};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ops::Range;

const MAX_INPUT_BYTES: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 4096;
const MAX_EXPANDED_BYTES: usize = 4 * 1024 * 1024;
const MAX_FIELD_BYTES: usize = 256 * 1024;
const MAX_NESTING: usize = 32;
const MAX_REFERENCE_DEPTH: usize = 32;

pub(super) struct SafeBibliography {
    pub bibliography: Bibliography,
    pub entries: HashMap<String, EntrySource>,
}

pub(super) struct EntrySource {
    pub kind: String,
    pub expressions: BTreeMap<String, RawExpression>,
    pub macros: BTreeMap<String, String>,
    pub references: BTreeMap<String, String>,
}

pub(super) struct RawExpression {
    pub name: String,
    pub expression: String,
    pub dependencies: Vec<String>,
}

type Graph = HashMap<String, (usize, Vec<String>)>;

struct TopLevelSpans {
    parentheses: Vec<(usize, usize)>,
    comments: Vec<Range<usize>>,
}

pub(super) fn parse(source: &str) -> Result<SafeBibliography> {
    if source.len() > MAX_INPUT_BYTES {
        bail!("BibTeX input exceeds the 1 MiB safety limit");
    }
    let TopLevelSpans {
        parentheses,
        comments,
    } = validate_top_level(source)?;
    let mut parsed_source = source.as_bytes().to_vec();
    for range in comments {
        for byte in &mut parsed_source[range] {
            if *byte != b'\n' && *byte != b'\r' {
                *byte = b' ';
            }
        }
    }
    for (open, close) in parentheses {
        parsed_source[open] = b'{';
        parsed_source[close] = b'}';
    }
    let parsed_source = String::from_utf8(parsed_source)?;

    let raw = RawBibliography::parse(&parsed_source).map_err(|error| {
        anyhow!(
            "Invalid BibTeX syntax at byte {}: {}",
            error.span.start,
            error.kind
        )
    })?;
    let mut entries = HashMap::new();
    let mut macro_names = HashSet::new();
    let mut macros = Graph::new();
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .into_iter()
    .collect::<HashSet<_>>();

    if raw.entries.len() > MAX_ENTRIES || raw.abbreviations.len() > MAX_ENTRIES {
        bail!("BibTeX input contains too many entries or string definitions");
    }

    for pair in &raw.abbreviations {
        let name = pair.key.v.to_ascii_lowercase();
        if !macro_names.insert(name) {
            bail!(
                "BibTeX contains duplicate string definition '{}': names are case-insensitive",
                pair.key.v
            );
        }
    }

    for pair in &raw.abbreviations {
        let name = pair.key.v.to_ascii_lowercase();
        check_field_depth(&pair.value.v)?;
        let mut dependencies = Vec::new();
        let mut size = 0usize;
        for chunk in &pair.value.v {
            match &chunk.v {
                RawChunk::Normal(value) => size = size.saturating_add(value.len()),
                RawChunk::Abbreviation(reference) => {
                    let reference = reference.to_ascii_lowercase();
                    if macro_names.contains(&reference) {
                        dependencies.push(reference);
                    } else if !months.contains(reference.as_str()) {
                        bail!(
                            "BibTeX string '{}' references undefined macro '{}'",
                            pair.key.v,
                            reference
                        );
                    } else {
                        size = size.saturating_add(16);
                    }
                }
            }
        }
        macros.insert(name, (size, dependencies));
    }
    let macro_sizes = resolve_graph(&macros, "BibTeX string macro")?;

    let keys = raw
        .entries
        .iter()
        .map(|entry| entry.v.key.v.to_owned())
        .collect::<HashSet<_>>();
    if keys.len() != raw.entries.len() {
        bail!("BibTeX contains duplicate citation keys");
    }

    let mut reference_graph = Graph::new();
    let mut total_expanded = 0usize;
    let mut all_macros = BTreeMap::new();
    for pair in &raw.abbreviations {
        all_macros.insert(
            pair.key.v.to_ascii_lowercase(),
            source[pair.value.span.clone()].to_owned(),
        );
    }

    for entry in &raw.entries {
        let key = entry.v.key.v.to_owned();
        let mut field_names = HashSet::new();
        let mut fields = BTreeMap::new();
        let mut references = BTreeMap::new();
        let mut macro_dependencies = HashSet::new();
        let mut inherited = Vec::new();
        let mut expanded_size = 0usize;

        for field in &entry.v.fields {
            let name = field.key.v.to_ascii_lowercase();
            if !field_names.insert(name.clone()) {
                bail!(
                    "BibTeX entry '{}' contains duplicate field '{}'",
                    key,
                    field.key.v
                );
            }
            check_field_depth(&field.value.v)?;

            let mut direct_macros = Vec::new();
            for chunk in &field.value.v {
                match &chunk.v {
                    RawChunk::Normal(value) => {
                        expanded_size = expanded_size.saturating_add(value.len())
                    }
                    RawChunk::Abbreviation(abbreviation) => {
                        let abbreviation = abbreviation.to_ascii_lowercase();
                        if let Some((_, size)) = macro_sizes.get(&abbreviation) {
                            expanded_size = expanded_size.saturating_add(*size);
                            direct_macros.push(abbreviation.clone());
                            macro_dependencies.insert(abbreviation);
                        } else if months.contains(abbreviation.as_str()) {
                            expanded_size = expanded_size.saturating_add(16);
                        } else {
                            bail!(
                                "BibTeX entry '{}' field '{}' uses undefined macro '{}'",
                                key,
                                field.key.v,
                                abbreviation
                            );
                        }
                    }
                }
            }
            if expanded_size > MAX_EXPANDED_BYTES {
                bail!("BibTeX expanded field data exceeds the 4 MiB safety limit");
            }

            if name == "crossref" || name == "xdata" {
                let targets = parse_references(&key, &name, &field.value.v)?;
                for target in targets {
                    if !keys.contains(&target) {
                        bail!(
                            "BibTeX entry '{}' references missing entry '{}' in '{}'",
                            key,
                            target,
                            name
                        );
                    }
                    inherited.push(target);
                }
                references.insert(name, source[field.value.span.clone()].trim().to_owned());
            } else {
                let expression = source[field.value.span.clone()].to_owned();
                fields.insert(
                    name,
                    RawExpression {
                        name: field.key.v.to_owned(),
                        expression,
                        dependencies: direct_macros,
                    },
                );
            }
        }
        total_expanded = total_expanded.saturating_add(expanded_size);
        if total_expanded > MAX_EXPANDED_BYTES {
            bail!("BibTeX expanded bibliography exceeds the 4 MiB safety limit");
        }

        // Include transitive macro dependencies so the source record documents the full context.
        let mut pending = macro_dependencies.iter().cloned().collect::<Vec<_>>();
        while let Some(name) = pending.pop() {
            if let Some((_, dependencies)) = macros.get(&name) {
                for dependency in dependencies {
                    if macro_dependencies.insert(dependency.clone()) {
                        pending.push(dependency.clone());
                    }
                }
            }
        }
        let entry_macros = macro_dependencies
            .into_iter()
            .filter_map(|name| all_macros.get(&name).map(|value| (name, value.clone())))
            .collect();
        let entry_size = expanded_size;
        reference_graph.insert(key.clone(), (entry_size, inherited));
        entries.insert(
            key,
            EntrySource {
                kind: entry.v.kind.v.to_owned(),
                expressions: fields,
                macros: entry_macros,
                references,
            },
        );
    }
    resolve_graph(&reference_graph, "BibTeX cross-reference")?;

    // biblatex resolves macro names by exact spelling. Canonicalize ASCII macro identifiers
    // in a same-length copy after preflight, which gives BibTeX's case-insensitive behavior
    // without changing any source spans or displayed field contents.
    let mut normalized = parsed_source.as_bytes().to_vec();
    for pair in &raw.abbreviations {
        lowercase_ascii_span(&mut normalized, pair.key.span.clone());
        for chunk in &pair.value.v {
            if let RawChunk::Abbreviation(_) = &chunk.v {
                lowercase_ascii_span(&mut normalized, chunk.span.clone());
            }
        }
    }
    for entry in &raw.entries {
        for field in &entry.v.fields {
            for chunk in &field.value.v {
                if let RawChunk::Abbreviation(_) = &chunk.v {
                    lowercase_ascii_span(&mut normalized, chunk.span.clone());
                }
            }
        }
    }
    let normalized = String::from_utf8(normalized)?;
    let bibliography = Bibliography::from_raw(RawBibliography::parse(&normalized)?)
        .map_err(|error| anyhow!("BibTeX value could not be resolved safely: {error}"))?;

    Ok(SafeBibliography {
        bibliography,
        entries,
    })
}

fn validate_top_level(source: &str) -> Result<TopLevelSpans> {
    let bytes = source.as_bytes();
    let mut pairs = Vec::new();
    let mut comments = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index += 1;
        }
        match bytes.get(index).copied() {
            None => break,
            Some(b'%') => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            Some(b'@') => {
                let start = index;
                index += 1;
                let mut kind_end = index;
                for character in source[index..].chars() {
                    let valid = if kind_end == index {
                        !matches!(character, ':' | '<' | '-' | '>')
                    } else {
                        true
                    } && bibtex_identifier_character(character);
                    if !valid {
                        break;
                    }
                    kind_end += character.len_utf8();
                }
                index = kind_end;
                let kind = source.get(start + 1..index).unwrap_or_default();
                if kind.is_empty() {
                    bail!("Expected a BibTeX entry type at byte {start}");
                }
                while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
                    index += 1;
                }
                let Some(open) = bytes.get(index).copied() else {
                    bail!("BibTeX entry at byte {start} has no opening delimiter");
                };
                if !matches!(open, b'{' | b'(') {
                    bail!("BibTeX entry at byte {start} has an invalid opening delimiter");
                }
                let open_index = index;
                index += 1;
                if kind.eq_ignore_ascii_case("comment") {
                    let close = if open == b'{' { b'}' } else { b')' };
                    let mut depth = 1usize;
                    let mut escaped = false;
                    while index < bytes.len() && depth > 0 {
                        let byte = bytes[index];
                        if escaped {
                            escaped = false;
                        } else if byte == b'\\' {
                            escaped = true;
                        } else if byte == open {
                            depth += 1;
                        } else if byte == close {
                            depth -= 1;
                        }
                        index += 1;
                    }
                    if depth != 0 {
                        bail!("BibTeX comment at byte {start} is not closed");
                    }
                    comments.push(start..index);
                    continue;
                }
                let mut delimiters = vec![open];
                let mut quoted = false;
                let mut escaped = false;
                while index < bytes.len() && !delimiters.is_empty() {
                    let byte = bytes[index];
                    if escaped {
                        escaped = false;
                        index += 1;
                        continue;
                    }
                    if byte == b'\\' {
                        escaped = true;
                        index += 1;
                        continue;
                    }
                    if delimiters.len() == 1 && byte == b'"' {
                        quoted = !quoted;
                        index += 1;
                        continue;
                    }
                    if delimiters.len() == 1 && !quoted && byte == b'%' {
                        while index < bytes.len() && bytes[index] != b'\n' {
                            index += 1;
                        }
                        continue;
                    }
                    if !quoted {
                        match byte {
                            b'{' => {
                                delimiters.push(byte);
                                if delimiters.len() > MAX_NESTING + 1 {
                                    bail!("BibTeX entry nesting exceeds the 32 level safety limit");
                                }
                            }
                            b'(' if open == b'(' && delimiters.last() == Some(&b'(') => {
                                delimiters.push(byte);
                                if delimiters.len() > MAX_NESTING + 1 {
                                    bail!("BibTeX entry nesting exceeds the 32 level safety limit");
                                }
                            }
                            b'}' => {
                                if delimiters.pop() != Some(b'{') {
                                    bail!("BibTeX entry at byte {start} has mismatched delimiters");
                                }
                            }
                            b')' if delimiters.last() == Some(&b'(') => {
                                delimiters.pop();
                            }
                            b')' if delimiters.last() == Some(&b'{') => {}
                            b')' if open == b'{' => {}
                            b')' => {
                                bail!("BibTeX entry at byte {start} has mismatched delimiters");
                            }
                            b'(' => {}
                            _ => {}
                        }
                    }
                    index += 1;
                }
                if !delimiters.is_empty() || quoted {
                    bail!("BibTeX entry at byte {start} is not closed");
                }
                if open == b'(' {
                    pairs.push((open_index, index - 1));
                }
            }
            Some(_) => bail!("Unexpected text outside BibTeX entries at byte {index}"),
        }
    }
    Ok(TopLevelSpans {
        parentheses: pairs,
        comments,
    })
}

fn bibtex_identifier_character(character: char) -> bool {
    !matches!(
        character,
        '@' | '{' | '}' | '"' | '#' | '\'' | '(' | ')' | ',' | '=' | '%' | '\\' | '~'
    ) && !character.is_control()
        && !character.is_whitespace()
}

fn lowercase_ascii_span(buffer: &mut [u8], span: Range<usize>) {
    if let Some(bytes) = buffer.get_mut(span) {
        for byte in bytes {
            *byte = byte.to_ascii_lowercase();
        }
    }
}

fn check_field_depth(field: &biblatex::Field<'_>) -> Result<()> {
    for chunk in field {
        if let RawChunk::Normal(value) = &chunk.v {
            if value.len() > MAX_FIELD_BYTES {
                bail!("BibTeX field exceeds the 256 KiB safety limit");
            }
            let mut depth = 0usize;
            let mut escaped = false;
            for character in value.chars() {
                if escaped {
                    escaped = false;
                    continue;
                }
                match character {
                    '\\' => escaped = true,
                    '{' => {
                        depth += 1;
                        if depth > MAX_NESTING {
                            bail!("BibTeX field nesting exceeds the 32 level safety limit");
                        }
                    }
                    '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn parse_references(entry: &str, field: &str, value: &biblatex::Field<'_>) -> Result<Vec<String>> {
    if value.len() != 1 {
        bail!(
            "BibTeX entry '{}' has an unsupported '{}' expression",
            entry,
            field
        );
    }
    let RawChunk::Normal(value) = &value[0].v else {
        bail!("BibTeX entry '{}' uses a macro in '{}'", entry, field);
    };
    value
        .split(',')
        .map(str::trim)
        .map(|target| {
            if target.is_empty()
                || !target.chars().all(|character| {
                    character.is_ascii_alphanumeric() || "-_:./".contains(character)
                })
            {
                bail!(
                    "BibTeX entry '{}' has an unsupported reference key in '{}'",
                    entry,
                    field
                );
            }
            Ok(target.to_owned())
        })
        .collect()
}

fn resolve_graph(graph: &Graph, label: &str) -> Result<HashMap<String, (usize, usize)>> {
    let mut dependents = HashMap::<String, Vec<String>>::new();
    let mut unresolved = HashMap::<String, usize>::new();
    let mut resolved = HashMap::<String, (usize, usize)>::new();
    let mut ready = VecDeque::new();

    for (name, (_, dependencies)) in graph {
        let mut unique = HashSet::new();
        for dependency in dependencies {
            if !graph.contains_key(dependency) {
                bail!(
                    "{label} '{}' references undefined dependency '{}'",
                    name,
                    dependency
                );
            }
            if unique.insert(dependency) {
                dependents
                    .entry(dependency.clone())
                    .or_default()
                    .push(name.clone());
            }
        }
        unresolved.insert(name.clone(), unique.len());
        if unique.is_empty() {
            ready.push_back(name.clone());
        }
    }

    while let Some(name) = ready.pop_front() {
        let (base_size, dependencies) = &graph[&name];
        let mut depth = 1usize;
        let mut size = (*base_size).max(1);
        for dependency in dependencies {
            let (dependency_depth, dependency_size) = resolved[dependency];
            depth = depth.max(dependency_depth.saturating_add(1));
            size = size.saturating_add(dependency_size);
        }
        if depth > MAX_REFERENCE_DEPTH || size > MAX_EXPANDED_BYTES {
            bail!("{label} expansion exceeds the configured safety limits");
        }
        resolved.insert(name.clone(), (depth, size));
        if let Some(children) = dependents.get(&name) {
            for child in children {
                let remaining = unresolved.get_mut(child).expect("graph node exists");
                *remaining -= 1;
                if *remaining == 0 {
                    ready.push_back(child.clone());
                }
            }
        }
    }

    if resolved.len() != graph.len() {
        bail!("{label} contains a cycle");
    }
    if resolved
        .values()
        .fold(0usize, |total, (_, size)| total.saturating_add(*size))
        > MAX_EXPANDED_BYTES
    {
        bail!("{label} total expansion exceeds the 4 MiB safety limit");
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use biblatex::ChunksExt;

    fn parse_error(source: &str) -> String {
        parse(source)
            .err()
            .expect("input should be rejected")
            .to_string()
    }

    #[test]
    fn accepts_comments_parentheses_and_nested_braces() {
        let source = r#"% leading comment
            @article(item, title={A {nested} title with (parentheses)}, year=2024)
            @comment{a comment with {nested braces} and @ text}
        "#;
        if let Err(error) = parse(source) {
            panic!("{error:#}");
        }
    }

    #[test]
    fn rejects_duplicate_keys_and_fields_case_insensitively() {
        let duplicate_keys = "@article{same, title={A}} @book{same, title={B}}";
        assert!(parse_error(duplicate_keys).contains("duplicate citation keys"));

        let duplicate_fields = "@article{key, title={A}, TITLE={B}}";
        assert!(parse_error(duplicate_fields).contains("duplicate field"));
    }

    #[test]
    fn rejects_duplicate_missing_and_cyclic_string_macros() {
        let duplicate = "@string{J={Journal}} @string{j={Another}} @article{k, title={T}}";
        assert!(parse_error(duplicate).contains("duplicate string"));

        let missing = "@article{k, title={T}, journal=undefined}";
        assert!(parse_error(missing).contains("undefined macro"));

        let cycle = "@string{a=b} @string{b=a} @article{k, title={T}}";
        assert!(parse_error(cycle).contains("cycle"));
    }

    #[test]
    fn resolves_case_insensitive_string_references_without_changing_source_spans() {
        let source = "@string{JournalName={Journal}} @article{k, title={T}, journal=journalname}";
        let safe = parse(source).expect("case-insensitive macro reference should resolve");
        let entry = safe.bibliography.get("k").unwrap();
        assert_eq!(entry.get("journal").unwrap().format_verbatim(), "Journal");
        assert_eq!(
            safe.entries["k"].expressions["journal"].expression,
            "journalname"
        );
        assert_eq!(
            safe.entries["k"].expressions["journal"].dependencies,
            ["journalname"]
        );
    }

    #[test]
    fn rejects_missing_or_cyclic_cross_references_before_semantic_resolution() {
        let missing = "@article{child, title={T}, crossref={missing}}";
        assert!(parse_error(missing).contains("references missing entry"));

        let cycle = "@article{a, crossref={b}} @article{b, crossref={a}}";
        assert!(parse_error(cycle).contains("cycle"));

        let xdata_cycle =
            "@xdata{x1, xdata={x2}} @xdata{x2, xdata={x1}} @article{a, title={T}, xdata={x1}}";
        assert!(parse_error(xdata_cycle).contains("cycle"));
    }

    #[test]
    fn rejects_unbalanced_and_overdeep_values() {
        assert!(parse("@article{k, title={unfinished}").is_err());
        let nested_field = format!(
            "{}x{}",
            "{".repeat(MAX_NESTING + 1),
            "}".repeat(MAX_NESTING + 1)
        );
        let nested = format!("@article{{k, title={nested_field}}}");
        assert!(parse_error(&nested).contains("nesting"));
    }

    #[test]
    fn enforces_input_and_entry_count_limits_before_resolution() {
        let oversized = " ".repeat(MAX_INPUT_BYTES + 1);
        assert!(parse_error(&oversized).contains("1 MiB"));

        let many_entries = (0..=MAX_ENTRIES)
            .map(|index| format!("@misc{{key{index}, title={{Title}}}}"))
            .collect::<String>();
        assert!(parse_error(&many_entries).contains("too many entries"));
    }
}
