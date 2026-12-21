//! DSL-level behaviour: condition wire shapes, typed vocabularies, and the page walk.

use serde_json::json;
use tbtop_admin::prelude::*;

#[test]
fn conditions_serialize_to_the_schema_shapes() {
    let cond = Cond::all([
        Cond::equals("status", "draft"),
        Cond::is_in("type", ["a", "b"]),
        !Cond::empty("title"),
        Cond::server(),
    ]);
    assert_eq!(
        cond.into_value(),
        json!({
            "op": "all",
            "conds": [
                { "op": "eq", "field": "status", "value": "draft" },
                { "op": "in", "field": "type", "value": ["a", "b"] },
                { "op": "not", "cond": { "op": "empty", "field": "title" } },
                { "op": "server" },
            ],
        })
    );
}

#[test]
fn shorthand_operators_parse_into_typed_comparisons() {
    let op: CmpOp = "not in".parse().expect("known operator");
    assert_eq!(
        Cond::compare("role", op, "guest").into_value(),
        json!({ "op": "notIn", "field": "role", "value": ["guest"] })
    );
    assert!("~=".parse::<CmpOp>().is_err());
}

#[test]
fn conditions_round_trip_through_serde() {
    let cond = Cond::any([Cond::gt("age", 18), Cond::truthy("admin")]);
    let back: Cond = serde_json::from_value(cond.clone().into_value()).expect("deserialize");
    assert_eq!(back, cond);
}

#[test]
fn effect_levels_are_typed() {
    let effects = Effects::new()
        .notify_level("Careful", NotifyLevel::Warning)
        .halt_modal("Nope");
    assert_eq!(
        effects.to_value(),
        json!([
            { "kind": "notify", "message": "Careful", "level": "warning" },
            { "kind": "haltModal", "message": "Nope", "level": "error" },
        ])
    );
}

#[test]
fn numeric_bounds_are_options_and_length_bounds_are_rules() {
    let s = S::new();
    let slider = s.slider("volume").min(0).max(10).into_node().to_value();
    assert_eq!(slider["options"]["min"], 0);
    assert_eq!(slider["options"]["max"], 10);

    let text = s.text("title").min(3).into_node().to_value();
    assert!(text["options"].get("min").is_none());
    assert_eq!(text["options"]["constraints"]["min"], 3);

    let slug = s.slug("slug").max(200).into_node().to_value();
    assert_eq!(slug["options"]["constraints"]["max"], 200);
}

#[test]
fn a_dependent_field_declares_what_it_does_while_its_parent_is_empty() {
    let s = S::new();
    let user = s
        .relation("user_id")
        .depends_on(["city_id"])
        .when_parent_empty(WhenParentEmpty::Empty)
        .into_node()
        .to_value();
    assert_eq!(user["options"]["dependsOn"], json!(["city_id"]));
    assert_eq!(user["options"]["whenParentEmpty"], "empty");
}

#[test]
#[should_panic(expected = "column count must be within 1..=8")]
fn column_counts_outside_the_schema_range_are_rejected() {
    let _ = ColumnsSpec::from(9);
}

#[test]
fn the_page_walk_finds_builders_nested_in_tables_and_modals() {
    let ctx = RenderContext::default();
    ctx.define_ability("never", |_, _| false);
    let s = S::with_context(ctx);

    let edit_form = s.form(
        "editPost",
        s.grid(2).schema([s
            .select("author")
            .options_using(|_, _| async { Ok(Vec::new()) })
            .into_node()]),
    );
    let page = s.stack((
        s.table("posts").row_actions([
            s.action("edit")
                .modal("Edit", Some(edit_form.into_node()), None)
                .on_row(|_: RowCtx| async { Ok(Effects::new()) }),
            s.action("purge")
                .authorize("never")
                .on_row(|_: RowCtx| async { Ok(Effects::new()) }),
            s.action("hidden")
                .when(false)
                .on_row(|_: RowCtx| async { Ok(Effects::new()) }),
        ]),
        s.stat("Posts").value(3),
    ));

    let wire = page.to_value();
    let row_actions = &wire["options"]["children"][0]["options"]["rowActions"];
    assert_eq!(row_actions.as_array().map(Vec::len), Some(1));

    let registry = PageRegistry::collect(&page);
    assert!(registry.table("posts").is_some());
    assert!(registry.action("edit").is_some());
    assert!(registry.form("editPost").is_some());
    assert!(
        registry
            .field("author")
            .is_some_and(|f| f.options_query.is_some())
    );
    assert!(registry.stat("Posts").is_some());
    // Denied by a gate: off the wire, but resolvable so the endpoint answers 403.
    assert!(registry.action("purge").is_some());
    // Excluded with `when(false)`: gone.
    assert!(registry.action("hidden").is_none());
}

