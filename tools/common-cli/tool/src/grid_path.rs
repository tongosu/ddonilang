//! Four-neighbor shortest path for both runtime value adapters.
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridPathError {
    Size,
    Cells,
    Route,
}

pub fn shortest_path(
    width: i64,
    height: i64,
    cells_len: usize,
    start: usize,
    goal: usize,
    mut blocked: impl FnMut(usize) -> bool,
) -> Result<Vec<(i64, i64)>, GridPathError> {
    if start >= cells_len || goal >= cells_len {
        return Err(GridPathError::Cells);
    }
    if blocked(start) || blocked(goal) {
        return Ok(Vec::new());
    }

    let cell_count = width.checked_mul(height)
        .filter(|_| width > 0 && height > 0)
        .and_then(|count| usize::try_from(count).ok())
        .ok_or(GridPathError::Size)?;
    if start >= cell_count || goal >= cell_count {
        return Err(GridPathError::Cells);
    }
    let coords = |index: usize| ((index as i64) % width, (index as i64) / width);
    let mut visited = vec![false; cell_count];
    let mut prev = vec![None; cell_count];
    let mut queue = VecDeque::from([start]);
    visited[start] = true;

    // In equal-length routes, the first discovery wins: north, east, south, west.
    const DIRECTIONS: [(i64, i64); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    while let Some(current) = queue.pop_front() {
        if current == goal {
            break;
        }
        let (x, y) = coords(current);
        for (dx, dy) in DIRECTIONS {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= width || ny >= height {
                continue;
            }
            let next = (ny * width + nx) as usize;
            if next >= cells_len || visited[next] || blocked(next) {
                continue;
            }
            visited[next] = true;
            prev[next] = Some(current);
            queue.push_back(next);
        }
    }

    if !visited[goal] {
        return Ok(Vec::new());
    }
    let mut route = Vec::new();
    let mut cursor = goal;
    loop {
        route.push(coords(cursor));
        if cursor == start {
            break;
        }
        cursor = prev[cursor].ok_or(GridPathError::Route)?;
    }
    route.reverse();
    Ok(route)
}
