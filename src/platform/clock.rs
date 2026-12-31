//! La hora de ahora y su paso entre zonas horarias, con los cambios de verano que sabe Windows.

use windows::Win32::{
    Foundation::SYSTEMTIME,
    System::{
        SystemInformation::GetSystemTime,
        Time::{EnumDynamicTimeZoneInformation, SystemTimeToTzSpecificLocalTimeEx, TzSpecificLocalTimeToSystemTimeEx, DYNAMIC_TIME_ZONE_INFORMATION},
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

fn system(m: Moment) -> SYSTEMTIME {
    SYSTEMTIME { wYear: m.year as u16, wMonth: m.month as u16, wDay: m.day as u16, wHour: m.hour as u16, wMinute: m.minute as u16, ..Default::default() }
}

fn moment(t: SYSTEMTIME) -> Moment {
    Moment { year: t.wYear.into(), month: t.wMonth.into(), day: t.wDay.into(), hour: t.wHour.into(), minute: t.wMinute.into() }
}

pub fn utc_now() -> Moment {
    moment(unsafe { GetSystemTime() })
}

/// La zona con ese nombre de Windows («Tokyo Standard Time»).
fn zone(name: &str) -> Option<DYNAMIC_TIME_ZONE_INFORMATION> {
    let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
    (0..).map_while(|n| (unsafe { EnumDynamicTimeZoneInformation(n, &mut info) } == 0).then_some(info)).find(|z| {
        let length = z.TimeZoneKeyName.iter().position(|&c| c == 0).unwrap_or(z.TimeZoneKeyName.len());
        String::from_utf16_lossy(&z.TimeZoneKeyName[..length]) == name
    })
}

/// De UTC a la hora de esa zona; sin nombre, la del equipo.
pub fn local(utc: Moment, name: Option<&str>) -> Option<Moment> {
    let info = match name { Some(name) => Some(zone(name)?), None => None };
    let mut out = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(info.as_ref().map(|z| z as *const _), &system(utc), &mut out) }.ok()?;
    Some(moment(out))
}

/// De la hora de esa zona a UTC.
pub fn utc(at: Moment, name: Option<&str>) -> Option<Moment> {
    let info = match name { Some(name) => Some(zone(name)?), None => None };
    let mut out = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTimeEx(info.as_ref().map(|z| z as *const _), &system(at), &mut out) }.ok()?;
    Some(moment(out))
}
