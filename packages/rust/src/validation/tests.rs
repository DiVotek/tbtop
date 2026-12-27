//! Rule-by-rule behaviour of the validator (mirrors Node's `test/validator.test.ts`).

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value, json};

use super::*;
use crate::dsl::rules::{IntoRules, Rule};
use crate::error::DriverError;
use crate::server::{InMemoryDriver, QueryResult, TableQuery, TableSource};

fn obj(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("expected an object, got {other}"),
    }
}

fn entries(list: &[(&str, &str)]) -> Vec<(String, Vec<Rule>)> {
    list.iter()
        .map(|(key, rules)| ((*key).to_string(), (*rules).into_rules(key)))
        .collect()
}

async fn run(data: Value, list: &[(&str, &str)]) -> Result<Map<String, Value>, ValidationFailure> {
    validate(&obj(data), &entries(list)).await
}

async fn errors_of(data: Value, list: &[(&str, &str)]) -> ValidationErrors {
    match run(data, list).await {
        Ok(_) => ValidationErrors::new(),
        Err(ValidationFailure::Invalid(errors)) => errors,
        Err(ValidationFailure::Internal(err)) => panic!("unexpected internal error: {err}"),
    }
}

fn bag(pairs: &[(&str, &[&str])]) -> ValidationErrors {
    pairs
        .iter()
        .map(|(k, msgs)| {
            (
                (*k).to_string(),
                msgs.iter().map(|m| (*m).to_string()).collect(),
            )
        })
        .collect()
}

/// Whether `{"a": value}` passes `rules` on `a`.
async fn passes_rules(value: Value, rules: Vec<Rule>) -> bool {
    let data = obj(json!({ "a": value, "other": "x", "flag": "yes", "n": 5, "list": [1, 2] }));
    match validate(&data, &[("a".to_string(), rules)]).await {
        Ok(_) => true,
        Err(ValidationFailure::Invalid(_)) => false,
        Err(ValidationFailure::Internal(err)) => panic!("unexpected internal error: {err}"),
    }
}

async fn passes(value: Value, rule: &str) -> bool {
    passes_rules(value, vec![Rule::parse(rule)]).await
}

