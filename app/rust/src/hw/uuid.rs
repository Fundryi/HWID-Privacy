
use windows::core::GUID;

#[derive(Debug, PartialEq, Eq)]
pub enum Node {
    Mac(String),
    NoNetworkCard,
    Random,
}

#[derive(Debug, PartialEq, Eq)]
pub struct V1 {
    pub node: Node,
    pub created: String,
}

const GREGORIAN_TO_UNIX_DAYS: i64 = 141_427;
const TICKS_PER_DAY: u64 = 864_000_000_000;
const NO_NETWORK_CARD: [u8; 6] = *b"\x80nonic";

pub fn braced(guid: &GUID) -> String {
    let d = guid.data4;
    format!(
        "{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
        guid.data1, guid.data2, guid.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
    )
}

pub fn decode_v1(text: &str) -> Option<V1> {
    let text = text.trim().trim_start_matches('{').trim_end_matches('}');
    let groups: Vec<&str> = text.split('-').collect();
    if groups.iter().map(|g| g.len()).ne([8, 4, 4, 4, 12])
        || !groups
            .iter()
            .all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    let field = |index: usize| u64::from_str_radix(groups[index], 16).ok();
    let (low, mid, high, clock) = (field(0)?, field(1)?, field(2)?, field(3)?);
    if high >> 12 != 1 || (clock >> 8) & 0xC0 != 0x80 {
        return None;
    }
    let ticks = ((high & 0x0FFF) << 48) | (mid << 32) | low;
    let node = u64::from_str_radix(groups[4], 16).ok()?.to_be_bytes();
    let node: [u8; 6] = node[2..].try_into().ok()?;
    Some(V1 {
        node: if node == NO_NETWORK_CARD {
            Node::NoNetworkCard
        } else if node[0] & 1 != 0 {
            Node::Random
        } else {
            Node::Mac(
                node.iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(":"),
            )
        },
        created: utc_date((ticks / TICKS_PER_DAY) as i64 - GREGORIAN_TO_UNIX_DAYS),
    })
}

fn utc_date(days_since_unix: i64) -> String {
    let z = days_since_unix + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_fields_decode_date_node_kind_and_reject_other_versions() {
        assert_eq!(
            decode_v1("{1aa25000-7280-11ef-b2d7-00e04c681af3}"),
            Some(V1 {
                node: Node::Mac("00:E0:4C:68:1A:F3".into()),
                created: "2024-09-14".into(),
            })
        );
        assert_eq!(
            decode_v1("7FF607E0-4395-11DB-B0DE-0800200C9A66").map(|v| v.created),
            Some("2006-09-14".into())
        );
        assert_eq!(
            decode_v1("{c41b7a52-6e04-11f0-9d3a-806e6f6e6963}").map(|v| v.node),
            Some(Node::NoNetworkCard)
        );
        assert_eq!(
            decode_v1("{c41b7a52-6e04-11f0-9d3a-a3c1e5f70b29}").map(|v| v.node),
            Some(Node::Random)
        );
        for other in [
            "{2c7e91a4-5d3b-4f08-a6e2-9b1d4c7f3e05}",
            "{c41b7a52-6e04-11f0-dd3a-806e6f6e6963}",
            "{c41b7a52-6e04-11f0-9d3a-806e6f6e696}",
            "{c41b7a52-6e04-11f0-9d3a-806e6f6e696g}",
            "",
        ] {
            assert_eq!(decode_v1(other), None, "{other}");
        }
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(-GREGORIAN_TO_UNIX_DAYS), "1582-10-15");
        assert_eq!(utc_date(11_016), "2000-02-29");
    }

    #[test]
    fn braced_guid_matches_bcdedit_text() {
        let guid = GUID::from_values(
            0x5c9e1b74,
            0x3a28,
            0x4d6f,
            [0x9b, 0x10, 0x8e, 0x7c, 0x2a, 0x4f, 0x6d, 0x35],
        );
        assert_eq!(braced(&guid), "{5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}");
    }
}
