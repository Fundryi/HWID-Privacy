use crate::report::eq_ignore_case;

const WEAK: &[(&str, &str, &str)] = &[
    (
        "SYSTEM INFORMATION",
        "Computer Name",
        "chosen by the user, easy to set to the same value",
    ),
    (
        "SYSTEM INFORMATION",
        "Product ID",
        "Microsoft documents it is not unique; installs with the same key or edition can share it",
    ),
];

pub(crate) fn reason(section: &str, label: &str) -> Option<&'static str> {
    WEAK.iter()
        .find(|(title, weak, _)| eq_ignore_case(title, section) && *weak == label)
        .map(|(_, _, reason)| *reason)
}
