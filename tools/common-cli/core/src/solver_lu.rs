//! Deterministic partial-pivot factorization for DDN-SOLVER-FIXED64-V1.
//! The public linear-system call owns value-vector and outcome admission.
use crate::{signals::ArithmeticFaultKind, Fixed64};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    PivotMagnitude,
    Multiplier,
    UpdateProduct,
    UpdateDifference,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    InvalidArgument,
    UnsupportedShape,
    ResourceCeilingRequired,
    ResourceCeilingExhausted {
        required: Option<u64>,
        provided: u64,
    },
    SingularPivot {
        column: usize,
        row: usize,
    },
    Arithmetic {
        column: usize,
        row: usize,
        operation: Operation,
        fault: ArithmeticFaultKind,
    },
    HostAllocation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pivot {
    pub column: usize,
    pub row: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Factors {
    pub permutation: Vec<usize>,
    pub lower: Vec<Fixed64>,
    pub upper: Vec<Fixed64>,
    pub pivots: Vec<Pivot>,
    pub work_units: u64,
}

fn required_work(dimension: usize) -> Option<u64> {
    let n = dimension as u128;
    // Pivot and multiplier counts sum to n². The update count is
    // the sum of squares from 0 through n−1.
    let square = n.checked_mul(n)?;
    let updates = (n - 1).checked_mul(n)?.checked_mul(2 * n - 1)? / 6;
    u64::try_from(square.checked_add(updates)?).ok()
}

fn buffer<T>(capacity: usize) -> Result<Vec<T>, Failure> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(capacity)
        .map_err(|_| Failure::HostAllocation)?;
    Ok(values)
}

/// Factor a nonempty square row-major matrix using the supplied budget.
/// Factors and pivot trace are returned together only on success.
pub fn factor(
    matrix: &[Fixed64],
    dimension: usize,
    pivot_tolerance: Fixed64,
    work_ceiling: Option<u64>,
) -> Result<Factors, Failure> {
    if dimension == 0 || dimension.checked_mul(dimension) != Some(matrix.len()) {
        return Err(Failure::UnsupportedShape);
    }
    if pivot_tolerance < Fixed64::ZERO {
        return Err(Failure::InvalidArgument);
    }
    let provided = work_ceiling.ok_or(Failure::ResourceCeilingRequired)?;
    let required = required_work(dimension);
    let work_units = required
        .filter(|required| *required <= provided)
        .ok_or(Failure::ResourceCeilingExhausted { required, provided })?;

    let mut upper = buffer(matrix.len())?;
    upper.extend_from_slice(matrix);
    let mut lower = buffer(matrix.len())?;
    lower.resize(matrix.len(), Fixed64::ZERO);
    let mut permutation = buffer(dimension)?;
    permutation.extend(0..dimension);
    let mut pivots = buffer(dimension)?;
    let index = |row, column| row * dimension + column;
    for row in 0..dimension {
        lower[index(row, row)] = Fixed64::ONE;
    }

    for column in 0..dimension {
        let fault = |row, operation, fault| Failure::Arithmetic {
            column,
            row,
            operation,
            fault,
        };
        let magnitude = |row| {
            upper[index(row, column)]
                .raw_i64()
                .checked_abs()
                .ok_or_else(|| {
                    fault(
                        row,
                        Operation::PivotMagnitude,
                        ArithmeticFaultKind::Overflow,
                    )
                })
        };
        let mut pivot = column;
        let mut best = magnitude(column)?;
        for row in column + 1..dimension {
            let candidate = magnitude(row)?;
            if candidate > best {
                pivot = row;
                best = candidate;
            }
        }
        if best <= pivot_tolerance.raw_i64() {
            return Err(Failure::SingularPivot { column, row: pivot });
        }
        pivots.push(Pivot { column, row: pivot });
        if pivot != column {
            permutation.swap(column, pivot);
            for j in 0..dimension {
                upper.swap(index(column, j), index(pivot, j));
            }
            for j in 0..column {
                lower.swap(index(column, j), index(pivot, j));
            }
        }
        for row in column + 1..dimension {
            let multiplier = upper[index(row, column)]
                .try_div(upper[index(column, column)])
                .map_err(|error| fault(row, Operation::Multiplier, error))?;
            lower[index(row, column)] = multiplier;
            for j in column + 1..dimension {
                let product = multiplier
                    .checked_mul(upper[index(column, j)])
                    .map_err(|error| fault(row, Operation::UpdateProduct, error))?;
                let cell = &mut upper[index(row, j)];
                *cell = cell
                    .checked_sub(product)
                    .map_err(|error| fault(row, Operation::UpdateDifference, error))?;
            }
            upper[index(row, column)] = Fixed64::ZERO;
        }
    }

    Ok(Factors {
        permutation,
        lower,
        upper,
        pivots,
        work_units,
    })
}

#[cfg(test)]
mod tests;
