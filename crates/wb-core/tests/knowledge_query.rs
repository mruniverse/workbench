#[path = "../src/knowledge_query.rs"]
mod knowledge_query;

use knowledge_query::literal_match;
use rusqlite::{Connection, params};

fn titles(query: &str) -> Vec<String> {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE VIRTUAL TABLE notes USING fts5(project UNINDEXED, title, body, tokenize='unicode61 remove_diacritics 2');
         INSERT INTO notes VALUES ('atlas', 'Release', 'Ação de manutenção');
         INSERT INTO notes VALUES ('atlas', 'Literal', 'red OR blue');
         INSERT INTO notes VALUES ('atlas', 'Red only', 'red');
         INSERT INTO notes VALUES ('harbor', 'Foreign', 'Ação de manutenção');",
    )
    .unwrap();
    let Some(expression) = literal_match(query).unwrap() else {
        return Vec::new();
    };
    let mut statement = db
        .prepare("SELECT title FROM notes WHERE project = ?1 AND notes MATCH ?2 ORDER BY title")
        .unwrap();
    statement
        .query_map(params!["atlas", expression], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

#[test]
fn literal_match_supports_accent_insensitive_search_in_bundled_fts5() {
    assert_eq!(titles("acao"), ["Release"]);
    assert_eq!(titles("Ação"), ["Release"]);
}

#[test]
fn punctuation_and_operators_are_literal_not_query_grammar() {
    assert_eq!(titles("red OR blue"), ["Literal"]);
    assert_eq!(titles("\"Ação\""), ["Release"]);
    assert!(titles("NEAR(").is_empty());
    assert!(titles("re*").is_empty());
    assert!(titles("\" * : ()").is_empty());
}

#[test]
fn empty_and_oversized_queries_obey_the_contract() {
    assert_eq!(literal_match(" \t\n "), Ok(None));
    assert!(literal_match(&"á".repeat(200)).unwrap().is_some());
    assert!(literal_match(&"á".repeat(201)).is_err());
    assert!(literal_match("a b c d e f g h").is_ok());
    assert!(literal_match("a b c d e f g h i").is_err());
}
