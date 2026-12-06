//! A kept-both copy's name, as Hearth's web app names one (uniqueName in
//! web/src/screens/files/paths.ts): `name (2).ext`, `name (3).ext` and so
//! on, the first that no entry of the folder has, compared without case.

use std::collections::HashSet;

/// `a.tar.gz` -> (`a.tar`, `.gz`); `.profile` and `noext` have none.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// The copy's name of `name`, kept beside it in a folder whose entries
/// are `taken`. `name` itself is taken (that is the conflict), so the
/// first answer is `name (2).ext`.
pub(crate) fn keep_both_name<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: HashSet<String> = taken.into_iter().map(str::to_lowercase).collect();
    let (stem, ext) = split_extension(name);
    (2..)
        .map(|i| format!("{stem} ({i}){ext}"))
        .find(|c| !taken.contains(&c.to_lowercase()))
        .expect("an unbounded range has a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_are_numbered_as_the_web_numbers_them() {
        assert_eq!(keep_both_name("Budget.xlsx", []), "Budget (2).xlsx");
        assert_eq!(keep_both_name("notes", ["notes", "NOTES (2)"]), "notes (3)");
        assert_eq!(keep_both_name("a.tar.gz", ["a.tar (2).gz"]), "a.tar (3).gz");
        assert_eq!(keep_both_name(".profile", []), ".profile (2)");
    }
}
