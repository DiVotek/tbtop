use laravel::db::seeder;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::lexical;
use crate::models::{Post, PostStatus, User};

/// One seeded post; `published_days_ago` is `None` for a draft.
struct Seed {
    title: &'static str,
    slug: &'static str,
    intro: Option<&'static str>,
    published_days_ago: Option<i64>,
    views: i64,
    color: Option<&'static str>,
    sections: Option<Value>,
}

const fn seed(title: &'static str, slug: &'static str, days: Option<i64>, views: i64) -> Seed {
    Seed {
        title,
        slug,
        intro: None,
        published_days_ago: days,
        views,
        color: None,
        sections: None,
    }
}

fn seeds() -> Vec<Seed> {
    vec![
        Seed {
            intro: Some("First post"),
            color: Some("#2563eb"),
            sections: Some(
                json!([{ "heading": "Welcome", "body": "Welcome to the demo.", "type": "text" }]),
            ),
            ..seed("Hello Tabletop", "hello-tabletop", Some(150), 320)
        },
        Seed {
            intro: Some("How the structure DSL works"),
            color: Some("#16a34a"),
            ..seed(
                "Designing the admin DSL",
                "designing-the-admin-dsl",
                Some(120),
                210,
            )
        },
        seed("Server-driven forms", "server-driven-forms", Some(110), 95),
        seed("Charts and dashboards", "charts-and-dashboards", None, 12),
        Seed {
            color: Some("#f59e0b"),
            sections: Some(json!([
                { "heading": "Row actions", "body": "Edit and delete.", "type": "text" },
                { "heading": "Bulk actions", "body": "Selection-driven.", "type": "text" },
            ])),
            ..seed(
                "Table actions in depth",
                "table-actions-in-depth",
                Some(60),
                540,
            )
        },
        seed("Validation round-trips", "validation-round-trips", None, 7),
        seed(
            "Inertia under the hood",
            "inertia-under-the-hood",
            Some(30),
            130,
        ),
        Seed {
            intro: Some("What lands next"),
            ..seed(
                "Roadmap: relations and uploads",
                "roadmap-relations-and-uploads",
                None,
                41,
            )
        },
    ]
}

/// A body with a declared `callout` embed between paragraphs.
fn body_with_embed() -> Value {
    lexical::document([
        lexical::paragraph("Blocks sit between paragraphs."),
        lexical::embed(
            "3f6c0f7e-8d2a-4c1b-9e5f-1a2b3c4d5e6f",
            "callout",
            json!({ "title": "Heads up", "text": "Click the card to edit it." }),
        ),
        lexical::paragraph("Callouts are declared by the body field's embeds."),
    ])
}

#[seeder]
pub async fn posts() -> laravel::Result<()> {
    super::users().await?;
    let author = User::query()
        .filter(User::email.eq("admin@admin.com"))
        .first_or_fail()
        .await?;
    let today: Date = laravel::time::today();
    for (position, seed) in (0_i64..).zip(seeds()) {
        if Post::query()
            .filter(Post::slug.eq(seed.slug))
            .exists()
            .await?
        {
            continue;
        }
        let published = seed.published_days_ago.is_some();
        let mut create = Post::create()
            .title(seed.title)
            .slug(seed.slug)
            .intro(seed.intro)
            .body(if position == 1 {
                body_with_embed()
            } else {
                lexical::text(seed.title)
            })
            .status(if published {
                PostStatus::Published
            } else {
                PostStatus::Draft
            })
            .published(published)
            .views(seed.views)
            .sort_order(position)
            .color(seed.color)
            .sections(seed.sections)
            .author(&author);
        if let Some(days) = seed.published_days_ago {
            create = create.published_at(today.checked_sub(days.days())?);
        }
        create.await?;
    }
    Ok(())
}
