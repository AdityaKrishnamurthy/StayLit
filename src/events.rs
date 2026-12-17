//! Read-only observation of shutdown requests since the last Windows start.
//! No shutdown command is ever issued to probe for a pending request.
use windows_sys::{Win32::System::EventLog::*, core::w};

struct Handle(isize);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            EvtClose(self.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub record: u64,
    pub pending: bool,
}
fn parse(xml: &str) -> Option<Event> {
    let id = xml
        .split_once("<EventID")?
        .1
        .split_once('>')?
        .1
        .split_once('<')?
        .0;
    let record = xml
        .split_once("<EventRecordID>")?
        .1
        .split_once('<')?
        .0
        .parse()
        .ok()?;
    Some(Event {
        record,
        pending: id == "1074",
    })
}

pub fn latest() -> Option<Event> {
    unsafe {
        let query = EvtQuery(
            0,
            w!("System"),
            w!(
                "*[System[(Provider[@Name='User32'] and (EventID=1074 or EventID=1075)) or (Provider[@Name='Microsoft-Windows-Kernel-General'] and (EventID=12 or EventID=13)) or (Provider[@Name='EventLog'] and (EventID=6005 or EventID=6006))]]"
            ),
            EvtQueryChannelPath | EvtQueryReverseDirection,
        );
        if query == 0 {
            return None;
        }
        let query = Handle(query);
        let mut item = 0;
        let mut count = 0;
        if EvtNext(query.0, 1, &mut item, 250, 0, &mut count) == 0 || count != 1 {
            return None;
        }
        let item = Handle(item);
        let mut buffer = [0u16; 8192];
        let mut bytes = 0;
        let mut props = 0;
        if EvtRender(
            0,
            item.0,
            EvtRenderEventXml,
            size_of_val(&buffer) as u32,
            buffer.as_mut_ptr().cast(),
            &mut bytes,
            &mut props,
        ) == 0
        {
            return None;
        }
        parse(&String::from_utf16_lossy(&buffer[..bytes as usize / 2]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_cancel_and_boot() {
        for id in [1074, 1075, 12, 13, 6005, 6006] {
            let xml = format!(
                "<EventID Qualifiers='32768'>{id}</EventID><EventRecordID>100</EventRecordID>"
            );
            assert_eq!(
                parse(&xml),
                Some(Event {
                    record: 100,
                    pending: id == 1074
                })
            );
        }
        assert_eq!(parse(""), None);
    }
    #[test]
    fn system_channel_is_readable() {
        if std::env::var_os("STAYLIT_CHECK_LOG").is_some() {
            println!(
                "Latest shutdown state: {:?}",
                latest().expect("read system log")
            );
        }
    }
}
