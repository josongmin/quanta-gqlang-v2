/// Parse a marked Markdown list with one code-delimited token per bullet.
pub(crate) fn documented_tokens<'a>(readme: &'a str, name: &str) -> Vec<&'a str> {
    let start = format!("<!-- {name}:start -->");
    let end = format!("<!-- {name}:end -->");
    assert!(
        readme
            .lines()
            .filter(|line| *line == start || *line == end)
            .eq([start.as_str(), end.as_str()]),
        "{name} must have one start and one end in order"
    );
    let tokens: Vec<_> = readme
        .lines()
        .skip_while(|line| *line != start)
        .skip(1)
        .take_while(|line| *line != end)
        .map(|line| {
            let token = line
                .strip_prefix("- `")
                .and_then(|value| value.strip_suffix('`'))
                .expect("inventory entry must be a single code-delimited bullet");
            assert!(
                !token.is_empty() && !token.contains('`') && !token.contains(char::is_whitespace),
                "invalid {name} token: {token:?}"
            );
            token
        })
        .collect();
    assert!(!tokens.is_empty(), "empty {name} inventory");
    tokens
}
