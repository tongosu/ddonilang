use super::*;

fn values<const N: usize>(integers: [i32; N]) -> [Fixed64; N] {
    integers.map(Fixed64::from_i32)
}

#[test]
fn owner_lu_01_and_02_preserve_raw_factors_trace_and_exact_work() {
    let one = factor(&values([4, 3, 6, 3]), 2, Fixed64::ZERO, Some(5)).unwrap();
    assert_eq!(one.permutation, [1, 0]);
    assert_eq!(
        one.lower.iter().map(|n| n.raw_i64()).collect::<Vec<_>>(),
        [4294967296, 0, 2863311531, 4294967296]
    );
    assert_eq!(
        one.upper.iter().map(|n| n.raw_i64()).collect::<Vec<_>>(),
        [25769803776, 12884901888, 0, 4294967295]
    );
    assert_eq!(
        one.pivots,
        [Pivot { column: 0, row: 1 }, Pivot { column: 1, row: 1 }]
    );
    assert_eq!(one.work_units, 5);
    let two = factor(&values([1, 2, 1, 3]), 2, Fixed64::ZERO, Some(5)).unwrap();
    assert_eq!(two.permutation, [0, 1]);
    assert_eq!(two.lower, values([1, 0, 1, 1]));
    assert_eq!(two.upper, values([1, 2, 0, 1]));
    assert_eq!(
        two.pivots,
        [Pivot { column: 0, row: 0 }, Pivot { column: 1, row: 1 }]
    );
    assert_eq!(two.work_units, 5);
}

#[test]
fn later_pivot_moves_already_committed_lower_columns() {
    let matrix = values([8, 0, 0, 4, 1, 2, 2, 6, 4]);
    let result = factor(&matrix, 3, Fixed64::ZERO, Some(14)).unwrap();
    assert_eq!(result.permutation, [0, 2, 1]);
    assert_eq!(result.lower[3].raw_i64(), 1073741824);
    assert_eq!(result.lower[6].raw_i64(), 2147483648);
    assert_eq!(result.work_units, 14);
    assert_eq!(result.pivots[1], Pivot { column: 1, row: 2 });
}

#[test]
fn admission_failures_precede_pivot_and_publish_no_partial_factors() {
    let matrix = [Fixed64::MIN, Fixed64::ZERO, Fixed64::ZERO, Fixed64::ONE];
    assert_eq!(
        factor(&matrix, 2, Fixed64::ZERO, None),
        Err(Failure::ResourceCeilingRequired)
    );
    assert_eq!(
        factor(&matrix, 2, Fixed64::ZERO, Some(4)),
        Err(Failure::ResourceCeilingExhausted {
            required: Some(5),
            provided: 4
        })
    );
    assert_eq!(
        factor(&matrix, 2, Fixed64::MIN, Some(5)),
        Err(Failure::InvalidArgument)
    );
    assert_eq!(
        factor(&matrix, 3, Fixed64::ZERO, Some(5)),
        Err(Failure::UnsupportedShape)
    );
    assert_eq!(
        factor(&matrix, 2, Fixed64::ZERO, Some(5)),
        Err(Failure::Arithmetic {
            column: 0,
            row: 0,
            operation: Operation::PivotMagnitude,
            fault: ArithmeticFaultKind::Overflow
        })
    );
    assert_eq!(
        factor(&values([1]), 1, Fixed64::ONE, Some(1)),
        Err(Failure::SingularPivot { column: 0, row: 0 })
    );
}

#[test]
fn arithmetic_overflow_stays_distinct_from_singular_pivot() {
    let matrix = [Fixed64::ONE, Fixed64::MAX, -Fixed64::ONE, Fixed64::MAX];
    assert_eq!(
        factor(&matrix, 2, Fixed64::ZERO, Some(5)),
        Err(Failure::Arithmetic {
            column: 0,
            row: 1,
            operation: Operation::UpdateDifference,
            fault: ArithmeticFaultKind::Overflow
        })
    );
}