#[test]
fn form_rules_include_fields_nested_in_layout() {
    let s = S::new();
    let form = s.form(
        "profile",
        (
            s.text("name").required(),
            s.section().title("Contact").schema(s.text("email").email()),
            s.repeater("links").fields(fields![s.text("url").url()]),
        ),
    );
    let paths: Vec<String> = form
        .field_rule_entries(&ContentLocales::default())
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    // The rule-less repeater itself gets the `nullable` baseline.
    assert_eq!(paths, ["name", "email", "links", "links.*.url"]);
}

#[test]
fn a_renamed_field_keeps_everything_but_its_name() {
    let s = S::new();
    let field = s
        .text("title")
        .label("Title")
        .translatable()
        .required()
        .renamed("block_7_title");
    let node = field.clone().into_node().to_value();
    assert_eq!(field.name(), "block_7_title");
    assert_eq!(node["name"], json!("block_7_title"));
    assert_eq!(node["options"]["label"], json!("Title"));
    assert_eq!(node["options"]["translatable"], json!(true));
    assert!(!field.field_rules().is_empty());
}

#[tokio::test]
async fn a_custom_field_answers_its_own_options() {
    let field = FieldBuilder::custom("link", "target").options_using(|search, _| async move {
        Ok(vec![FieldOption::new("1", format!("found {search}"))])
    });
    let options = field.options_query.as_ref().expect("options closure");
    let found = options((String::from("home"), serde_json::Map::new()))
        .await
        .unwrap();
    assert_eq!(found[0].label, "found home");
}

#[test]
fn a_select_with_server_options_is_marked_async_on_the_wire() {
    let s = S::new();
    let using = s
        .select("tag")
        .options_using(|_, _| async { Ok(vec![]) })
        .into_node();
    let erased: FieldBuilder = s.select("tag").multiple().into();
    let erased = erased
        .options_using(|_, _| async { Ok(vec![]) })
        .into_node();
    let fixed = s
        .select("tag")
        .options([FieldOption::new("a", "A")])
        .into_node();
    let custom = FieldBuilder::custom("link", "target")
        .options_using(|_, _| async { Ok(vec![]) })
        .into_node();
    assert_eq!(using.options.get("async"), Some(&serde_json::json!(true)));
    assert_eq!(erased.options.get("async"), Some(&serde_json::json!(true)));
    assert_eq!(fixed.options.get("async"), None);
    assert_eq!(
        custom.options.get("async"),
        None,
        "a custom kind fetches on its own terms"
    );
}

#[tokio::test]
async fn a_custom_field_resolves_its_stored_values_on_load() {
    let field = FieldBuilder::custom("link", "target").on_load(|values, _| async move {
        Ok(values
            .iter()
            .map(|v| FieldOption::new(v.to_string(), "Home"))
            .collect())
    });
    let load = field.options_load.as_ref().expect("load closure");
    let found = load((vec![json!(1)], serde_json::Map::new()))
        .await
        .unwrap();
    assert_eq!(found[0].label, "Home");
}

#[test]
fn a_field_default_seeds_a_form_record_that_has_no_value_for_it() {
    let s = S::new();
    let form = s
        .form(
            "f",
            s.stack((
                s.select("status")
                    .options([FieldOption::new("301", "301")])
                    .default_value("301"),
                s.text("from").default_value("x"),
                s.text("to"),
            )),
        )
        .record(json!({ "from": "kept" }));

    assert_eq!(
        serde_json::Value::Object(form.seeded_record()),
        json!({ "from": "kept", "status": "301" })
    );
}

#[test]
fn a_field_dropped_by_when_false_seeds_nothing() {
    let s = S::new();
    let form = s.form(
        "f",
        (
            s.text("direct").default_value("x").when(false),
            s.stack((s.text("nested").default_value("y").when(false),)),
            s.stack((s.text("hidden_parent").default_value("z"),))
                .when(false),
            s.text("kept").default_value("k"),
        ),
    );

    assert_eq!(
        serde_json::Value::Object(form.seeded_record()),
        json!({ "kept": "k" })
    );
}

