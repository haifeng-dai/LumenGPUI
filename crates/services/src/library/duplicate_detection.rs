use models::DuplicateCandidate;
use std::collections::HashMap;

const TITLE_SIMILARITY_PERCENT: usize = 90;
const TITLE_GRAM_SIZE: usize = 3;

pub(super) fn find_duplicate_groups(candidates: &[DuplicateCandidate]) -> Vec<Vec<String>> {
    if candidates.len() < 2 {
        return Vec::new();
    }

    let mut groups = UnionFind::new(candidates.len());
    union_repeated_keys(
        candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| (index, normalize_doi(candidate.doi.as_deref()))),
        &mut groups,
    );
    union_repeated_keys(
        candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| (index, normalize_arxiv(candidate.arxiv_id.as_deref()))),
        &mut groups,
    );
    union_repeated_keys(
        candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| (index, normalize_url(candidate.url.as_deref()))),
        &mut groups,
    );

    let titles: Vec<_> = candidates
        .iter()
        .map(|candidate| normalize_title(&candidate.title))
        .collect();

    let mut exact_titles = HashMap::<String, usize>::new();
    for (index, title) in titles.iter().enumerate() {
        if title.value.is_empty() {
            continue;
        }
        if let Some(previous) = exact_titles.insert(title.value.clone(), index) {
            groups.union(previous, index);
        }
    }

    let mut postings = HashMap::<String, Vec<(usize, usize)>>::new();
    for (index, title) in titles.iter().enumerate() {
        for (gram, count) in &title.grams {
            postings
                .entry(gram.clone())
                .or_default()
                .push((index, *count));
        }
    }

    for (left_index, left) in titles.iter().enumerate() {
        if left.value.is_empty() || left.chars.len() < TITLE_GRAM_SIZE {
            continue;
        }

        let mut shared_grams = HashMap::<usize, usize>::new();
        for (gram, left_count) in &left.grams {
            let Some(matches) = postings.get(gram) else {
                continue;
            };
            for &(right_index, right_count) in matches {
                if right_index <= left_index {
                    continue;
                }
                let right = &titles[right_index];
                if !within_title_length_threshold(left.chars.len(), right.chars.len()) {
                    continue;
                }
                *shared_grams.entry(right_index).or_default() += (*left_count).min(right_count);
            }
        }

        for (right_index, shared_count) in shared_grams {
            let right = &titles[right_index];
            if left.value == right.value
                || strict_title_containment(&left.value, &right.value)
                || shared_count < minimum_shared_grams(left.chars.len(), right.chars.len())
            {
                continue;
            }

            let max_edits = max_title_edits(left.chars.len(), right.chars.len());
            if within_edit_distance(&left.chars, &right.chars, max_edits) {
                groups.union(left_index, right_index);
            }
        }
    }

    let mut grouped_ids = HashMap::<usize, Vec<String>>::new();
    for (index, candidate) in candidates.iter().enumerate() {
        grouped_ids
            .entry(groups.find(index))
            .or_default()
            .push(candidate.id.clone());
    }

    let mut result: Vec<Vec<String>> = grouped_ids
        .into_values()
        .filter(|ids| ids.len() > 1)
        .map(|mut ids| {
            ids.sort();
            ids
        })
        .collect();
    result.sort_by(|left, right| left[0].cmp(&right[0]));
    result
}

fn union_repeated_keys(
    keys: impl IntoIterator<Item = (usize, Option<String>)>,
    groups: &mut UnionFind,
) {
    let mut first_by_key = HashMap::<String, usize>::new();
    for (index, key) in keys {
        if let Some(key) = key
            && let Some(previous) = first_by_key.insert(key, index)
        {
            groups.union(previous, index);
        }
    }
}

fn normalize_doi(value: Option<&str>) -> Option<String> {
    let mut value = value?.trim().to_lowercase();
    for prefix in [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi:",
    ] {
        if let Some(stripped) = value.strip_prefix(prefix) {
            value = stripped.trim().to_string();
            break;
        }
    }
    (!value.is_empty()).then_some(value)
}

