//! Row inspection and compaction for both grid value adapters.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidGridCells;

pub struct ClearedRows<T> {
    pub indices: Vec<i64>,
    pub cells: Vec<T>,
}

fn extents(width: i64, height: i64) -> Result<(usize, usize), InvalidGridCells> {
    let w = usize::try_from(width).map_err(|_| InvalidGridCells)?;
    let h = usize::try_from(height).map_err(|_| InvalidGridCells)?;
    if w == 0 || h == 0 || w.checked_mul(h).is_none() {
        return Err(InvalidGridCells);
    }
    Ok((w, h))
}

pub fn full_rows<T>(
    width: i64,
    height: i64,
    cells: &[T],
    is_empty: impl Fn(&T) -> bool,
) -> Result<Vec<i64>, InvalidGridCells> {
    let (width, height) = extents(width, height)?;
    let mut rows = Vec::new();
    'rows: for y in 0..height {
        for x in 0..width {
            let cell = cells.get(y * width + x).ok_or(InvalidGridCells)?;
            if is_empty(cell) {
                continue 'rows;
            }
        }
        rows.push(y as i64);
    }
    Ok(rows)
}

pub fn clear_full_rows<T: Clone>(
    width: i64,
    height: i64,
    cells: &[T],
    empty: &T,
    is_empty: impl Fn(&T) -> bool,
) -> Result<ClearedRows<T>, InvalidGridCells> {
    let indices = full_rows(width, height, cells, is_empty)?;
    let (width, height) = extents(width, height)?;
    let mut next_full = indices.iter().copied().peekable();
    let mut kept = Vec::new();
    for row in 0..height {
        if next_full.peek() == Some(&(row as i64)) {
            next_full.next();
            continue;
        }
        let start = row * width;
        let cells = cells.get(start..start + width).ok_or(InvalidGridCells)?;
        kept.extend_from_slice(cells);
    }
    let mut cells = vec![empty.clone(); indices.len() * width];
    cells.extend(kept);
    Ok(ClearedRows { indices, cells })
}
