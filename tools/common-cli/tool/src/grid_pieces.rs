//! Grid piece geometry shared by both runtime value adapters.

const TETROMINOES: [(&str, [(i64, i64); 4]); 7] = [
    ("I", [(-1, 0), (0, 0), (1, 0), (2, 0)]),
    ("O", [(0, 0), (1, 0), (0, 1), (1, 1)]),
    ("T", [(-1, 0), (0, 0), (1, 0), (0, 1)]),
    ("S", [(0, 0), (1, 0), (-1, 1), (0, 1)]),
    ("Z", [(-1, 0), (0, 0), (0, 1), (1, 1)]),
    ("J", [(-1, 0), (-1, 1), (0, 1), (1, 1)]),
    ("L", [(1, 0), (-1, 1), (0, 1), (1, 1)]),
];

pub fn tetromino_names() -> [&'static str; 7] {
    TETROMINOES.map(|(name, _)| name)
}

pub fn tetromino_cells(name: &str) -> Option<Vec<(i64, i64)>> {
    TETROMINOES.iter().find(|(id, _)| *id == name)
        .map(|(_, cells)| cells.to_vec())
}

pub fn sort_cells(cells: &mut [(i64, i64)]) {
    cells.sort_by_key(|&(x, y)| (y, x));
}

#[derive(Clone, Copy)]
pub enum Rotation {
    Right,
    Left,
    Half,
}

impl Rotation {
    pub fn apply(self, (x, y): (i64, i64)) -> (i64, i64) {
        match self {
            Self::Right => (-y, x),
            Self::Left => (y, -x),
            Self::Half => (-x, -y),
        }
    }
}

pub fn rotate_cells(cells: Vec<(i64, i64)>, direction: &str) -> Option<Vec<(i64, i64)>> {
    let rotation = match direction {
        "오른쪽" => Rotation::Right,
        "왼쪽" => Rotation::Left,
        "뒤집기" => Rotation::Half,
        _ => return cells.is_empty().then_some(cells),
    };
    Some(cells.into_iter().map(|cell| rotation.apply(cell)).collect())
}

pub fn first_wall_kick<T, E>(
    mut try_offset: impl FnMut(i64, i64) -> Result<Option<T>, E>,
) -> Result<Option<(T, i64, i64)>, E> {
    for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (-2, 0), (2, 0), (0, -1)] {
        if let Some(value) = try_offset(dx, dy)? {
            return Ok(Some((value, dx, dy)));
        }
    }
    Ok(None)
}
