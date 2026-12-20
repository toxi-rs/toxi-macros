// The relation attributes generate real methods, so the generated code has
// to compile. Each model sits in its own module because the derive emits a
// `columns` module per model.
extern crate toxi_db as toxi;

use sqlx::FromRow;
use toxi_db::Model;

mod author {
    use super::*;

    #[derive(toxi_macros::Model, FromRow, Clone)]
    #[model(table_name = "authors")]
    #[has_many(model = "Book", foreign_key = "author_id", name = "books")]
    #[has_one(model = "Profile", foreign_key = "author_id", name = "profile")]
    pub struct Author {
        pub id: i64,
    }

    use crate::book::Book;
    use crate::profile::Profile;
}

mod book {
    use super::*;

    #[derive(toxi_macros::Model, FromRow, Clone)]
    #[model(table_name = "books")]
    #[belongs_to(model = "Author", foreign_key = "author_id", name = "author")]
    pub struct Book {
        pub id: i64,
        pub author_id: i64,
    }

    use crate::author::Author;
}

mod profile {
    use super::*;

    #[derive(toxi_macros::Model, FromRow, Clone)]
    #[model(table_name = "profiles")]
    pub struct Profile {
        pub id: i64,
        pub author_id: i64,
    }
}

use author::Author;
use book::Book;

/// One error type across the lazy and eager halves of a relation, so a
/// caller can use both in the same function with one `?`.
async fn both_halves(db: &toxi_db::DbPool, author: &Author) -> toxi_db::OrmResult<usize> {
    let lazy = author.books(db).await?;
    let eager = Author::eager_load_books(db, std::slice::from_ref(author)).await?;
    let one = author.profile(db).await?;
    let ones = Author::eager_load_profile(db, std::slice::from_ref(author)).await?;
    Ok(lazy.len() + eager.len() + one.is_some() as usize + ones.len())
}

async fn the_parent(db: &toxi_db::DbPool, book: &Book) -> toxi_db::OrmResult<usize> {
    let lazy = book.author(db).await?;
    let eager = Book::eager_load_author(db, std::slice::from_ref(book)).await?;
    Ok(lazy.is_some() as usize + eager.len())
}

fn main() {
    // Never run; the point is that the bodies above typecheck.
    async fn _used(db: &toxi_db::DbPool, a: &Author, b: &Book) {
        let _ = both_halves(db, a).await;
        let _ = the_parent(db, b).await;
    }
    assert_eq!(Author::table_name(), "authors");
}