#[test]
fn a_repeater_seeds_its_default_rows_padded_to_default_items() {
    let s = S::new();
    let form = s.form(
        "f",
        (
            s.repeater("faq")
                .fields([s.text("q")])
                .default_value(json!([{ "q": "Why?" }]))
                .default_items(3),
            s.repeater("blank").fields([s.text("q")]).default_items(2),
            s.repeater("none").fields([s.text("q")]),
        ),
    );

    assert_eq!(
        serde_json::Value::Object(form.seeded_record()),
        json!({ "faq": [{ "q": "Why?" }, {}, {}], "blank": [{}, {}] })
    );
}

#[test]
fn a_live_region_first_renders_from_the_seeded_record() {
    let s = S::new();
    let form = s.form(
        "f",
        vec![
            FormChild::from(s.text("title").default_value("Hello")),
            FormChild::from(
                s.live_region("preview")
                    .depends_on(["title"])
                    .render(|deps| {
                        let title = deps
                            .get("title")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("none");
                        vec![S::new().display_text(title)]
                    }),
            ),
        ],
    );

    let wire = form.into_node().to_value();
    let region = &wire["options"]["children"][1]["options"];
    assert_eq!(region["initialDeps"], json!({ "title": "Hello" }));
    assert_eq!(region["initial"][0]["options"]["content"], json!("Hello"));
}

#[test]
fn media_collapsible_and_collapsed_ship_as_options() {
    let s = S::new();
    let open = s.media("gallery").collapsible().into_node().to_value();
    assert_eq!(open["options"]["collapsible"], json!(true));
    assert!(open["options"].get("collapsed").is_none());
    let folded = s.media("gallery").collapsed().into_node().to_value();
    assert_eq!(folded["options"]["collapsed"], json!(true));
}

#[test]
fn richtext_images_ship_as_an_option() {
    let s = S::new();
    let on = s.richtext("body").images().into_node().to_value();
    assert_eq!(on["options"]["images"], json!(true));
    let off = s.richtext("body").into_node().to_value();
    assert!(off["options"].get("images").is_none());
}

fn delete_action(s: &S, name: &str) -> ActionBuilder {
    s.action(name)
        .on_row(|_: RowCtx| async { Ok(Effects::new()) })
}

// #489: endpoints resolve builders by name alone, so two tables with a
// same-named Delete would run one handler with the other's row ids.
#[test]
fn two_tables_with_a_same_named_server_action_report_a_duplicate() {
    let s = S::new();
    let page = s.stack((
        s.table("posts").row_actions([delete_action(&s, "delete")]),
        s.table("pages").row_actions([delete_action(&s, "delete")]),
    ));
    let duplicate = PageRegistry::collect(&page).duplicate();
    assert!(
        duplicate
            .as_deref()
            .is_some_and(|m| m.starts_with("Duplicate action name \"delete\" on one page")),
        "{duplicate:?}"
    );
}

#[test]
fn distinct_action_names_resolve_to_their_own_builders() {
    let s = S::new();
    let page = s.stack((
        s.table("posts").row_actions([delete_action(&s, "delete")]),
        s.table("pages")
            .row_actions([delete_action(&s, "delete-page")]),
    ));
    let registry = PageRegistry::collect(&page);
    assert_eq!(registry.duplicate(), None);
    assert_eq!(
        registry.action("delete-page").map(|a| a.name.as_str()),
        Some("delete-page")
    );
}

#[test]
fn duplicate_tables_forms_stats_and_charts_are_reported() {
    let s = S::new();
    for (kind, page) in [
        ("table", s.stack((s.table("posts"), s.table("posts")))),
        (
            "form",
            s.stack((s.form("edit", s.text("a")), s.form("edit", s.text("b")))),
        ),
        (
            "stat",
            s.stack((s.stat("Posts").value(1), s.stat("Posts").value(2))),
        ),
    ] {
        let duplicate = PageRegistry::collect(&page).duplicate().unwrap_or_default();
        assert!(
            duplicate.starts_with(&format!("Duplicate {kind} name")),
            "{kind}: {duplicate}"
        );
    }
}

#[test]
fn links_and_submits_may_repeat_and_excluded_nodes_never_clash() {
    let s = S::new();
    let page = s.stack((
        s.action("cancel").url("/admin/posts"),
        s.action("cancel").url("/admin/posts"),
        s.action("save").submit(),
        s.action("save").submit(),
        s.export_action("posts"),
        export_action("posts-selected"),
        s.table("posts"),
        s.table("posts").when(false),
        delete_action(&s, "delete"),
        delete_action(&s, "delete").when(false),
    ));
    assert_eq!(PageRegistry::collect(&page).duplicate(), None);
}