#[tokio::test]
async fn every_rule_accepts_and_rejects_like_laravel() {
    let table: Vec<(&str, Value, bool)> = vec![
        ("accepted", json!("yes"), true),
        ("accepted", json!(true), true),
        ("accepted", json!(1), true),
        ("accepted", json!("no"), false),
        ("accepted", json!(false), false),
        ("alpha", json!("Ünïcode"), true),
        ("alpha", json!("abc1"), false),
        ("alpha_num", json!("abc123"), true),
        ("alpha_num", json!("abc-1"), false),
        ("alpha_dash", json!("a-b_c1"), true),
        ("alpha_dash", json!("a b"), false),
        ("array", json!([1]), true),
        ("array", json!({ "k": 1 }), true),
        ("array", json!("x"), false),
        ("between:2,4", json!("abc"), true),
        ("between:2,4", json!("abcde"), false),
        ("boolean", json!(true), true),
        ("boolean", json!("0"), true),
        ("boolean", json!(1), true),
        ("boolean", json!("true"), false),
        ("boolean", json!(2), false),
        ("date", json!("2024-02-29"), true),
        ("date", json!("2024-02-29 10:00:00"), true),
        ("date", json!("2024-02-29T10:00:00Z"), true),
        ("date", json!("2024-02-30"), false),
        ("date", json!("junk"), false),
        ("after:2026-01-01", json!("2026-06-01"), true),
        ("after:2026-01-01", json!("2025-06-01"), false),
        ("after_or_equal:2026-01-01", json!("2026-01-01"), true),
        ("before:2026-01-01", json!("2025-12-31"), true),
        ("before:2026-01-01", json!("2026-01-01"), false),
        ("before_or_equal:2026-01-01", json!("2026-01-01"), true),
        ("after:tomorrow", json!("2000-01-01"), false),
        ("different:other", json!("y"), true),
        ("different:other", json!("x"), false),
        ("digits:3", json!("123"), true),
        ("digits:3", json!(123), true),
        ("digits:3", json!("12a"), false),
        ("digits_between:2,3", json!("12"), true),
        ("digits_between:2,3", json!("1234"), false),
        ("distinct", json!([1, 2]), true),
        ("distinct", json!([1, "1"]), false),
        ("distinct:strict", json!([1, "1"]), true),
        ("distinct:ignore_case", json!(["A", "a"]), false),
        ("email", json!("a@b.co"), true),
        ("email", json!("a@b"), false),
        ("ends_with:x,y", json!("abx"), true),
        ("ends_with:x,y", json!("abz"), false),
        ("starts_with:a,b", json!("bcd"), true),
        ("starts_with:a,b", json!("cde"), false),
        ("filled", json!("x"), true),
        ("filled", Value::Null, false),
        ("gt:4", json!("abcde"), true),
        ("gt:5", json!(1), false),
        ("gt:n", json!(6), true),
        ("gt:n", json!(5), false),
        ("gte:n", json!(5), true),
        ("lt:n", json!(4), true),
        ("lt:n", json!(5), false),
        ("lte:n", json!(5), true),
        ("gt:list", json!([1, 2, 3]), true),
        ("in:a,b", json!("a"), true),
        ("in:a,b", json!("c"), false),
        ("in:1,2", json!(1), true),
        ("in:1,2", json!([1, 2]), true),
        ("in:1,2", json!([1, 3]), false),
        ("in:true", json!(true), true),
        ("not_in:a,b", json!("c"), true),
        ("not_in:a,b", json!("a"), false),
        ("integer", json!(10), true),
        ("integer", json!("-10"), true),
        ("integer", json!(1.5), false),
        ("integer", json!("1.5"), false),
        ("json", json!("{\"a\":1}"), true),
        ("json", json!("{a"), false),
        ("lowercase", json!("abc"), true),
        ("lowercase", json!("aBc"), false),
        ("uppercase", json!("ABC"), true),
        ("uppercase", json!("AbC"), false),
        ("max:3", json!("abc"), true),
        ("max:3", json!("abcd"), false),
        ("max:3", json!(10), true),
        ("min:3", json!("ab"), false),
        ("min:2", json!([1, 2]), true),
        ("multiple_of:5", json!(15), true),
        ("multiple_of:5", json!(16), false),
        ("numeric", json!("1.5e3"), true),
        ("numeric", json!(" 12 "), true),
        ("numeric", json!("12a"), false),
        ("present", Value::Null, true),
        ("regex:/^\\d+$/", json!("123"), true),
        ("regex:/^\\d+$/", json!(123), true),
        ("regex:/^\\d+$/", json!("12a"), false),
        ("regex:/^\\d+$/", json!([1]), false),
        ("not_regex:/^\\d+$/", json!("abc"), true),
        ("not_regex:/^\\d+$/", json!("123"), false),
        ("required", json!("x"), true),
        ("required", json!(0), true),
        ("required", json!(false), true),
        ("required", json!([]), false),
        ("required", json!({}), false),
        ("same:other", json!("x"), true),
        ("same:other", json!("y"), false),
        ("size:3", json!("abc"), true),
        ("size:2", json!([1, 2]), true),
        ("size:3", json!("ab"), false),
        ("string", json!("x"), true),
        ("string", json!(1), false),
        ("url", json!("https://example.com/a?b=1"), true),
        ("url", json!("ftp://files.example.com"), true),
        ("url", json!("javascript://%0Aalert(1)"), false),
        ("url", json!("JavaScript://x%0Aalert(1)"), false),
        ("url", json!("vbscript://x"), false),
        ("url", json!("example.com"), false),
        ("url:http,https", json!("ftp://files.example.com"), false),
        ("url:http,https", json!("HTTPS://example.com"), true),
        ("uuid", json!("123e4567-e89b-12d3-a456-426614174000"), true),
        ("uuid", json!("not-a-uuid"), false),
        ("required_if:other,x", Value::Null, false),
        ("required_if:other,y", Value::Null, true),
        ("required_unless:other,x", Value::Null, true),
        ("required_unless:other,y", Value::Null, false),
        ("required_with:other", Value::Null, false),
        ("required_with:missing", Value::Null, true),
        ("required_without:missing", Value::Null, false),
        ("required_without:other", Value::Null, true),
        ("required_if_accepted:flag", Value::Null, false),
        ("required_if_accepted:other", Value::Null, true),
    ];
    let mut wrong = Vec::new();
    for (rule, value, expected) in table {
        if passes(value.clone(), rule).await != expected {
            wrong.push(format!(
                "{rule} on {value} should {}",
                if expected { "pass" } else { "fail" }
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[tokio::test]
async fn size_rules_read_numbers_strings_or_arrays_by_the_declared_type() {
    assert_eq!(
        errors_of(json!({ "n": "12" }), &[("n", "integer|max:10")]).await,
        bag(&[("n", &["The n field must not be greater than 10."])])
    );
    assert_eq!(
        errors_of(json!({ "t": ["a", "b"] }), &[("t", "array|max:1")]).await,
        bag(&[("t", &["The t field must not have more than 1 items."])])
    );
    // Without a numeric rule a JSON integer is measured as text: "10" has 2 characters.
    assert!(
        errors_of(json!({ "n": 10 }), &[("n", "max:3")])
            .await
            .is_empty()
    );
    assert_eq!(
        errors_of(json!({ "n": 10 }), &[("n", "numeric|max:3")]).await,
        bag(&[("n", &["The n field must not be greater than 3."])])
    );
}

#[tokio::test]
async fn messages_follow_laravel_lang_en() {
    let data = json!({ "type": "company", "a": "x", "c": "y", "first_name": "x" });
    let list = [
        ("company", "required_if:type,company"),
        ("b", "required_with:a"),
        ("c", "same:a"),
        ("a", "confirmed"),
        ("first_name", "min:3"),
    ];
    assert_eq!(
        errors_of(data, &list).await,
        bag(&[
            (
                "company",
                &["The company field is required when type is company."]
            ),
            ("b", &["The b field is required when a is present."]),
            ("c", &["The c field must match a."]),
            ("a", &["The a field confirmation does not match."]),
            (
                "first_name",
                &["The first name field must be at least 3 characters."]
            ),
        ])
    );
}

#[tokio::test]
async fn presence_and_markers() {
    for rules in ["present", "nullable|present"] {
        assert_eq!(
            errors_of(json!({}), &[("a", rules)]).await,
            bag(&[("a", &["The a field must be present."])])
        );
    }
    assert!(
        errors_of(json!({}), &[("a", "string|max:3")])
            .await
            .is_empty()
    );
    assert_eq!(
        errors_of(json!({ "a": null }), &[("a", "string")]).await,
        bag(&[("a", &["The a field must be a string."])])
    );
    assert!(
        errors_of(json!({ "a": null }), &[("a", "nullable|string")])
            .await
            .is_empty()
    );
    // A failed implicit rule stops the key; other failures accumulate.
    assert_eq!(
        errors_of(json!({}), &[("a", "required|min:3")]).await,
        bag(&[("a", &["The a field is required."])])
    );
    assert_eq!(
        errors_of(json!({ "a": "x" }), &[("a", "min:3")]).await,
        bag(&[("a", &["The a field must be at least 3 characters."])])
    );
    let both = validate(
        &obj(json!({ "a": "x" })),
        &[("a".into(), vec![Rule::min(3), Rule::regex(r"^\d+$")])],
    )
    .await;
    let Err(ValidationFailure::Invalid(errors)) = both else {
        panic!("expected errors")
    };
    assert_eq!(errors["a"].len(), 2);
    // sometimes skips an absent key; bail stops at the first failure.
    assert_eq!(
        run(json!({}), &[("name", "sometimes|required|string")])
            .await
            .unwrap(),
        Map::new()
    );
    assert_eq!(
        errors_of(json!({ "name": 5 }), &[("name", "bail|string|min:3")]).await["name"].len(),
        1
    );
    // filled lets an absent key through but not an empty one.
    assert!(errors_of(json!({}), &[("a", "filled")]).await.is_empty());
    assert!(
        !errors_of(json!({ "a": "  " }), &[("a", "filled")])
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn input_is_trimmed_and_empty_strings_become_null() {
    let data = json!({ "name": "  Ada  ", "blank": "   ", "password": " secret ", "zw": "\u{200b}x\u{feff}" });
    let validated = run(
        data,
        &[
            ("name", "required"),
            ("blank", "nullable"),
            ("password", "required"),
            ("zw", "required"),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        Value::Object(validated),
        json!({ "name": "Ada", "blank": null, "password": " secret ", "zw": "x" })
    );
    assert!(
        !errors_of(json!({ "name": "   " }), &[("name", "required")])
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn wildcards_expand_at_any_depth() {
    let data = json!({ "groups": [
        { "items": [{ "code": "a" }, { "code": "  " }] },
        { "items": [{ "code": null }] },
    ] });
    assert_eq!(
        errors_of(data, &[("groups.*.items.*.code", "required")]).await,
        bag(&[
            (
                "groups.0.items.1.code",
                &["The groups.0.items.1.code field is required."]
            ),
            (
                "groups.1.items.0.code",
                &["The groups.1.items.0.code field is required."]
            ),
        ])
    );
    let rows = json!({ "rows": [{ "h": "x" }, { "h": "" }] });
    assert_eq!(
        errors_of(rows, &[("rows", "array"), ("rows.*.h", "required")]).await,
        bag(&[("rows.1.h", &["The rows.1.h field is required."])])
    );
    // A trailing wildcard and an object container expand too.
    assert_eq!(
        errors_of(json!({ "tags": ["ok", 5] }), &[("tags.*", "string")]).await,
        bag(&[("tags.1", &["The tags.1 field must be a string."])])
    );
    assert_eq!(
        errors_of(
            json!({ "map": { "x": 1, "y": "s" } }),
            &[("map.*", "integer")]
        )
        .await,
        bag(&[("map.y", &["The map.y field must be an integer."])])
    );
    // No rows: nothing to check.
    assert!(
        errors_of(json!({ "rows": [] }), &[("rows.*.h", "required")])
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn distinct_compares_wildcard_siblings() {
    let errors = errors_of(
        json!({ "tags": ["php", "php", "go"] }),
        &[("tags.*", "distinct")],
    )
    .await;
    assert_eq!(errors.keys().collect::<Vec<_>>(), ["tags.0", "tags.1"]);
    assert!(
        !errors_of(json!({ "ids": [1, "1"] }), &[("ids.*", "distinct")])
            .await
            .is_empty()
    );
    assert!(
        errors_of(json!({ "ids": [1, "1"] }), &[("ids.*", "distinct:strict")])
            .await
            .is_empty()
    );
    assert!(
        !errors_of(
            json!({ "t": ["A", "a"] }),
            &[("t.*", "distinct:ignore_case")]
        )
        .await
        .is_empty()
    );
}

#[tokio::test]
async fn validated_data_keeps_declared_keys_only() {
    let ok = run(
        json!({ "rows": [{ "h": " x ", "evil": 1 }], "other": 1, "title": "t" }),
        &[("rows.*.h", "required"), ("title", "nullable")],
    )
    .await
    .unwrap();
    assert_eq!(
        Value::Object(ok),
        json!({ "rows": [{ "h": "x" }], "title": "t" })
    );
    // A key absent from the input stays absent from the validated data.
    let absent = run(json!({}), &[("title", "nullable")]).await.unwrap();
    assert!(absent.is_empty());
    // without_validation: the declared shape, values as normalized, rules not checked.
    let raw = obj(json!({ "rows": [{ "h": "", "evil": 1 }], "other": 1, "n": "x" }));
    let declared = Validator::new().declared_only(
        &raw,
        &entries(&[("rows.*.h", "required"), ("n", "integer")]),
    );
    assert_eq!(
        Value::Object(declared),
        json!({ "rows": [{ "h": null }], "n": "x" })
    );
}

#[tokio::test]
async fn unknown_rules_fail_closed() {
    for rule in ["date_format:Y-m-d", "mimes:png", "ulid"] {
        let failure = run(json!({ "a": "junk" }), &[("a", rule)])
            .await
            .unwrap_err();
        let ValidationFailure::Internal(ValidationEngineError::UnsupportedRule { rule: name, key }) =
            failure
        else {
            panic!("{rule}: expected an unsupported-rule error, got {failure:?}");
        };
        assert_eq!(key, "a");
        assert!(rule.starts_with(&name));
    }
    // A raw rule that does not parse is an internal error at validation time too.
    let malformed = validate(
        &obj(json!({ "a": 1 })),
        &[("a".into(), vec![Rule::from("min:abc")])],
    )
    .await;
    assert!(matches!(
        malformed,
        Err(ValidationFailure::Internal(
            ValidationEngineError::MalformedRule { .. }
        ))
    ));
    // Without a driver, unique/exists cannot decide either.
    let no_driver = run(json!({ "a": "x" }), &[("a", "unique:posts,title")]).await;
    assert!(matches!(
        no_driver,
        Err(ValidationFailure::Internal(
            ValidationEngineError::MissingDriver { .. }
        ))
    ));
}

#[tokio::test]
async fn host_rules_fill_the_gap() {
    let validator = Validator::new()
        .host_rule(
            "date_format",
            host_rule_fn(
                "The :attribute field must match the format :values.",
                |input| {
                    input.params == ["Y-m-d"]
                        && input.value.as_str().is_some_and(|s| {
                            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
                        })
                },
            ),
        )
        .host_rule("odd", OddRule);
    let list = entries(&[("d", "date_format:Y-m-d"), ("n", "odd")]);
    let ok = validator
        .validate(&obj(json!({ "d": "2026-01-02", "n": 3 })), &list)
        .await;
    assert!(ok.is_ok());
    let Err(ValidationFailure::Invalid(errors)) = validator
        .validate(&obj(json!({ "d": "junk", "n": 4 })), &list)
        .await
    else {
        panic!("expected errors")
    };
    assert_eq!(
        errors,
        bag(&[
            ("d", &["The d field must match the format Y-m-d."]),
            ("n", &["4 is even"]),
        ])
    );
    let broken = validator.validate(&obj(json!({ "n": "x" })), &list).await;
    assert!(matches!(
        broken,
        Err(ValidationFailure::Internal(
            ValidationEngineError::HostRule { .. }
        ))
    ));
}

struct OddRule;

#[async_trait]
impl HostRule for OddRule {
    async fn check(&self, input: HostRuleInput<'_>) -> Result<RuleOutcome, BoxError> {
        let n = input.value.as_i64().ok_or("not a number")?;
        Ok(if n % 2 == 1 {
            RuleOutcome::Pass
        } else {
            RuleOutcome::FailWith(format!("{n} is even"))
        })
    }
}

#[test]
fn regex_literals_compile_once_with_flags_and_lookaround() {
    let cases: [(&str, &str, bool); 9] = [
        ("/^abc$/i", "ABC", true),
        ("/^abc$/", "ABC", false),
        ("/^(?=.*\\d).+$/", "abc", false),
        ("/^(?=.*\\d).+$/", "abc1", true),
        ("#^a/b$#", "a/b", true),
        ("/^a\\/b$/", "a/b", true),
        ("/^a.b$/s", "a\nb", true),
        ("/^b$/m", "a\nb", true),
        ("{^x+$}u", "xx", true),
    ];
    for (literal, text, expected) in cases {
        let pattern = Pattern::new(literal).unwrap_or_else(|e| panic!("{literal}: {e}"));
        assert_eq!(
            pattern.is_match(text).unwrap(),
            expected,
            "{literal} on {text:?}"
        );
    }
    assert_eq!(Pattern::new("/^a$/i").unwrap().bare(), "^a$");
    for bad in ["", "abc", "/unterminated", "/(/", "/x/Q"] {
        assert!(Pattern::new(bad).is_err(), "{bad} should not compile");
    }
}

#[tokio::test]
async fn regex_rules_reject_instead_of_skipping() {
    assert!(!passes_rules(json!("abc"), vec![Rule::regex(r"^(?=.*\d).+$")]).await);
    assert!(passes_rules(json!("ABC"), vec![Rule::regex("/^[a-z]+$/i")]).await);
    assert!(Rule::try_regex("(").is_err());
    assert!(Rule::try_parse("regex:/(/").is_err());
    let caught = std::panic::catch_unwind(|| Rule::regex("("));
    assert!(caught.is_err(), "an invalid pattern is an authoring error");
}

#[test]
fn typed_rules_round_trip_through_parse_without_loss() {
    let list =
        "required|in:a,b|min:3|max:2.5|required_if:kind,x,y|unique:posts,slug,7".into_rules("f");
    assert_eq!(
        list,
        vec![
            Rule::Required,
            Rule::is_in(["a", "b"]),
            Rule::Min(3.0),
            Rule::Max(2.5),
            Rule::RequiredIf {
                field: "kind".into(),
                values: vec!["x".into(), "y".into()]
            },
            Rule::Unique {
                table: "posts".into(),
                column: "slug".into(),
                ignore: Some("7".into())
            },
        ]
    );
    assert_eq!(Rule::parse("in:\"a,b\",c"), Rule::is_in(["a,b", "c"]));
    assert_eq!(
        Rule::parse("date_format:Y-m-d"),
        Rule::Host {
            name: "date_format".into(),
            params: vec!["Y-m-d".into()]
        }
    );
    for bad in [
        "min:abc",
        "between:1",
        "required:x",
        "unique:posts",
        "required_if:a",
    ] {
        assert!(Rule::try_parse(bad).is_err(), "{bad} should be malformed");
    }
}

#[tokio::test]
async fn in_values_with_commas_stay_typed() {
    let rules = vec![Rule::is_in(["a,b", "c"])];
    assert!(passes_rules(json!("a,b"), rules.clone()).await);
    assert!(!passes_rules(json!("a"), rules).await);
}

#[test]
fn constraints_come_from_typed_rules() {
    let rules = vec![
        Rule::Required,
        Rule::Email,
        Rule::min(3),
        Rule::max(2.5),
        Rule::is_in(["a,b", "c"]),
        Rule::regex("/^x$/i"),
        Rule::Unique {
            table: "t".into(),
            column: "c".into(),
            ignore: None,
        },
    ];
    assert_eq!(
        Value::Object(crate::dsl::rules::to_constraints(&rules)),
        json!({ "required": true, "email": true, "min": 3, "max": 2.5, "in": ["a,b", "c"], "regex": "^x$" })
    );
}

fn posts() -> InMemoryDriver {
    InMemoryDriver::new().with_table(
        "posts",
        vec![
            obj(json!({ "id": 1, "title": "Alpha" })),
            obj(json!({ "id": 2, "title": "Beta" })),
        ],
    )
}

#[tokio::test]
async fn unique_and_exists_query_the_driver() {
    let driver = posts();
    let validator = Validator::new().driver(&driver);
    let check = |data: Value, list: &'static [(&'static str, &'static str)]| {
        let validator = validator.clone();
        async move { validator.validate(&obj(data), &entries(list)).await }
    };
    let Err(ValidationFailure::Invalid(errors)) = check(
        json!({ "title": "Alpha", "post_id": 99 }),
        &[
            ("title", "unique:posts,title"),
            ("post_id", "exists:posts,id"),
        ],
    )
    .await
    else {
        panic!("expected errors")
    };
    assert_eq!(
        errors,
        bag(&[
            ("title", &["The title has already been taken."]),
            ("post_id", &["The selected post id is invalid."]),
        ])
    );
    assert!(
        check(
            json!({ "title": "Alpha", "post_id": 2 }),
            &[
                ("title", "unique:posts,title,1"),
                ("post_id", "exists:posts,id")
            ],
        )
        .await
        .is_ok()
    );
    assert!(
        check(
            json!({ "title": "Gamma" }),
            &[("title", "unique:posts,title")]
        )
        .await
        .is_ok()
    );
}

struct FailingDriver;

#[async_trait]
impl QueryDriver for FailingDriver {
    async fn query(
        &self,
        _source: &TableSource,
        _query: &TableQuery,
    ) -> Result<QueryResult, DriverError> {
        Err(DriverError::Unsupported("connection refused".into()))
    }

    async fn update_row(
        &self,
        _: &TableSource,
        _: &Value,
        _: &Map<String, Value>,
    ) -> Result<(), DriverError> {
        Err(DriverError::Unsupported("read-only".into()))
    }
}

#[tokio::test]
async fn driver_errors_are_internal_not_a_pass() {
    let driver = FailingDriver;
    for rule in ["unique:posts,title", "exists:posts,title"] {
        let outcome = Validator::new()
            .driver(&driver)
            .validate(&obj(json!({ "title": "x" })), &entries(&[("title", rule)]))
            .await;
        let Err(ValidationFailure::Internal(ValidationEngineError::Driver {
            source, table, ..
        })) = outcome
        else {
            panic!("{rule}: expected a driver error, got {outcome:?}");
        };
        assert_eq!(
            (source.to_string(), table.as_str()),
            ("unsupported query: connection refused".to_string(), "posts")
        );
    }
    let as_admin_error: AdminError =
        ValidationFailure::Internal(ValidationEngineError::MissingDriver {
            rule: "unique".into(),
            key: "a".into(),
        })
        .into();
    assert_eq!(as_admin_error.status_code(), 500);
    assert_eq!(
        AdminError::from(ValidationFailure::Invalid(bag(&[]))).status_code(),
        422
    );
}

#[test]
fn shared_driver_handle_is_usable() {
    let driver: Arc<dyn QueryDriver> = Arc::new(posts());
    let _ = Validator::new().driver(driver.as_ref());
}

/// Laravel compares `multiple_of` in exact decimals (BigDecimal), so a price of 19.99 is a
/// multiple of 0.01 whether it comes as a string or a JSON number.
#[tokio::test]
async fn multiple_of_is_exact_for_decimal_steps() {
    for value in [
        json!("19.99"),
        json!(19.99),
        json!("0.3"),
        json!(0.3),
        json!(10),
        json!("-4.5"),
        json!("1e2"),
    ] {
        assert!(passes(value.clone(), "multiple_of:0.01").await, "{value}");
    }
    for value in [json!("19.995"), json!(0.001), json!("abc")] {
        assert_eq!(
            errors_of(json!({ "price": value }), &[("price", "multiple_of:0.01")]).await,
            bag(&[("price", &["The price field must be a multiple of 0.01."])]),
        );
    }
    assert!(!passes(json!(5), "multiple_of:0").await);
}

/// `decimal:min[,max]` counts the digits after the point as written, like Laravel.
#[tokio::test]
async fn decimal_rule_counts_places() {
    for (rule, value) in [
        ("decimal:2", json!("19.99")),
        ("decimal:2", json!("-0.10")),
        ("decimal:2", json!(19.99)),
        ("decimal:0,2", json!("19")),
        ("decimal:0,2", json!("19.9")),
        ("decimal:0,2", json!("+.5")),
        ("decimal:0,2", json!(20)),
        ("decimal:1,3", json!("1.555")),
    ] {
        assert!(passes(value.clone(), rule).await, "{rule} {value}");
    }
    assert_eq!(
        errors_of(json!({ "price": "19.9" }), &[("price", "decimal:2")]).await,
        bag(&[("price", &["The price field must have 2 decimal places."])]),
    );
    for value in [json!("19.999"), json!("abc"), json!("1e3")] {
        assert_eq!(
            errors_of(json!({ "price": value }), &[("price", "decimal:0,2")]).await,
            bag(&[("price", &["The price field must have 0-2 decimal places."])]),
        );
    }
    assert_eq!(Rule::parse("decimal:0,2"), Rule::Decimal(0, Some(2)));
    assert_eq!(Rule::Decimal(2, None).params(), vec!["2".to_string()]);
    assert!(Rule::try_parse("decimal:a").is_err());
}

/// A daterange's end may not come before its start; the message reads as
/// after_or_equal of the start (DaterangeOrder.php).
#[tokio::test]
async fn a_daterange_out_of_order_fails_as_after_or_equal_of_its_start() {
    let rules = &[("period", "nullable|daterange_order")];
    let out_of_order = errors_of(
        json!({ "period": { "from": "2026-12-05", "to": "2026-12-01" } }),
        rules,
    )
    .await;
    assert_eq!(
        out_of_order,
        bag(&[(
            "period",
            &["The period field must be a date after or equal to 2026-12-05."]
        )])
    );
    for ok in [
        json!({ "from": "2026-12-01", "to": "2026-12-05" }),
        json!({ "from": "2026-12-01", "to": null }),
        Value::Null,
    ] {
        assert!(run(json!({ "period": ok }), rules).await.is_ok());
    }
}
