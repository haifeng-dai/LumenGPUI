use std::path::Path;

/// Convert a string to a safe filename component by replacing special characters with underscores.
pub fn sanitize_filename(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Convert an author name to a safe filename part.
pub fn sanitize_author_name(author: &str) -> String {
    author
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect()
}

/// Generate a standardized filename based on template and literature metadata.
pub fn generate_literature_filename(
    lit: &models::Literature,
    original_path: &Path,
    is_main: bool,
    template: &str,
) -> String {
    let (last_name, first_name) = lit.authors.first().map_or_else(
        || ("Unknown".to_string(), String::new()),
        |a| (a.last_name.clone(), a.first_name.clone()),
    );
    let year_str = lit
        .year
        .map_or_else(|| "0000".to_string(), |y| y.to_string());
    let publication = lit
        .publication
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let extension = original_path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_string();

    let safe_title = sanitize_filename(&lit.title);
    let safe_last_name = sanitize_author_name(&last_name);
    let safe_first_name = sanitize_author_name(&first_name);
    let safe_publication = sanitize_filename(&publication);

    let first_char_title = sanitize_filename(
        &lit.title
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .collect::<String>()
            .to_uppercase(),
    );

    let base = if !template.trim().is_empty() {
        let mut r = template.to_string();
        r = r.replace("{title}", &safe_title);
        r = r.replace("{author}", &safe_last_name);
        r = r.replace("{lastname}", &safe_last_name);
        r = r.replace("{firstname}", &safe_first_name);
        r = r.replace("{year}", &year_str);
        r = r.replace("{publication}", &safe_publication);
        r = r.replace("{firstchartitle}", &first_char_title);
        r
    } else {
        format!("{}{}-{}", safe_last_name, year_str, safe_title)
    };

    let suffix = &uuid::Uuid::new_v4().to_string()[..4];
    let ext_part = if extension.is_empty() {
        String::new()
    } else {
        format!(".{extension}")
    };

    if is_main {
        format!("{base}_{suffix}{ext_part}")
    } else {
        format!("{base}_att_{suffix}{ext_part}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::constructors::{create_author, create_literature};

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(sanitize_filename("valid-name_123"), "valid-name_123");
        assert_eq!(
            sanitize_filename("invalid/path:name?"),
            "invalid_path_name_"
        );
    }

    #[test]
    fn test_sanitize_author_name() {
        assert_eq!(sanitize_author_name("John Doe"), "John_Doe");
        assert_eq!(sanitize_author_name("O'Connor"), "O_Connor");
    }

    #[test]
    fn test_generate_literature_filename() {
        let mut lit = create_literature("1", "Attention Is All You Need");
        lit.authors.push(create_author("Vaswani", "Ashish"));
        lit.year = Some(2017);

        let path = Path::new("paper.pdf");
        let name = generate_literature_filename(&lit, path, true, "{author}{year}_{title}");
        assert!(name.starts_with("Vaswani2017_Attention Is All You Need_"));
        assert!(name.ends_with(".pdf"));
    }
}
