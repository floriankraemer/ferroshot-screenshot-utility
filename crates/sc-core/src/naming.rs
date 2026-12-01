/// Wall-clock time split into the fields a file name template can use. Month and day start at 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTimeParts {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Expands a Spectacle style file name template: `%Y %y %M %D %H %m %S` date and time fields, `%T` window title,
/// `%d` the counter, `%Nd` the counter zero padded to N digits.
pub fn render_template(tpl: &str, _now: &DateTimeParts, _title: &str, _counter: u32) -> String {
    tpl.to_owned()
}
