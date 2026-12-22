#[derive(toxi_macros::Model)]
#[model(table = "authors")]
#[has_many(model = "Book", fk = "author_id", name = "books")]
struct Author {
    id: i64,
}

fn main() {}
