//! The top-level `format` number.

/// The one file format this Vastu reads.
pub const FORMAT: i64 = 1;

/// Message for a `format` value this Vastu cannot read, or `None` when it is readable.
pub(crate) fn format_problem(n: i64) -> Option<String> {
    match n {
        n if n > FORMAT => Some(format!(
            "this file needs format {n}; this Vastu reads format {FORMAT}. Update Vastu."
        )),
        n if n < 1 => Some(format!(
            "format {n} is not valid; formats start at 1 and this Vastu reads format {FORMAT}"
        )),
        _ => None,
    }
}
