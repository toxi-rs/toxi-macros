extern crate toxi_db as toxi;

use sqlx::FromRow;

#[derive(toxi_macros::Model, FromRow)]
#[model(table_name = "memberships", primary_key = "user_id", "tean_id")]
struct Membership {
    user_id: i64,
    team_id: i64,
}

fn main() {}
