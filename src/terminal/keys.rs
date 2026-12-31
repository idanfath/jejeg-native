#[derive(PartialEq, Debug)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Click(usize, usize),
}

pub fn keys(b: &[u8]) -> Vec<Key> {
    let (mut o, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == 27 && matches!(b.get(i + 1), Some(b'[' | b'O')) {
            let end = (i + 2..b.len())
                .find(|&j| b[j] >= 0x40)
                .unwrap_or(b.len() - 1);
            if end == i + 2 {
                o.extend(match b[end] {
                    b'A' => Some(Key::Up),
                    b'B' => Some(Key::Down),
                    b'C' => Some(Key::Right),
                    b'D' => Some(Key::Left),
                    _ => None,
                });
            } else if b[i + 2] == b'<' && b[end] == b'M' {
                let v: Vec<usize> = String::from_utf8_lossy(&b[i + 3..end])
                    .split(';')
                    .filter_map(|n| n.parse().ok())
                    .collect();
                o.extend(match v[..] {
                    [0, x, y] if x > 0 && y > 0 => Some(Key::Click(x - 1, y - 1)),
                    [64, ..] => Some(Key::Up),
                    [65, ..] => Some(Key::Down),
                    _ => None,
                });
            }
            i = end + 1;
        } else {
            o.push(Key::Char(b[i] as char));
            i += 1;
        }
    }
    o
}
