pub fn format_time(elapsed: f64, duration: f64) -> String {
    let seconds = elapsed.clamp(0.0, f64::from(i32::MAX)) as u32;
    let duration = duration.clamp(0.0, f64::from(i32::MAX)) as u32;
    let hour = seconds / 3600;
    let minute = (seconds / 60) % 60;
    let second = seconds % 60;
    let reference = if duration == 0 { seconds } else { duration };
    if reference >= 3600 {
        format!("{hour:02}:{minute:02}:{second:02}")
    } else {
        format!("{minute:02}:{second:02}")
    }
}
