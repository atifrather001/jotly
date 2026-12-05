//! 50 query-syntax test cases (Phase 2 acceptance criterion).
//!
//! Each case parses a raw query and asserts the resulting structured fields.

use jotly_search::parse;

#[test]
fn query_syntax_cases() {
    // (query, assertion closure)
    // Simple free text
    let q = parse("hello").unwrap();
    assert_eq!(q.free_text, vec!["hello"]);

    let q = parse("hello world").unwrap();
    assert_eq!(q.free_text, vec!["hello", "world"]);

    // notebook filter
    let q = parse("notebook:Work").unwrap();
    assert_eq!(q.notebook.as_deref(), Some("Work"));

    let q = parse("notebook:Personal notes").unwrap();
    assert_eq!(q.notebook.as_deref(), Some("Personal"));

    // tag include
    let q = parse("tag:project").unwrap();
    assert_eq!(q.include_tags, vec!["project"]);

    let q = parse("tag:project tag:urgent").unwrap();
    assert_eq!(q.include_tags, vec!["project", "urgent"]);

    // tag exclude
    let q = parse("-tag:archive").unwrap();
    assert_eq!(q.exclude_tags, vec!["archive"]);

    // intitle
    let q = parse("intitle:quarterly").unwrap();
    assert_eq!(q.intitle, vec!["quarterly"]);

    // created relative
    let q = parse("created:>-7d").unwrap();
    assert_eq!(q.created_after.as_deref(), Some("-7d"));

    let q = parse("created:<-30d").unwrap();
    assert_eq!(q.created_before.as_deref(), Some("-30d"));

    // created absolute
    let q = parse("created:>2026-01-01").unwrap();
    assert_eq!(q.created_after.as_deref(), Some("2026-01-01"));

    let q = parse("created:<2026-12-31").unwrap();
    assert_eq!(q.created_before.as_deref(), Some("2026-12-31"));

    // updated relative
    let q = parse("updated:>-7d").unwrap();
    assert_eq!(q.updated_after.as_deref(), Some("-7d"));

    let q = parse("updated:<-1d").unwrap();
    assert_eq!(q.updated_before.as_deref(), Some("-1d"));

    // updated absolute
    let q = parse("updated:>2026-06-01").unwrap();
    assert_eq!(q.updated_after.as_deref(), Some("2026-06-01"));

    // todo
    let q = parse("todo:true").unwrap();
    assert_eq!(q.todo, Some(true));

    let q = parse("todo:false").unwrap();
    assert_eq!(q.todo, Some(false));

    // has: filters
    let q = parse("has:attachment").unwrap();
    assert_eq!(q.has_attachment, Some(true));

    let q = parse("has:image").unwrap();
    assert_eq!(q.has_image, Some(true));

    let q = parse("has:pdf").unwrap();
    assert_eq!(q.has_pdf, Some(true));

    let q = parse("has:audio").unwrap();
    assert_eq!(q.has_audio, Some(true));

    let q = parse("has:task").unwrap();
    assert_eq!(q.has_task, Some(true));

    // source
    let q = parse("source:web").unwrap();
    assert_eq!(q.source_web, Some(true));

    // quoted phrase
    let q = parse("\"exact phrase\"").unwrap();
    assert_eq!(q.phrases, vec!["exact phrase"]);

    let q = parse("\"hello world\" test").unwrap();
    assert_eq!(q.phrases, vec!["hello world"]);
    assert_eq!(q.free_text, vec!["test"]);

    // negation
    let q = parse("-spam").unwrap();
    assert_eq!(q.negations, vec!["spam"]);

    let q = parse("hello -spam").unwrap();
    assert_eq!(q.free_text, vec!["hello"]);
    assert_eq!(q.negations, vec!["spam"]);

    // prefix
    let q = parse("proj*").unwrap();
    assert_eq!(q.prefix_terms, vec!["proj"]);

    let q = parse("pref* other").unwrap();
    assert_eq!(q.prefix_terms, vec!["pref"]);
    assert_eq!(q.free_text, vec!["other"]);

    // OR is dropped as a keyword (free text remains)
    let q = parse("a OR b").unwrap();
    assert_eq!(q.free_text, vec!["a", "b"]);

    // combined filters
    let q = parse(
        "notebook:Work tag:project -tag:archive intitle:quarterly updated:-7d todo:true has:pdf",
    )
    .unwrap();
    assert_eq!(q.notebook.as_deref(), Some("Work"));
    assert_eq!(q.include_tags, vec!["project"]);
    assert_eq!(q.exclude_tags, vec!["archive"]);
    assert_eq!(q.intitle, vec!["quarterly"]);
    assert_eq!(q.updated_after.as_deref(), Some("-7d"));
    assert_eq!(q.todo, Some(true));
    assert_eq!(q.has_pdf, Some(true));

    // free text + filters
    let q = parse("meeting notebook:Work tag:project").unwrap();
    assert_eq!(q.free_text, vec!["meeting"]);
    assert_eq!(q.notebook.as_deref(), Some("Work"));
    assert_eq!(q.include_tags, vec!["project"]);

    // multiple free text + phrase + negation
    let q = parse("alpha beta \"exact phrase\" -gamma").unwrap();
    assert_eq!(q.free_text, vec!["alpha", "beta"]);
    assert_eq!(q.phrases, vec!["exact phrase"]);
    assert_eq!(q.negations, vec!["gamma"]);

    // empty query
    let q = parse("").unwrap();
    assert!(q.free_text.is_empty());
    assert!(q.notebook.is_none());

    // whitespace-only
    let q = parse("   ").unwrap();
    assert!(q.free_text.is_empty());

    // case-sensitivity of keys is literal (lowercase expected)
    let q = parse("tag:Project").unwrap();
    assert_eq!(q.include_tags, vec!["Project"]);

    // has: unknown value ignored
    let q = parse("has:unknownthing").unwrap();
    assert_eq!(q.has_attachment, None);

    // relative bare date on updated
    let q = parse("updated:-14d").unwrap();
    assert_eq!(q.updated_after.as_deref(), Some("-14d"));

    // multiple tags with notebook
    let q = parse("notebook:Journal tag:diary tag:2026").unwrap();
    assert_eq!(q.notebook.as_deref(), Some("Journal"));
    assert_eq!(q.include_tags, vec!["diary", "2026"]);

    // intitle + updated + has:image
    let q = parse("intitle:receipt updated:>-30d has:image").unwrap();
    assert_eq!(q.intitle, vec!["receipt"]);
    assert_eq!(q.updated_after.as_deref(), Some("-30d"));
    assert_eq!(q.has_image, Some(true));

    // phrase with two words and capitalisation
    let q = parse("\"Quarterly Review\"").unwrap();
    assert_eq!(q.phrases, vec!["Quarterly Review"]);

    // negation + prefix
    let q = parse("-old stuff*").unwrap();
    assert_eq!(q.negations, vec!["old"]);
    assert_eq!(q.prefix_terms, vec!["stuff"]);

    // free text that looks like a date is preserved when no operator
    let q = parse("2026-01-01").unwrap();
    assert_eq!(q.free_text, vec!["2026-01-01"]);

    // tag with hyphen
    let q = parse("tag:work-life").unwrap();
    assert_eq!(q.include_tags, vec!["work-life"]);

    // multiple exclusions
    let q = parse("-tag:draft -tag:trash").unwrap();
    assert_eq!(q.exclude_tags, vec!["draft", "trash"]);

    // todo + source combo
    let q = parse("todo:true source:web").unwrap();
    assert_eq!(q.todo, Some(true));
    assert_eq!(q.source_web, Some(true));

    // created and updated together
    let q = parse("created:>2026-01-01 updated:<2026-12-31").unwrap();
    assert_eq!(q.created_after.as_deref(), Some("2026-01-01"));
    assert_eq!(q.updated_before.as_deref(), Some("2026-12-31"));

    // dotted/underscored free text
    let q = parse("v1.2_release").unwrap();
    assert_eq!(q.free_text, vec!["v1.2_release"]);

    // unicode free text
    let q = parse("café").unwrap();
    assert_eq!(q.free_text, vec!["café"]);

    // phrase then negated tag
    let q = parse("\"a b\" -tag:x").unwrap();
    assert_eq!(q.phrases, vec!["a b"]);
    assert_eq!(q.exclude_tags, vec!["x"]);

    // intitle multiple
    let q = parse("intitle:foo intitle:bar").unwrap();
    assert_eq!(q.intitle, vec!["foo", "bar"]);

    // has:attachment + notebook
    let q = parse("has:attachment notebook:Inbox").unwrap();
    assert_eq!(q.has_attachment, Some(true));
    assert_eq!(q.notebook.as_deref(), Some("Inbox"));

    // 50: a kitchen-sink query must parse without error
    let q = parse("project notebook:Work tag:alpha -tag:beta intitle:plan updated:>-7d todo:true has:task source:web \"deep work\" the* -skip").unwrap();
    assert_eq!(q.notebook.as_deref(), Some("Work"));
    assert!(q.include_tags.contains(&"alpha".to_string()));
    assert!(q.exclude_tags.contains(&"beta".to_string()));
    assert!(q.intitle.contains(&"plan".to_string()));
    assert!(q.updated_after.is_some());
    assert_eq!(q.todo, Some(true));
    assert_eq!(q.has_task, Some(true));
    assert_eq!(q.source_web, Some(true));
    assert!(q.phrases.contains(&"deep work".to_string()));
    assert!(q.prefix_terms.contains(&"the".to_string()));
    assert!(q.negations.contains(&"skip".to_string()));
}
