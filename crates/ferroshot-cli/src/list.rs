use crate::error::CliError;
use ferroshot_core::capture::CaptureBackend;
use ferroshot_core::geometry::{Monitor, Rect};
use std::io::Write;

pub fn print(
    backend: &dyn CaptureBackend,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), CliError> {
    let monitors = backend.monitors()?;
    let text = if json {
        serde_json::to_string(&monitors).map_err(CliError::output)? + "\n"
    } else {
        monitors.iter().map(row).collect()
    };
    out.write_all(text.as_bytes()).map_err(CliError::output)
}

fn row(m: &Monitor) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\n",
        m.id,
        m.name,
        geometry(m.rect),
        m.scale,
        m.primary
    )
}

/// X11 geometry notation: `1280x720+0+0`, `800x600-800+100`.
fn geometry(r: Rect) -> String {
    format!("{}x{}{:+}{:+}", r.w, r.h, r.x, r.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroshot_core::capture::sys::mock::MockBackend;
    use ferroshot_core::geometry::Point;

    fn backend() -> MockBackend {
        let monitor = |id, rect, primary| Monitor {
            id,
            name: format!("M{id}"),
            rect,
            scale: 1.5,
            primary,
        };
        let monitors = vec![
            monitor(0, Rect::new(0, 0, 1280, 720), true),
            monitor(1, Rect::new(-800, 100, 800, 600), false),
        ];
        MockBackend::new(monitors, Some(Point { x: 1, y: 1 }))
    }

    fn output(json: bool) -> String {
        let mut out = Vec::new();
        print(&backend(), json, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn rows_are_tab_separated_with_x11_geometry() {
        assert_eq!(
            output(false),
            "0\tM0\t1280x720+0+0\t1.5\ttrue\n1\tM1\t800x600-800+100\t1.5\tfalse\n"
        );
    }

    #[test]
    fn json_is_one_array_of_monitors() {
        let parsed: Vec<Monitor> = serde_json::from_str(&output(true)).unwrap();
        assert_eq!(parsed, backend().monitors().unwrap());
    }
}
