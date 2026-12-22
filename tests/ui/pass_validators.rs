// Every validate form the README documents, in one model.
extern crate toxi_db as toxi;

use sqlx::FromRow;
use toxi_db::{Database, Model};

#[derive(toxi_macros::Model, FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    #[validate(email)]
    email: String,
    #[validate(url)]
    site: String,
    #[validate(length(min = 1, max = 100))]
    name: String,
    #[validate(range(min = 0, max = 150))]
    age: i64,
    #[validate(regex = "^[a-z0-9_]+$")]
    handle: String,
    #[validate(custom = "check_nick")]
    nick: String,
    #[validate(unique(table = "users", column = "alt_email"))]
    alt_email: String,
}

impl User {
    async fn check_nick(&self, _db: &impl Database) -> Result<(), String> {
        if self.nick.is_empty() {
            Err("nick is empty".to_string())
        } else {
            Ok(())
        }
    }
}

fn main() {
    assert_eq!(User::table_name(), "users");
}
