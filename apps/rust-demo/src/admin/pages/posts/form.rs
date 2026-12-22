//! The fields the create and edit forms share (as `Concerns/PostFormFields.php`), and the
//! typed input they save.

use laravel::model::{Fill, create};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

use crate::admin::input::{opt_date, opt_id, opt_text};
use crate::lexical;
use crate::models::{Post, PostStatus, User};

/// What the post form saves: only these columns can be written from it.
#[derive(Debug, Deserialize, Fill)]
#[fills(Post)]
pub struct PostInput {
    pub title: String,
    #[serde(default, deserialize_with = "opt_text")]
    pub intro: Option<String>,
    pub slug: String,
    #[serde(default)]
    pub body: Option<Value>,
    pub status: PostStatus,
    #[serde(default)]
    pub published: bool,
    #[serde(default, deserialize_with = "opt_date")]
    pub published_at: Option<Date>,
    #[serde(default)]
    pub views: i64,
    #[serde(default, deserialize_with = "opt_id")]
    pub author_id: Option<i64>,
    #[serde(default)]
    pub sections: Option<Value>,
    #[serde(default, deserialize_with = "opt_text")]
    pub color: Option<String>,
}

impl PostInput {
    /// The input when `status` and `published` agree; a published status with the toggle
    /// off (or the reverse) is a validation error on `published`.
    pub fn agreeing(self) -> Result<Self, AdminError> {
        if (self.status == PostStatus::Published) != self.published {
            return Err(AdminError::Validation(ValidationErrors::from([(
                "published".to_string(),
                vec!["Published must match the status.".to_string()],
            )])));
        }
        Ok(self)
    }
}

/// The name a new author is created with from the author picker.
#[derive(Debug, Deserialize)]
struct NewAuthor {
    name: String,
}

/// Creates a user from the author picker's mini-form; it signs in only after a password reset.
async fn create_author(input: NewAuthor) -> Result<Value, AdminError> {
    let suffix = laravel::str::random(8).to_lowercase();
    let email = format!("{}-{suffix}@placeholder.local", input.name.slug());
    let password = laravel::str::random(40);
    let user = create!(User {
        name: &input.name,
        email: &email,
        password: &password,
        role: "author",
        ..
    })
    .await?;
    Ok(json!({ "value": user.id, "label": user.name }))
}

/// The form record of a new post.
pub fn empty_record() -> Value {
    json!({
        "title": "", "intro": "", "slug": "", "body": lexical::text(""),
        "status": "draft", "published": false, "published_at": null, "views": 0,
        "author_id": null, "sections": [], "color": null,
    })
}

/// A post as the form edits it (dates as `YYYY-MM-DD`).
pub fn record(post: &Post) -> Map<String, Value> {
    let Ok(Value::Object(mut record)) = serde_json::to_value(post) else {
        return Map::new();
    };
    record.insert(
        "published_at".into(),
        post.published_at
            .map_or(Value::Null, |d| json!(d.to_string())),
    );
    record.insert(
        "body".into(),
        post.body.clone().unwrap_or_else(|| lexical::text("")),
    );
    record.insert(
        "sections".into(),
        post.sections.clone().unwrap_or(json!([])),
    );
    record
}

/// `unique:posts,slug` for a new post, ignoring `ignore` on edit.
pub fn slug_unique(ignore: Option<i64>) -> String {
    match ignore {
        Some(id) => format!("unique:posts,slug,{id}"),
        None => "unique:posts,slug".into(),
    }
}

pub fn sections(s: &S, slug_unique: String) -> Vec<FormChild> {
    tbtop_admin::form_children![
        s.section().title("Post").schema((
            s.text("title").label("Title").required().max(200),
            s.text("intro").label("Intro").nullable().max(255),
            s.slug("slug")
                .label("Slug")
                .from_field("title")
                .required()
                .max(200)
                .rule(Rule::regex(r"^[a-z0-9-]+$"))
                .rules(slug_unique.as_str())
                .helper_text("Auto-generated from the title. Lowercase letters and hyphens only.")
                .tooltip("This appears in the post URL, e.g. /posts/my-post-slug."),
            s.richtext("body")
                .label("Body")
                .placeholder("Write something…")
                .embeds([Embed::new("callout")
                    .label("Callout")
                    .icon("info")
                    .summary("title")
                    .fields(fields![
                        s.text("title").label("Title").required(),
                        s.textarea("text").label("Text"),
                    ])]),
        )),
        s.section().title("Publishing").schema((
            s.select("status")
                .label("Status")
                .options([
                    FieldOption::new("draft", "Draft"),
                    FieldOption::new("published", "Published"),
                ])
                .required()
                .rule(Rule::is_in(["draft", "published"])),
            s.boolean("published").label("Published"),
            s.date("published_at")
                .label("Published at")
                .nullable()
                .rule(Rule::Date)
                .hidden_if(Cond::equals("published", false)),
            s.number("views")
                .label("Views")
                .required()
                .integer()
                .min(0)
                .rules("min:0"),
            s.colorpicker("color").label("Color").nullable(),
            s.relation("author_id")
                .label("Author")
                .query(|_| User::query())
                .label_key("name")
                .searchable()
                .nullable()
                .rules("exists:users,id")
                .creatable(
                    [s.text("name").label("Name").required().max(255)],
                    create_author
                ),
        )),
        s.section().title("Sections").schema((s
            .repeater("sections")
            .label("Sections")
            .max_items(10)
            .nullable()
            .rule(Rule::Array)
            .fields(fields![
                s.text("heading").label("Heading").required(),
                s.textarea("body").label("Body"),
                s.select("type").label("Type").options([
                    FieldOption::new("text", "Text"),
                    FieldOption::new("link", "Link"),
                ]),
                s.text("url")
                    .label("URL")
                    .url()
                    .hidden_if(Cond::not_equals("type", "link")),
            ]),)),
    ]
}
