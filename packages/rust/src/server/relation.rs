//! Values a table reads through a relation of its source (`author.name` on a posts table): the
//! relation as data — related table, the two key columns — that a [`QueryDriver`] loads, sorts
//! and searches by.
//!
//! [`QueryDriver`]: super::QueryDriver

/// Which side of a [`RelationLink`] holds the foreign key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RelationKind {
    /// The source's row holds the foreign key (`posts.author_id` → `users.id`).
    BelongsTo,
    /// The related row holds the foreign key (`users.id` ← `profiles.user_id`); one related
    /// row is read, as the relation has at most one.
    HasOne,
}

/// How a table's source reaches one related row: the related table, the column of the source
/// and the column of the related table that hold the same value.
///
/// `Column::related(Post::author, User::name)` reads it from the `#[model]`s; build one by
/// hand for a `has_one` or a `belongs_to` with a custom `owner_key`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RelationLink {
    name: String,
    kind: RelationKind,
    table: String,
    related_key: String,
    parent_key: String,
}

impl RelationLink {
    /// A `belongs_to` named `name`: the source's `foreign_key` holds the related `table`'s
    /// `owner_key` (`RelationLink::belongs_to("author", "users", "author_id", "id")`).
    #[must_use]
    pub fn belongs_to(
        name: impl Into<String>,
        table: impl Into<String>,
        foreign_key: impl Into<String>,
        owner_key: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            kind: RelationKind::BelongsTo,
            table: table.into(),
            related_key: owner_key.into(),
            parent_key: foreign_key.into(),
        }
    }

    /// A `has_one` named `name`: the related `table`'s `foreign_key` holds the source's
    /// `local_key` (`RelationLink::has_one("profile", "profiles", "user_id", "id")`).
    #[must_use]
    pub fn has_one(
        name: impl Into<String>,
        table: impl Into<String>,
        foreign_key: impl Into<String>,
        local_key: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            kind: RelationKind::HasOne,
            table: table.into(),
            related_key: foreign_key.into(),
            parent_key: local_key.into(),
        }
    }

    /// The `#[belongs_to]` relation `relation` of `#[model]` `M`, read from the models'
    /// metadata: the related model's table and key, and the foreign key column the relation
    /// sets.
    ///
    /// # Panics
    /// When `relation` is not a `#[belongs_to]` relation `#[model]` generated, or the relation
    /// has a `filter` (its rows would differ from the table's): declare those with
    /// [`belongs_to`](Self::belongs_to) / [`has_one`](Self::has_one). The related model's key
    /// stands for the owner key, so a `#[belongs_to(owner_key = ..)]` needs
    /// [`belongs_to`](Self::belongs_to) too.
    #[cfg(any(feature = "database", test))]
    #[track_caller]
    pub fn of<M, R>(relation: R) -> Self
    where
        M: laravel::model::Model,
        R: laravel::model::Relation<M>,
    {
        // `__relation` is how `laravel::model` itself names a relation method; it panics for a
        // function `#[model]` didn't generate.
        let found = relation.__relation();
        let qualified = found.name();
        let name = qualified.rsplit("::").next().unwrap_or(qualified);
        assert!(
            found.condition().is_none(),
            "`{qualified}` has a `filter`: a relation column reads every related row; declare \
             it with `RelationLink::belongs_to`"
        );
        let Some(foreign_key) = M::META
            .columns
            .iter()
            .find(|column| column.relations.contains(&name))
        else {
            panic!(
                "`{qualified}` is not a `#[belongs_to]` relation: declare it with \
                 `RelationLink::has_one` and `Column::related_via`"
            );
        };
        let related = &<R::Related as laravel::model::Model>::META;
        Self::belongs_to(name, related.table, foreign_key.name, related.key.name())
    }

    /// The relation's name (`author`), the first segment of its columns' row keys.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Which side holds the foreign key.
    #[must_use]
    pub fn kind(&self) -> RelationKind {
        self.kind
    }

    /// The related table.
    #[must_use]
    pub fn table(&self) -> &str {
        &self.table
    }

    /// The related table's column matched against [`parent_key`](Self::parent_key): the owner
    /// key of a `belongs_to`, the foreign key of a `has_one`.
    #[must_use]
    pub fn related_key(&self) -> &str {
        &self.related_key
    }

    /// The source's column matched against [`related_key`](Self::related_key): the foreign key
    /// of a `belongs_to`, the local key of a `has_one`. A driver selects it to load the
    /// relation.
    #[must_use]
    pub fn parent_key(&self) -> &str {
        &self.parent_key
    }
}

/// One column of a related row, read under the row key `{relation}.{column}` (`author.name`),
/// the flat key the client reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelatedField {
    key: String,
    link: RelationLink,
    column: String,
}

impl RelatedField {
    /// `column` of the row `link` reaches.
    #[must_use]
    pub fn new(link: RelationLink, column: impl Into<String>) -> Self {
        let column = column.into();
        Self {
            key: format!("{}.{column}", link.name),
            link,
            column,
        }
    }

    /// The row key the value is read under (`author.name`).
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The relation the value is read through.
    #[must_use]
    pub fn link(&self) -> &RelationLink {
        &self.link
    }

    /// The related table's column.
    #[must_use]
    pub fn column(&self) -> &str {
        &self.column
    }
}
