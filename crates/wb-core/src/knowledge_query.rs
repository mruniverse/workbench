const MAX_QUERY_CHARS: usize = 200;
const MAX_TERMS: usize = 8;

/// Builds an FTS5 MATCH parameter from literal terms; no user-supplied operator is evaluated.
pub(crate) fn literal_match(query: &str) -> Result<Option<String>, ()> {
    if query.chars().take(MAX_QUERY_CHARS + 1).count() > MAX_QUERY_CHARS {
        return Err(());
    }
    let mut terms = Vec::new();
    for term in query.split_whitespace() {
        if terms.len() == MAX_TERMS || term.contains('\0') {
            return Err(());
        }
        terms.push(format!("\"{}\"", term.replace('"', "\"\"")));
    }
    Ok((!terms.is_empty()).then(|| terms.join(" AND ")))
}
