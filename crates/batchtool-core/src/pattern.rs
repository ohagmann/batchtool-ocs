//! Name patterns with `*` (any characters) and `?` (one character), as for
//! file names; case does not matter.

pub fn has_wildcards(pattern: &str) -> bool {
    pattern.contains(['*', '?'])
}

/// Whether `name` matches `pattern` as a whole.
pub fn matches(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.trim().to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    // Classic glob matching with backtracking over the last `*`.
    let (mut pi, mut ni) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Whether `name` matches one of the patterns separated by `;`.
pub fn matches_any(patterns: &str, name: &str) -> bool {
    patterns
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .any(|p| matches(p, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(matches("*.dwg", "Plan.EG.DWG"));
        assert!(!matches("*.dwg", "Plan.dwg.bak"));
        assert!(matches("GA-*", "ga-schema"));
        assert!(matches("A?C", "abc"));
        assert!(!matches("A?C", "abbc"));
        assert!(matches("*TEMP*", "x_temp_1"));
        assert!(matches("Wall", "WALL"));
        assert!(!matches("Wall", "Walls"));
        assert!(matches("*", ""));
        assert!(matches_any("*.dwg; *.dxf", "a.DXF"));
        assert!(!matches_any("", "a.dwg"));
    }
}