fn normalize_arxiv(value: Option<&str>) -> Option<String> {
    let mut value = value?.trim().to_lowercase();
    for prefix in ["https://arxiv.org/abs/", "http://arxiv.org/abs/", "arxiv:"] {
        if let Some(stripped) = value.strip_prefix(prefix) {
            value = stripped.trim().to_string();
            break;
        }
    }
    let value = value.trim_end_matches('/');
    (!value.is_empty()).then(|| value.to_string())
}

fn normalize_url(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

struct NormalizedTitle {
    value: String,
    chars: Vec<char>,
    grams: HashMap<String, usize>,
}

fn normalize_title(title: &str) -> NormalizedTitle {
    let mut value = String::with_capacity(title.len());
    let mut previous_space = true;
    for character in title.chars() {
        if character.is_alphanumeric() {
            for lower in character.to_lowercase() {
                value.push(lower);
            }
            previous_space = false;
        } else if !previous_space {
            value.push(' ');
            previous_space = true;
        }
    }
    if value.ends_with(' ') {
        value.pop();
    }

    let chars: Vec<char> = value.chars().collect();
    let mut grams = HashMap::new();
    for window in chars.windows(TITLE_GRAM_SIZE) {
        *grams.entry(window.iter().collect()).or_default() += 1;
    }
    NormalizedTitle {
        value,
        chars,
        grams,
    }
}

fn within_title_length_threshold(left: usize, right: usize) -> bool {
    let max_length = left.max(right);
    max_length - left.min(right) <= max_title_edits(left, right)
}

fn max_title_edits(left: usize, right: usize) -> usize {
    left.max(right)
        .saturating_mul(100 - TITLE_SIMILARITY_PERCENT)
        / 100
}

fn minimum_shared_grams(left: usize, right: usize) -> usize {
    let smaller_gram_count = left.min(right).saturating_sub(TITLE_GRAM_SIZE - 1);
    smaller_gram_count.saturating_sub(TITLE_GRAM_SIZE * max_title_edits(left, right))
}

fn strict_title_containment(left: &str, right: &str) -> bool {
    left != right && (left.contains(right) || right.contains(left))
}

fn within_edit_distance(left: &[char], right: &[char], max_distance: usize) -> bool {
    if left.len().abs_diff(right.len()) > max_distance {
        return false;
    }
    if left.is_empty() || right.is_empty() {
        return left.len().max(right.len()) <= max_distance;
    }

    let width = right.len() + 1;
    let unreachable = max_distance + 1;
    let mut previous = vec![unreachable; width];
    let mut current = vec![unreachable; width];
    for (index, value) in previous
        .iter_mut()
        .enumerate()
        .take(max_distance.min(right.len()) + 1)
    {
        *value = index;
    }

    for left_index in 1..=left.len() {
        current.fill(unreachable);
        if left_index <= max_distance {
            current[0] = left_index;
        }
        let start = left_index.saturating_sub(max_distance).max(1);
        let end = (left_index + max_distance).min(right.len());
        for right_index in start..=end {
            let substitution = previous[right_index - 1]
                + usize::from(left[left_index - 1] != right[right_index - 1]);
            current[right_index] = (previous[right_index] + 1)
                .min(current[right_index - 1] + 1)
                .min(substitution);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()] <= max_distance
}

struct UnionFind {
    parents: Vec<usize>,
    sizes: Vec<usize>,
}

impl UnionFind {
    fn new(size: usize) -> Self {
        Self {
            parents: (0..size).collect(),
            sizes: vec![1; size],
        }
    }

    fn find(&mut self, index: usize) -> usize {
        if self.parents[index] != index {
            self.parents[index] = self.find(self.parents[index]);
        }
        self.parents[index]
    }

    fn union(&mut self, left: usize, right: usize) {
        let mut left_root = self.find(left);
        let mut right_root = self.find(right);
        if left_root == right_root {
            return;
        }
        if self.sizes[left_root] < self.sizes[right_root] {
            std::mem::swap(&mut left_root, &mut right_root);
        }
        self.parents[right_root] = left_root;
        self.sizes[left_root] += self.sizes[right_root];
    }
}
