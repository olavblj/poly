pub fn poly_initial(_: i32) -> i32 {
    0
}

pub fn poly_increment(value: i32) -> i32 {
    value.saturating_add(1)
}
