use poly_core::{poly_increment, poly_initial};

#[test]
fn counter_transitions() {
    assert_eq!(poly_initial(42), 0);
    assert_eq!(poly_increment(poly_increment(poly_initial(0))), 2);
    assert_eq!(poly_increment(i32::MAX), i32::MAX);
}
