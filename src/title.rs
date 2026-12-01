/// Strips trailing bracketed or parenthesised groups from a track title.
///
/// Files ripped from streaming sites often carry suffixes such as
/// "(Official Music Video)" or "[From: Movie]" which pollute lyric and
/// album-art search queries. This removes them so search APIs get a clean
/// title. Search consumers should try the stripped title first and fall back
/// to the original when it finds nothing.
#[must_use]
pub fn strip_search_suffixes(title: &str) -> &str {
    let trimmed = title.trim_end();

    let bytes = trimmed.as_bytes();
    let mut end = bytes.len();

    while let Some(&close) = bytes[..end].last() {
        let open = match close {
            b')' => b'(',
            b']' => b'[',
            b'}' => b'{',
            _ => break,
        };

        let mut depth = 0i32;
        let mut group_start = None;

        for i in (0..end).rev() {
            let b = bytes[i];
            if b == close {
                depth += 1;
            } else if b == open {
                depth -= 1;
                if depth == 0 {
                    group_start = Some(i);
                    break;
                }
            } else if matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}') {
                // A different bracket kind appears before the trailing group
                // closes — treat the title as-is to be safe.
                break;
            }
        }

        let Some(start) = group_start else {
            break;
        };

        if start == 0 {
            // The entire title is one bracketed group; keep it.
            break;
        }

        end = bytes[..start]
            .iter()
            .rposition(|&b| !b.is_ascii_whitespace())
            .map_or(0, |i| i + 1);
    }

    &trimmed[..end]
}
