#[derive(toxi_macros::Model)]
#[model(table = "authors")]
#[has_many(model = "Book", foreign_key = "author_id")]
struct Author {
    id: i64,
}

fn main() {}
