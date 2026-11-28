#[cfg(windows)]
mod native;

#[cfg(any(windows, test))]
fn expired_service_log(name: &str, cutoff: time::Date) -> bool {
    fn log_date(name: &str) -> Option<time::Date> {
        let (date, pid) = name
            .strip_prefix("service-")?
            .strip_suffix(".log")?
            .rsplit_once('-')?;
        if pid.is_empty()
            || !pid.bytes().all(|byte| byte.is_ascii_digit())
            || pid.parse::<u32>().ok()? == 0
        {
            return None;
        }
        let [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] = *date.as_bytes() else {
            return None;
        };
        if ![y1, y2, y3, y4, m1, m2, d1, d2]
            .iter()
            .all(u8::is_ascii_digit)
        {
            return None;
        }
        time::Date::from_calendar_date(
            date[..4].parse().ok()?,
            date[5..7].parse::<u8>().ok()?.try_into().ok()?,
            date[8..].parse().ok()?,
        )
        .ok()
    }
    log_date(name).is_some_and(|date| date < cutoff)
}

#[cfg(any(windows, test))]
fn error_message(error: &std::io::Error) -> String {
    // NSIS does not reliably decode localized Win32 messages from the pipe.
    match error.raw_os_error() {
        Some(5) => "Access denied (Win32 error 5)".into(),
        Some(code) if code as u32 == 0x8007_0005 => {
            "Access denied (HRESULT 0x80070005, Win32 error 5)".into()
        }
        _ => error.to_string(),
    }
}

fn main() {
    #[cfg(windows)]
    {
        if let Err(error) = native::run() {
            eprintln!("Mousehop installer: {}", error_message(&error));
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("mousehop-installer runs only on Windows");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{error_message, expired_service_log};
    use std::io;

    #[test]
    fn access_denied_diagnostics_are_readable_in_nsis() {
        assert_eq!(
            error_message(&io::Error::from_raw_os_error(-2147024891)),
            "Access denied (HRESULT 0x80070005, Win32 error 5)"
        );
        assert_eq!(
            error_message(&io::Error::from_raw_os_error(5)),
            "Access denied (Win32 error 5)"
        );
    }

    #[test]
    fn only_expired_pid_specific_service_logs_are_exempt() {
        let cutoff = time::Date::from_calendar_date(2026, time::Month::November, 23).unwrap();
        assert!(expired_service_log("service-2026-11-13-2728.log", cutoff));
        for name in [
            "service-2026-11-23-2728.log",
            "service-2026-11-29-2728.log",
            "service-2026-11-31-2728.log",
            "service-2026-11-13-0.log",
            "service-2026-11-13-+2728.log",
            "service.log",
            "identity.pem",
            "config.toml",
        ] {
            assert!(!expired_service_log(name, cutoff), "{name}");
        }
    }
}
