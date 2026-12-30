extern crate toxi_db as toxi;

use toxi_db::{FromRow, Model};

#[derive(Model, FromRow)]
#[model(table = "posts")]
struct Post {
    id: i64,
    #[sqlx(rename = "headline")]
    title: String,
    #[sqlx(default)]
    views: i64,
    #[sqlx(skip)]
    scratch: Option<String>,
}

fn main() {
    assert_eq!(Post::table_name(), "posts");
    let _ = Post { id: 1, title: String::new(), views: 0, scratch: None };
}
