//! Relation columns: a column of a related row (`author.name`), loaded, sorted and searched
//! by the table's driver.

use super::Column;
use crate::server::{RelatedField, RelationLink};

impl Column {
    /// A column showing `column` of the row `relation` reaches, under the row key
    /// `{relation}.{column}` (`author.name`), as PHP's dotted relation columns:
    ///
    /// ```ignore
    /// s.table_for::<Post>()
    ///     .columns([Column::related(Post::author, User::name).label("Author").sortable().searchable()])
    /// ```
    ///
    /// The driver loads the related values of each page in one query, sorts by a correlated
    /// subquery and searches with `exists`. Only `column` of the related row is read, never
    /// the rest of it. The column is read-only.
    ///
    /// # Panics
    /// When `relation` is not a `#[belongs_to]` relation (see [`RelationLink::of`]); declare
    /// other relations with [`related_via`](Self::related_via).
    #[cfg(any(feature = "database", test))]
    #[track_caller]
    pub fn related<M, R, T>(relation: R, column: laravel::model::Column<R::Related, T>) -> Self
    where
        M: laravel::model::Model,
        R: laravel::model::Relation<M>,
    {
        Self::related_via(RelationLink::of(relation), column.name())
    }

    /// A column showing `column` of the row `link` reaches: a `has_one`, or a `belongs_to`
    /// with a custom owner key (`RelationLink::has_one("profile", "profiles", "user_id", "id")`).
    /// Read-only, like [`related`](Self::related).
    pub fn related_via(link: RelationLink, column: impl Into<String>) -> Self {
        let field = RelatedField::new(link, column);
        let mut col = Self::new(field.key());
        col.related = Some(field);
        col
    }

    /// The related value the column shows, when it is a relation column.
    #[must_use]
    pub fn related_field(&self) -> Option<&RelatedField> {
        self.related.as_ref()
    }

    /// Inline editing writes the source's own columns: a relation column has none.
    #[track_caller]
    pub(super) fn assert_writable(&self, method: &str) {
        assert!(
            self.related.is_none(),
            "Column [{}]: {method}() makes the column editable, but a relation column is \
             read-only",
            self.name
        );
    }
}
