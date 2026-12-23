extern crate toxi_db as toxi;

use toxi_db::Model;

use membership::Membership;
use post_tag::PostTag;
use account::Account;
use seat::Seat;

/// A join table: no `id`, keyed on the pair.
mod membership {
use sqlx::FromRow;
#[derive(toxi_macros::Model, FromRow)]
#[model(table_name = "memberships", primary_key = "user_id", "team_id")]
pub struct Membership {
    pub user_id: i64,
    pub team_id: i64,
    pub role: String,
}
}

/// The other spelling of the same thing.
mod post_tag {
use sqlx::FromRow;
#[derive(toxi_macros::Model, FromRow)]
#[model(table_name = "tags", primary_key = "post_id", primary_key = "tag")]
pub struct PostTag {
    pub post_id: i64,
    pub tag: String,
}
}

/// One named key that is not called `id`.
mod account {
use sqlx::FromRow;
#[derive(toxi_macros::Model, FromRow)]
#[model(table_name = "accounts", primary_key = "account_no")]
pub struct Account {
    pub account_no: String,
    pub owner: String,
}
}

/// Soft deletes without an `id`: delete, force_delete and restore are
/// generated too, so they have to key on the declared pair.
mod seat {
use sqlx::FromRow;
#[derive(toxi_macros::Model, FromRow)]
#[model(table_name = "seats", primary_key = "row", "number")]
pub struct Seat {
    pub row: String,
    pub number: i64,
    pub holder: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}
}

fn main() {
    assert_eq!(Membership::table_name(), "memberships");
    assert_eq!(PostTag::table_name(), "tags");
    assert_eq!(Account::table_name(), "accounts");
    assert!(Seat::has_soft_delete());

    let m = Membership { user_id: 0, team_id: 0, role: "member".into() };
    assert!(!m.is_persisted());
    let m = Membership { user_id: 1, team_id: 2, role: "member".into() };
    assert!(m.is_persisted());

    let a = Account { account_no: String::new(), owner: "ada".into() };
    assert!(!a.is_persisted());
    let a = Account { account_no: "GB01".into(), owner: "ada".into() };
    assert!(a.is_persisted());

    // The key is not a column the writes set.
    assert!(Membership::schema().columns.iter().any(|c| c.name == "user_id" && c.primary_key));
    assert!(Membership::schema().columns.iter().any(|c| c.name == "role" && !c.primary_key));
}
